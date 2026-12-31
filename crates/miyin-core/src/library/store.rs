//! 往库里导入版本、从库里删除版本。

use std::path::{Path, PathBuf};

use crate::campaign::package::{self, MAX_ENTRIES};
use crate::campaign::sanitize::{sanitize_dir_name, with_suffix};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::safety;
use crate::sc2::Installation;
use walkdir::WalkDir;

mod removal;
mod transaction;
use removal::{deactivate_locked, remove_locked};
pub use removal::{remove_variant, remove_variant_with};
pub mod versions;

use super::install::{AbortOnBusy, BusyDecision};
use super::{ImportMode, Library, Variant, binding_key, now_seconds, require_slot};

/// 导入时补依赖：**作者没声明任何模组**时，默认把包里带的模组全算依赖。
///
/// 「没声明」包括两种情况：包里根本没有元数据（记录由启动器生成），
/// 或者有元数据但没写 `mods=`。作者写了就**以作者的声明为准**，不替他加 / 减。
fn declared_mods_of(inspection: &package::PackageInspection) -> Vec<String> {
    if !inspection.declared_mods.is_empty() {
        return inspection.declared_mods.clone();
    }

    let mut keys: Vec<String> = Vec::new();
    for payload in &inspection.payloads {
        let Some(found) = super::mod_identity(payload) else {
            continue;
        };
        if !keys.contains(&found.key) {
            keys.push(found.key);
        }
    }
    keys
}

/// 把一个战役包导入到指定槽位，返回新建的版本记录。
///
/// 同一个战役可以导入多个版本：目录名重复时会自动加序号，
/// 因此「自由之翼：重生 v1.4」与「v1.5」可以并存，随时切换。
pub fn import(
    library: &Library,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
) -> Result<Variant> {
    let variant = import_named_with_password(library, package, slot_slug, mode, None, None)?;
    // 没有安装环境时「导进库」就是真正可玩的那一刻 —— 100% 在这里报。
    crate::progress::finish();
    Ok(variant)
}

/// 同上，带密码（加密包）。
///
/// `package` 既可以是压缩包，也可以是一个**目录**（「从文件夹导入」）——
/// 目录直接用 `std::fs::copy` 铺过去，显示名取目录名。
pub fn import_with_password(
    library: &Library,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    password: Option<&str>,
) -> Result<Variant> {
    let variant = import_named_with_password(library, package, slot_slug, mode, password, None)?;
    crate::progress::finish();
    Ok(variant)
}

/// 同上；`name` 是**用户改过的显示名**（导入页可编辑），空 / 只有空白时按包内标题走。
pub fn import_named_with_password(
    library: &Library,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    password: Option<&str>,
    name: Option<&str>,
) -> Result<Variant> {
    let result = import_package(library, package, slot_slug, mode, password, name, None)?;
    Ok(result.variant)
}

pub(super) struct Update<'a> {
    pub installation: &'a Installation,
    pub decision: &'a mut dyn BusyDecision,
    pub explicit_id: Option<&'a str>,
}

pub(super) fn import_package(
    library: &Library,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    password: Option<&str>,
    name: Option<&str>,
    update: Option<Update<'_>>,
) -> Result<Replaced> {
    let inspection = package::inspect_with_password(package, password)?;
    let _guard = super::incremental_patch::edit()?;
    import_inspected(
        library,
        package,
        slot_slug,
        mode,
        (password, name),
        update,
        inspection,
    )
}

fn import_inspected(
    library: &Library,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    options: (Option<&str>, Option<&str>),
    update: Option<Update<'_>>,
    inspection: package::PackageInspection,
) -> Result<Replaced> {
    let (password, name) = options;
    let slot_kind = require_slot(slot_slug)?;
    if inspection.has_blocking_issue() {
        let reason = inspection
            .issues
            .iter()
            .find(|issue| issue.level == crate::campaign::HealthLevel::Broken)
            .map(|issue| issue.message.clone())
            .unwrap_or_else(|| "未知原因".to_string());
        return Err(Error::PackageRejected(reason));
    }

    if inspection.kind == crate::campaign::metadata::PackageKind::Patch {
        return Err(Error::PackageRejected(
            "普通补丁不能替换战役，请在补丁管理中导入并选择目标 Mod".into(),
        ));
    }

    // 显示名：用户填的优先，其次元数据标题，最后来源的文件名 / 目录名
    let display_name = name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            inspection
                .name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .or_else(|| package::source_stem(package))
                .unwrap_or_else(|| "未命名战役".to_string())
        });

    let slot_dir = library.slot_dir(slot_slug);
    std::fs::create_dir_all(&slot_dir)?;

    let mut index = library.read_index()?;
    let slot = index.slots.entry(slot_slug.to_owned()).or_default();
    let explicit_id = update.as_ref().and_then(|context| context.explicit_id);
    // 标题可以变，目录名仍是补丁、备份、模组和安装清单共同使用的标识。
    let old = match explicit_id {
        Some(id) => Some(
            slot.variants
                .iter()
                .find(|v| v.id == id)
                .ok_or_else(|| Error::CampaignNotFound(id.to_string()))?,
        ),
        None if mode == ImportMode::Overwrite => {
            find_existing(&slot.variants, inspection.id.as_deref(), &display_name)?
        }
        None => None,
    };
    let id = match old {
        Some(variant) => variant.id.clone(),
        None => unique_variant_id(&slot_dir, &slot.variants, &display_name)?,
    };
    let target = safety::ensure_within(&slot_dir, &slot_dir.join(&id))?;
    if target.parent() != Some(safety::resolve(&slot_dir)?.as_path())
        || target.file_name() != Some(id.as_ref())
    {
        return Err(Error::PackageRejected(
            "版本目录无效，请检查战役库索引".into(),
        ));
    }
    if old.is_none() && target.try_exists()? {
        return Err(Error::AlreadyExists(target));
    }

    let work = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(&slot_dir)?;
    let staged = work.path().join("new");
    std::fs::create_dir(&staged)?;
    let stats = package::extract_companion_to(
        package,
        &inspection.version_root,
        &inspection.content_root,
        &staged,
        password,
    )?;
    if stats.files == 0 {
        return Err(Error::PackageRejected("压缩包为空".to_string()));
    }
    if inspection.version_root != inspection.content_root {
        package::normalize_companion_manifest(&staged, inspection.companion.as_ref())?;
    }
    if stats.files > MAX_ENTRIES {
        eprintln!("[miyin] 这个包文件很多（{} 个），导入会比较慢", stats.files);
    }

    // 启用时地图该落到哪个子目录：以包内声明的资料片为准（进化包 -> swarm/evolution），
    // 声明与所选槽位对不上时退回槽位自己的子目录。
    let declared = inspection.campaign_type.clone();
    let target_sub = if declared.parent() == slot_kind {
        declared.sub_directory().map(str::to_string)
    } else {
        slot_kind.sub_directory().map(str::to_string)
    };

    // 封面：包自报的优先，其次按文件名特征找，都没有就用官方美术
    let cover = resolve_cover(&staged, inspection.cover.as_deref());

    let mut variant = Variant {
        id: id.clone(),
        name: display_name,
        author: inspection.author.clone(),
        version: inspection.version.clone(),
        description: inspection.description.clone(),
        format: inspection.format,
        imported_at: now_seconds(),
        source: package
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        // 用预检算好的 —— 它按**载荷**数（解开的目录树也算一个），
        // 而不是 extract_to 那个按文件扩展名数的（目录树里全是 xml，
        // 那样会得到「0 张地图」）。
        map_count: inspection.map_count,
        mod_count: inspection.mod_count,
        size_bytes: stats.bytes,
        main_map: inspection.main_map.clone().filter(|path| {
            super::incremental_patch::validate_patch_target(&path.replace('\\', "/")).is_ok()
        }),
        // 不写清单 = 还没配过 = 全挂（见 Variant::mounted_mods）
        mounted_mods: None,
        declared_mods: declared_mods_of(&inspection),
        doc: resolve_doc(&staged, inspection.doc.as_deref()),
        note_files: super::author_notes::collect(&staged),
        target_sub,
        cover,
        tags: inspection.tags.clone(),
        registration_id: inspection
            .id
            .clone()
            .or_else(|| old.and_then(|v| v.registration_id.clone())),
        save_identity: old.map(crate::saves::identity_of),
        kind: inspection.kind,
        payloads: inspection.payloads.clone(),
        overrides: inspection.overrides.clone(),
        companion: inspection.companion.clone(),
    };

    let previous = old.cloned();
    let mut added_mods = Vec::new();
    if let Some(old) = old {
        if explicit_id.is_some() {
            let mut mounted = super::effective_mounted_mods(old);
            for key in super::effective_mounted_mods(&variant) {
                if !mounted.contains(&key) {
                    mounted.push(key.clone());
                    added_mods.push(key);
                }
            }
            variant.mounted_mods = Some(mounted);
            if variant.main_map.is_none() {
                variant.main_map.clone_from(&old.main_map);
            }
        }
        slot.variants.retain(|v| v.id != id);
    }
    slot.variants.insert(0, variant.clone());
    if previous.is_none() {
        index.bindings.remove(&binding_key(slot_slug, &id));
    }

    let archive = previous
        .as_ref()
        .map(|old| versions::archive(library, slot_slug, old, None))
        .transpose()?;
    let warnings = transaction::publish(work, &target, &staged, archive, || {
        if previous.is_some()
            && let Some(context) = update
        {
            return transaction::reinstall(library, &index, slot_slug, &variant, context);
        }
        library.save_index(&index)?;
        Ok(Vec::new())
    })?;
    Ok(Replaced {
        variant,
        added_mods,
        warnings,
    })
}

/// 变更文件时仅刷新所选的已安装战役，保留其他自制战役和当前存档组。
pub(super) fn sync_variant(
    library: &Library,
    installation: &Installation,
    index: &super::LibraryIndex,
    slot: &str,
    id: &str,
) -> Result<()> {
    sync_binding(library, installation, index, slot, id, None)
}

/// 只有修改逐文件补丁绑定时，才可复用已校验计划并尝试局部更新。
pub(super) fn sync_binding(
    library: &Library,
    installation: &Installation,
    index: &super::LibraryIndex,
    slot: &str,
    id: &str,
    overlay: Option<&super::Plan>,
) -> Result<()> {
    let variant = index
        .slots
        .get(slot)
        .and_then(|entry| entry.variants.iter().find(|v| v.id == id))
        .ok_or_else(|| Error::CampaignNotFound(id.to_owned()))?;
    transaction::refresh(
        library,
        index,
        slot,
        variant,
        overlay,
        Update {
            installation,
            decision: &mut AbortOnBusy,
            explicit_id: Some(id),
        },
    )?;
    Ok(())
}

pub(super) fn publish_restored(
    library: &Library,
    slot: &str,
    old: &Variant,
    work: tempfile::TempDir,
    target: &Path,
    staged: &Path,
    save: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let archive = versions::archive(library, slot, old, None)?;
    transaction::publish(work, target, staged, Some(archive), || {
        save()?;
        Ok(Vec::new())
    })?;
    Ok(())
}

/// 允许用户修改的元数据字段；`None` 表示这一项不动。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantChanges {
    pub name: Option<String>,
    pub author: Option<String>,
    pub registration_id: Option<String>,
    /// 版本号。填进来的会先过格式校验，不合规直接拒。
    pub version: Option<String>,
    pub description: Option<String>,
    /// 包内**声明为依赖**的模组键；`None` 表示这一项不动。
    ///
    /// 空数组是有效值 —— 表示「作者改主意了，一个都不依赖」。
    #[serde(default)]
    pub declared_mods: Option<Vec<String>>,
}

impl VariantChanges {
    /// 是否什么都没改。
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.author.is_none()
            && self.registration_id.is_none()
            && self.version.is_none()
            && self.description.is_none()
            && self.declared_mods.is_none()
    }
}

/// 修改一个已导入版本的元数据。
///
/// **只改启动器自己记录的元数据，不动包里的原始文件** ——
/// 这样编辑随时可以改回来，也不会破坏包内容，更不影响 CCM 读取。
///
/// 改名**不会**改动版本目录（目录名是补丁绑定的锚点），只改显示名。
pub fn update_variant(
    library: &Library,
    slot_slug: &str,
    variant_id: &str,
    changes: VariantChanges,
) -> Result<Variant> {
    require_slot(slot_slug)?;

    let mut index = library.index();
    let slot = index
        .slots
        .get_mut(slot_slug)
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;

    let variant = slot
        .variants
        .iter_mut()
        .find(|variant| variant.id == variant_id)
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;

    if let Some(name) = changes.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(Error::PackageRejected("战役名不能为空".to_string()));
        }
        variant.name = trimmed.to_string();
    }
    if let Some(author) = changes.author {
        let trimmed = author.trim();
        // 空字符串表示"清空作者"，读的时候会显示成未知作者
        variant.author = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(id) = changes.registration_id {
        let trimmed = id.trim();
        variant.registration_id = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(version) = changes.version {
        let trimmed = version.trim();
        if trimmed.is_empty() {
            // 空 = 清掉版本号（有些包本来就没写）
            variant.version = None;
        } else {
            // **格式校验放后端** —— 界面那份提示是给人看的，这里才是闸门
            if let Some(problem) = super::naming::version_error(trimmed) {
                return Err(Error::PackageRejected(problem));
            }
            variant.version = Some(super::naming::normalize_version(trimmed));
        }
    }
    if let Some(description) = changes.description {
        let trimmed = description.trim();
        variant.description = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(declared) = changes.declared_mods {
        // 只留这个版本里真实存在的模组 —— 免得界面上传来一个手改的键，
        // 之后导出 / 核对时对不上
        let known: Vec<String> = variant
            .payloads
            .iter()
            .filter_map(|payload| super::mod_identity(payload).map(|found| found.key))
            .collect();

        variant.declared_mods = declared
            .into_iter()
            .filter(|key| known.contains(key))
            .collect();
    }

    let updated = variant.clone();
    library.save_index(&index)?;

    Ok(updated)
}

/// 自动覆盖只能命中唯一的注册 ID，缺少 ID 时才按唯一名称匹配。
fn find_existing<'a>(
    variants: &'a [Variant],
    incoming_id: Option<&str>,
    incoming_name: &str,
) -> Result<Option<&'a Variant>> {
    let by_id = |v: &Variant| {
        incoming_id
            .zip(v.registration_id.as_deref())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    let registered = variants.iter().any(by_id);
    let mut matched = variants.iter().filter(|v| {
        if registered {
            by_id(v)
        } else {
            v.name.eq_ignore_ascii_case(incoming_name)
        }
    });
    let first = matched.next();
    if matched.next().is_some()
        || (!registered
            && incoming_id.is_some()
            && first.is_some_and(|v| v.registration_id.is_some()))
    {
        return Err(Error::PackageRejected("同名包的注册 ID 不符或匹配到多个改版。请在目标改版的版本管理中核对，其他 Mod 请重命名后导入。".into()));
    }
    Ok(first)
}

/// 在槽位内生成唯一的版本目录名。
fn unique_variant_id(root: &Path, existing: &[Variant], name: &str) -> Result<String> {
    let base = sanitize_dir_name(name)
        .ok_or_else(|| Error::PackageRejected(format!("无法把「{name}」用作版本目录名")))?;

    if is_free(root, existing, &base) {
        return Ok(base);
    }

    for counter in 2..1000u32 {
        let candidate = with_suffix(&base, &counter.to_string())
            .ok_or_else(|| Error::PackageRejected("无法生成版本目录名".to_string()))?;
        if is_free(root, existing, &candidate) {
            return Ok(candidate);
        }
    }

    Err(Error::PackageRejected(
        "同名版本过多，请先删除部分版本".to_string(),
    ))
}

/// 决定版本的封面图：包自报的优先，其次按文件名特征找，都没有就返回 `None`。
fn resolve_cover(root: &Path, declared: Option<&str>) -> Option<String> {
    if let Some(declared) = declared
        && let Some(found) = relative_file(root, declared)
    {
        return Some(found);
    }
    find_cover(root)
}

/// 决定版本的说明文档：包自报的优先，其次按文件名特征找。
fn resolve_doc(root: &Path, declared: Option<&str>) -> Option<String> {
    if let Some(declared) = declared
        && let Some(found) = relative_file(root, declared)
    {
        return Some(found);
    }
    find_doc(root)
}

/// 按文件名特征在版本目录里找说明文档。
///
/// 认这些名字（不分大小写）：说明 / readme / manual / doc / 攻略 / guide。
/// 都没有时退回根目录下的第一份 PDF。
fn find_doc(root: &Path) -> Option<String> {
    const STEMS: &[&str] = &["说明", "readme", "manual", "doc", "guide", "攻略"];

    let mut fallback: Option<PathBuf> = None;

    for entry in WalkDir::new(root)
        .max_depth(2)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            continue;
        }

        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        if STEMS.iter().any(|wanted| stem.contains(wanted)) {
            return relative_to(root, path);
        }
        if fallback.is_none() {
            fallback = Some(path.to_path_buf());
        }
    }

    fallback.and_then(|path| relative_to(root, &path))
}

/// 把包内声明的相对路径解析成版本目录内的相对路径；越界或不存在都返回 `None`。
fn relative_file(root: &Path, declared: &str) -> Option<String> {
    super::incremental_patch::validate_patch_target(&declared.replace('\\', "/")).ok()?;
    let candidate = root.join(declared.replace('\\', "/"));
    let resolved = safety::ensure_within(root, &candidate).ok()?;
    if !resolved.is_file() {
        return None;
    }
    // ensure_within 返回规范路径，去前缀时根目录也要规范化（例如 Windows 的目录大小写）。
    relative_to(&safety::resolve(root).ok()?, &resolved)
}

#[test]
fn declared_doc_uses_the_same_normalized_root_as_the_file() {
    let temp = tempfile::tempdir().unwrap();
    let child = temp.path().join("child");
    std::fs::create_dir(&child).unwrap();
    std::fs::write(temp.path().join("手册.txt"), "原文").unwrap();
    let root = child.join("..");
    assert_eq!(
        resolve_doc(&root, Some("手册.txt")).as_deref(),
        Some("手册.txt")
    );
    assert_eq!(resolve_doc(&root, Some("../手册.txt")), None);
}

/// 按文件名特征在版本目录里找封面图。
///
/// 认这些名字（不分大小写、可带任意常见图片扩展名）：cover / preview / banner /
/// poster / 封面。都没有时退回根目录下的第一张图片。
pub fn find_cover(root: &Path) -> Option<String> {
    const STEMS: &[&str] = &["cover", "preview", "banner", "poster", "封面"];
    const EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

    let mut fallback: Option<PathBuf> = None;

    for entry in WalkDir::new(root)
        .max_depth(3)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !EXTS.contains(&extension_of(path).as_str()) {
            continue;
        }

        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        if STEMS.contains(&stem.as_str()) {
            return relative_to(root, path);
        }
        if fallback.is_none() && entry.depth() == 1 {
            fallback = Some(path.to_path_buf());
        }
    }

    fallback.and_then(|path| relative_to(root, &path))
}

/// 取相对 root 的路径，统一用 `/` 分隔。
fn relative_to(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
}

/// 小写扩展名。
fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// 目录名是否未被占用。
fn is_free(root: &Path, existing: &[Variant], id: &str) -> bool {
    !existing.iter().any(|variant| variant.id == id) && !root.join(id).exists()
}

/// 替换指定改版的完整包，沿用原目录名、补丁绑定和启用状态。
pub fn replace_variant(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    old_id: &str,
    package: &Path,
) -> Result<Replaced> {
    replace_variant_with_password(library, installation, slot_slug, old_id, package, None)
}

/// 同上，带密码（加密包）。
pub fn replace_variant_with_password(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    old_id: &str,
    package: &Path,
    password: Option<&str>,
) -> Result<Replaced> {
    replace_variant_with(
        library,
        installation,
        slot_slug,
        old_id,
        package,
        password,
        &mut AbortOnBusy,
    )
}

/// 同 [`replace_variant_with_password`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn replace_variant_with(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    old_id: &str,
    package: &Path,
    password: Option<&str>,
    decision: &mut dyn BusyDecision,
) -> Result<Replaced> {
    let result = import_package(
        library,
        package,
        slot_slug,
        ImportMode::Overwrite,
        password,
        None,
        Some(Update {
            installation,
            decision,
            explicit_id: Some(old_id),
        }),
    )?;
    crate::progress::finish();
    Ok(result)
}

/// 按包内标识或标题查找已有版本。
pub fn find_target_for_package(
    library: &Library,
    slot_slug: &str,
    package: &Path,
) -> Result<Option<Variant>> {
    find_target_for_package_with_password(library, slot_slug, package, None)
}

/// 同上，带密码（加密包）。
pub fn find_target_for_package_with_password(
    library: &Library,
    slot_slug: &str,
    package: &Path,
    password: Option<&str>,
) -> Result<Option<Variant>> {
    require_slot(slot_slug)?;
    let inspection = package::inspect_with_password(package, password)?;
    let display_name = inspection
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| package::source_stem(package))
        .unwrap_or_default();
    let index = library.index();
    let existing = index.slots.get(slot_slug).cloned().unwrap_or_default();
    Ok(find_existing(&existing.variants, inspection.id.as_deref(), &display_name)?.cloned())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replaced {
    pub variant: Variant,
    /// 新包里**多出来**的模组（挂载键）。已经按默认挂上了，界面拿它问一句要不要留。
    pub added_mods: Vec<String>,
    /// 本次操作中未能完成、需用户留意的提示（例如文件被占用而跳过）。
    pub warnings: Vec<String>,
}
