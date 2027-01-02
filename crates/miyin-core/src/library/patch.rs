//! 补丁的导入、挂载与优先级管理。
//!
//! 补丁是**覆盖层**，不是战役：它没有自己的地图目录，只是往已有战役上叠文件。
//! 合成见 [`crate::library::compose`]。

use std::path::Path;

use serde::Deserialize;

use crate::campaign::metadata::PackageKind;
use crate::campaign::package;
use crate::error::{Error, Result};
use crate::library::{
    Binding, Library, LibraryIndex, Patch, Variant, binding_key, now_seconds, unique_suffix,
};
use crate::safety;
use crate::sc2::Installation;

/// 补丁的默认优先级；数值大的后覆盖。
pub const DEFAULT_PRIORITY: i64 = 100;

/// 判断一个补丁能不能自动挂到某个改版上。
///
/// - `requires` 为空 = 通用补丁，**只能手动指定**，自动匹配时一律不选
/// - `requires` 非空 = 完整补丁，逐项与改版的注册 ID / 名称比对
pub fn matches_variant(variant: &Variant, patch: &Patch) -> bool {
    if patch.requires.is_empty() {
        return false;
    }

    patch.requires.iter().any(|requirement| {
        let wanted = requirement.trim();
        variant
            .registration_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(wanted))
            || variant.name.eq_ignore_ascii_case(wanted)
    })
}

/// 自动挂载：把库里所有**声明了依赖且匹配得上**的补丁挂到对应改版上。
///
/// 已经挂过的不动；`requires` 为空的通用补丁不参与（它们只能手动指定）。
/// 返回新挂上的 `(战役, 改版, 补丁名)`。
pub fn auto_bind(library: &Library) -> Result<Vec<(String, String, String)>> {
    let mut index = library.read_index()?;
    let patches: Vec<Patch> = index.patches.values().cloned().collect();
    let variants: Vec<(String, Variant)> = index
        .slots
        .iter()
        .flat_map(|(slot, campaign)| {
            campaign
                .variants
                .iter()
                .map(move |variant| (slot.clone(), variant.clone()))
        })
        .collect();

    let mut bound = Vec::new();

    for (slot_slug, variant) in variants {
        let key = binding_key(&slot_slug, &variant.id);
        for patch in &patches {
            if !matches_variant(&variant, patch) {
                continue;
            }
            let bindings = index.bindings.entry(key.clone()).or_default();
            if bindings.iter().any(|binding| binding.patch_id == patch.id) {
                continue;
            }
            bindings.push(Binding {
                patch_id: patch.id.clone(),
                priority: patch.priority,
                enabled: true,
            });
            bound.push((slot_slug.clone(), variant.id.clone(), patch.name.clone()));
        }
    }

    if !bound.is_empty() {
        library.save_index(&index)?;
    }

    Ok(bound)
}

/// 把一个补丁包导入库中。
pub fn import_patch(library: &Library, package: &Path) -> Result<Patch> {
    import_patch_with_password(library, package, None)
}

/// 同上，带密码（加密包）。
pub fn import_patch_with_password(
    library: &Library,
    package: &Path,
    password: Option<&str>,
) -> Result<Patch> {
    import_into(library, package, password, None, None)
}

/// 导入并仅启用到选定改版。补丁记录与挂载一起写回，提权重试无需依赖返回的 ID。
pub fn import_patch_for(
    library: &Library,
    package: &Path,
    password: Option<&str>,
    slot: &str,
    variant: &str,
    name: Option<&str>,
) -> Result<Patch> {
    Target::offline(library, slot, variant).import(package, password, name)
}

/// 桌面端和权限助手共用同一目标。绑定与在用文件一起提交，不切换当前存档组。
#[derive(Clone, Copy)]
pub struct Target<'a> {
    library: &'a Library,
    installation: Option<&'a Installation>,
    slot: &'a str,
    variant: &'a str,
}

impl<'a> Target<'a> {
    /// 使用实际安装清单判断此 Mod 是否需要立即更新。
    pub fn new(
        library: &'a Library,
        installation: &'a Installation,
        slot: &'a str,
        variant: &'a str,
    ) -> Self {
        Self {
            library,
            installation: Some(installation),
            slot,
            variant,
        }
    }

    fn offline(library: &'a Library, slot: &'a str, variant: &'a str) -> Self {
        Self {
            library,
            installation: None,
            slot,
            variant,
        }
    }

    fn commit(self, index: &LibraryIndex, changed: &str) -> Result<()> {
        // 停用的 Mod 不会触发重铺，提交绑定前也须核对所有局部补丁的目标。
        let overlay = index.patches.get(changed).is_some_and(|p| p.file_overlay);
        let plan = if overlay
            || index
                .bindings
                .get(&binding_key(self.slot, self.variant))
                .into_iter()
                .flatten()
                .any(|b| {
                    b.enabled
                        && index
                            .patches
                            .get(&b.patch_id)
                            .is_some_and(|p| p.file_overlay)
                }) {
            let variant = index
                .slots
                .get(self.slot)
                .and_then(|s| s.variants.iter().find(|v| v.id == self.variant))
                .ok_or_else(|| Error::CampaignNotFound(self.variant.into()))?;
            Some(super::activation::plan_for(
                self.library,
                index,
                self.slot,
                variant,
                &super::require_slot(self.slot)?,
            )?)
        } else {
            None
        };
        match self.installation {
            Some(installation) => super::store::sync_binding(
                self.library,
                installation,
                index,
                self.slot,
                self.variant,
                plan.as_ref().filter(|_| overlay),
            ),
            None => self.library.save_index(index),
        }
    }

    /// 安装普通补丁并仅对当前 Mod 启用。
    pub fn import(
        self,
        package: &Path,
        password: Option<&str>,
        name: Option<&str>,
    ) -> Result<Patch> {
        import_into(self.library, package, password, Some(self), name)
    }
}

fn require_target(index: &LibraryIndex, slot: &str, variant: &str) -> Result<()> {
    crate::library::require_slot(slot)?;
    if !index
        .slots
        .get(slot)
        .is_some_and(|s| s.variants.iter().any(|v| v.id == variant))
    {
        return Err(Error::CampaignNotFound(format!("{slot}/{variant}")));
    }
    Ok(())
}

fn import_into(
    library: &Library,
    package: &Path,
    password: Option<&str>,
    target: Option<Target<'_>>,
    name: Option<&str>,
) -> Result<Patch> {
    if let Some(Target { slot, variant, .. }) = target {
        require_target(&library.read_index()?, slot, variant)?;
    }
    let patches_dir = safety::ensure_within(library.root(), &library.patches_dir())?;
    std::fs::create_dir_all(&patches_dir)?;
    let staging = tempfile::Builder::new()
        .prefix(".tmp-")
        .tempdir_in(&patches_dir)?;
    // 单个模组只复制所选文件。预检只看暂存目录，绝不枚举来源的父目录。
    let single = package.is_file()
        && package
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sc2mod"));
    let source = if single {
        let filename = package
            .file_name()
            .ok_or_else(|| Error::PackageRejected("模组文件名无效".into()))?;
        let mods = staging.path().join("Mods");
        std::fs::create_dir(&mods)?;
        std::fs::copy(package, mods.join(filename))?;
        staging.path()
    } else {
        package
    };
    let mut inspection = package::inspect_with_password(source, password)?;
    if !inspection.installable {
        let reason = inspection
            .issues
            .iter()
            .find(|issue| issue.level == crate::campaign::HealthLevel::Broken)
            .map(|issue| issue.message.clone())
            .unwrap_or_else(|| "请检查补丁包或解压密码".into());
        return Err(Error::PackageRejected(reason));
    }
    if inspection.kind != PackageKind::Patch || inspection.payloads.is_empty() {
        return Err(Error::PackageRejected(
            "未识别为普通补丁，请选择补丁包或单个 .SC2Mod 文件".into(),
        ));
    }
    let size_bytes = if single {
        // 压缩包会按内容根解包。单文件已直接复制到了 Mods，索引也要使用实际路径。
        let [payload] = inspection.payloads.as_mut_slice() else {
            return Err(Error::PackageRejected("补丁文件数量与所选文件不符".into()));
        };
        let file = package
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::PackageRejected("模组文件名无效".into()))?;
        payload.source = format!("Mods/{file}");
        inspection.unpacked_bytes
    } else {
        package::extract_to_with_password(
            package,
            &inspection.content_root,
            staging.path(),
            password,
        )?
        .bytes
    };
    let display_name = name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or(inspection.name.clone())
        .or_else(|| package::source_stem(package))
        .or_else(|| inspection.suggested_dir_name.clone())
        .unwrap_or_else(|| "未命名补丁".to_string());

    // 解包可能很慢，发布前重新核对目标，避免把已移除的改版写回。
    let _guard = super::incremental_patch::edit()?;
    let mut index = library.read_index()?;
    if let Some(Target { slot, variant, .. }) = target {
        require_target(&index, slot, variant)?;
    }
    let id = unique_patch_id(&patches_dir, &index, &display_name);
    let patch = Patch {
        file_overlay: inspection.file_overlay,
        id: id.clone(),
        name: display_name,
        author: inspection.author.clone(),
        version: inspection.version.clone(),
        description: inspection.description.clone(),
        registration_id: inspection.id.clone(),
        priority: inspection.priority.unwrap_or(DEFAULT_PRIORITY),
        requires: inspection.requires.clone(),
        payloads: inspection.payloads.clone(),
        overrides: inspection.overrides.clone(),
        imported_at: now_seconds(),
        size_bytes,
        mod_count: inspection.mod_count,
    };

    if let Some(Target { slot, variant, .. }) = target {
        index
            .bindings
            .entry(binding_key(slot, variant))
            .or_default()
            .push(Binding {
                patch_id: id.clone(),
                priority: patch.priority,
                enabled: true,
            });
    }
    let dir = safety::ensure_within(&patches_dir, &patches_dir.join(&id))?;
    index.patches.insert(id, patch.clone());
    crate::platform::rename_locked_or_retry(staging.path(), &dir)?;
    if let Err(error) = target.map_or_else(
        || library.save_index(&index),
        |t| t.commit(&index, &patch.id),
    ) {
        // 暂存区仅清理本次提取的文件，回退失败时保留已解包的原件。
        let _ = crate::platform::rename_retry(&dir, staging.path());
        return Err(error);
    }

    Ok(patch)
}

/// 把补丁挂到某个改版上。
pub fn bind(library: &Library, slot_slug: &str, variant_id: &str, patch_id: &str) -> Result<()> {
    Target::offline(library, slot_slug, variant_id).bind(patch_id)
}

/// 解绑（不影响补丁本身，补丁还在库里）。
pub fn unbind(library: &Library, slot_slug: &str, variant_id: &str, patch_id: &str) -> Result<()> {
    Target::offline(library, slot_slug, variant_id).unbind(patch_id)
}

/// 改挂载设置：启用状态 / 优先级。
pub fn configure_binding(
    library: &Library,
    slot_slug: &str,
    variant_id: &str,
    patch_id: &str,
    enabled: Option<bool>,
    priority: Option<i64>,
) -> Result<Binding> {
    Target::offline(library, slot_slug, variant_id).configure_binding(patch_id, enabled, priority)
}

impl Target<'_> {
    /// 把补丁挂到某个改版上。
    pub fn bind(self, patch_id: &str) -> Result<()> {
        let _guard = super::incremental_patch::edit()?;
        let Self {
            library,
            slot: slot_slug,
            variant: variant_id,
            ..
        } = self;

        let mut index = library.read_index()?;
        require_target(&index, slot_slug, variant_id)?;

        let patch = index
            .patches
            .get(patch_id)
            .cloned()
            .ok_or_else(|| Error::CampaignNotFound(patch_id.to_string()))?;

        let key = binding_key(slot_slug, variant_id);
        let bindings = index.bindings.entry(key).or_default();
        if bindings.iter().any(|binding| binding.patch_id == patch_id) {
            return Ok(());
        }
        bindings.push(Binding {
            patch_id: patch_id.to_string(),
            priority: patch.priority,
            enabled: true,
        });

        self.commit(&index, patch_id)
    }

    /// 解绑（不影响补丁本身，补丁还在库里）。
    pub fn unbind(self, patch_id: &str) -> Result<()> {
        let _guard = super::incremental_patch::edit()?;
        let Self {
            library,
            slot: slot_slug,
            variant: variant_id,
            ..
        } = self;

        let mut index = library.read_index()?;
        let key = binding_key(slot_slug, variant_id);
        if let Some(bindings) = index.bindings.get_mut(&key) {
            bindings.retain(|binding| binding.patch_id != patch_id);
        }
        self.commit(&index, patch_id)
    }

    /// 改挂载设置：启用状态 / 优先级。
    pub fn configure_binding(
        self,
        patch_id: &str,
        enabled: Option<bool>,
        priority: Option<i64>,
    ) -> Result<Binding> {
        let _guard = super::incremental_patch::edit()?;
        let Self {
            library,
            slot: slot_slug,
            variant: variant_id,
            ..
        } = self;

        let mut index = library.read_index()?;
        let key = binding_key(slot_slug, variant_id);
        let bindings = index.bindings.get_mut(&key).ok_or_else(|| {
            Error::CampaignNotFound(format!("{slot_slug}/{variant_id}/{patch_id}"))
        })?;

        let binding = bindings
            .iter_mut()
            .find(|binding| binding.patch_id == patch_id)
            .ok_or_else(|| Error::CampaignNotFound(patch_id.to_string()))?;

        if let Some(enabled) = enabled {
            binding.enabled = enabled;
        }
        if let Some(priority) = priority {
            binding.priority = priority;
        }

        let updated = binding.clone();
        self.commit(&index, patch_id)?;
        Ok(updated)
    }
}

/// 允许修改的补丁字段；`None` 表示不动。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchChanges {
    pub name: Option<String>,
    pub author: Option<String>,
    pub registration_id: Option<String>,
    pub description: Option<String>,
    /// 包内声明的默认优先级。只影响**以后**的挂载，
    /// 已经挂到战役上的用挂载记录里的值（那是用户调过的）。
    pub priority: Option<i64>,
}

/// 改一个已导入补丁的元数据。
///
/// 和版本一样：**只改启动器自己记录的元数据，不动包里的原始文件**，
/// 也不动它在各战役上的挂载关系 —— 改名字不会让绑定失效。
pub fn update_patch(library: &Library, patch_id: &str, changes: PatchChanges) -> Result<Patch> {
    let mut index = library.read_index()?;
    let patch = index
        .patches
        .get_mut(patch_id)
        .ok_or_else(|| Error::CampaignNotFound(patch_id.to_string()))?;

    if let Some(name) = changes.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(Error::PackageRejected("补丁名称不能为空".to_string()));
        }
        patch.name = trimmed.to_string();
    }
    if let Some(author) = changes.author {
        let trimmed = author.trim();
        patch.author = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(id) = changes.registration_id {
        let trimmed = id.trim();
        patch.registration_id = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(description) = changes.description {
        let trimmed = description.trim();
        patch.description = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(priority) = changes.priority {
        patch.priority = priority;
    }

    let updated = patch.clone();
    library.save_index(&index)?;
    Ok(updated)
}

/// 仅允许移除无引用的补丁。面板移除走 unbind，始终保留原件。
pub fn remove_patch(library: &Library, patch_id: &str) -> Result<()> {
    let mut index = library.read_index()?;
    if index.patches.remove(patch_id).is_none() {
        return Err(Error::CampaignNotFound(patch_id.to_string()));
    }
    if index
        .bindings
        .values()
        .flatten()
        .any(|b| b.patch_id == patch_id)
    {
        return Err(Error::PackageRejected(
            "仍有 Mod 使用此补丁，请先解除绑定".into(),
        ));
    }
    let root = safety::ensure_within(library.root(), &library.patches_dir())?;
    let dir = safety::ensure_within(&root, &library.patch_dir(patch_id))?;
    if dir.parent() != Some(&root) || dir.file_name() != Some(patch_id.as_ref()) {
        return Err(Error::PackageRejected("补丁目录无效".into()));
    }
    let backup = root.join(format!(".removed-{}", unique_suffix()));
    let moved = dir.is_dir();
    if moved {
        crate::platform::rename_locked_or_retry(&dir, &backup)?;
    }
    if let Err(error) = library.save_index(&index) {
        if moved {
            crate::platform::rename_locked_or_retry(&backup, &dir)?;
        }
        return Err(error);
    }

    Ok(())
}

/// 合并旧库时复制补丁，原件保留在旧库内。已丢失的原件不借用同名补丁。
pub(super) fn copy_to_library(
    local: &Library,
    library: &Library,
    index: &mut LibraryIndex,
    patch: &Patch,
) -> Result<Option<String>> {
    let src_root = safety::ensure_within(local.root(), &local.patches_dir())?;
    let src = safety::ensure_within(&src_root, &local.patch_dir(&patch.id))?;
    if src.parent() != Some(&src_root)
        || src.file_name() != Some(patch.id.as_ref())
        || !src.is_dir()
    {
        return Ok(None);
    }
    let root = safety::ensure_within(library.root(), &library.patches_dir())?;
    std::fs::create_dir_all(&root)?;
    if root.starts_with(&src) {
        return Err(Error::PackageRejected("目标库与补丁来源目录重叠".into()));
    }
    let id = unique_patch_id(&root, index, &patch.id);
    let staging = tempfile::tempdir_in(&root)?;
    for entry in walkdir::WalkDir::new(&src).min_depth(1) {
        let entry = entry.map_err(std::io::Error::from)?;
        let path = safety::ensure_within(&src, entry.path())?;
        if entry.file_type().is_symlink() || path != entry.path() {
            return Err(Error::PackageRejected("补丁目录存在链接，无法合并".into()));
        }
    }
    crate::platform::copy_path(&src, staging.path())?;
    crate::platform::rename_locked_or_retry(
        staging.path(),
        &safety::ensure_within(&root, &root.join(&id))?,
    )?;
    index.patches.insert(
        id.clone(),
        Patch {
            id: id.clone(),
            ..patch.clone()
        },
    );
    Ok(Some(id))
}

/// 在库里给补丁找一个不冲突的目录名。
fn unique_patch_id(dir: &Path, index: &crate::library::LibraryIndex, name: &str) -> String {
    let base = crate::campaign::sanitize::sanitize_dir_name(name)
        .unwrap_or_else(|| format!("patch-{}", unique_suffix()));

    if !index.patches.contains_key(&base) && !dir.join(&base).exists() {
        return base;
    }

    for round in 2..1000 {
        let candidate = format!("{base} #{round}");
        if !index.patches.contains_key(&candidate) && !dir.join(&candidate).exists() {
            return candidate;
        }
    }

    format!("{base}-{}", unique_suffix())
}
