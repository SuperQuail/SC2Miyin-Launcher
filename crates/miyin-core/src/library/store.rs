//! 往库里导入版本、从库里删除版本。

use std::path::{Path, PathBuf};

use crate::campaign::package::{self, MAX_ENTRIES};
use crate::campaign::sanitize::{sanitize_dir_name, with_suffix};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::safety;
use crate::sc2::Installation;
use walkdir::WalkDir;

use super::install::{AbortOnBusy, BusyDecision, Manifest, Owner};
use super::{ImportMode, Library, Variant, binding_key, now_seconds, require_slot, unique_suffix};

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
    let slot_kind = require_slot(slot_slug)?;

    let inspection = package::inspect_with_password(package, password)?;
    if inspection.has_blocking_issue() {
        let reason = inspection
            .issues
            .iter()
            .find(|issue| issue.level == crate::campaign::HealthLevel::Broken)
            .map(|issue| issue.message.clone())
            .unwrap_or_else(|| "未知原因".to_string());
        return Err(Error::PackageRejected(reason));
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

    let mut index = library.index();
    let existing = index.slots.get(slot_slug).cloned().unwrap_or_default();

    // 覆盖更新时沿用已有版本的目录名 —— 这样挂在它身上的补丁绑定不受影响
    let overwrite_target = if mode == ImportMode::Overwrite {
        find_existing(&existing.variants, inspection.id.as_deref(), &display_name).cloned()
    } else {
        None
    };

    let id = match &overwrite_target {
        Some(variant) => variant.id.clone(),
        None => unique_variant_id(&slot_dir, &existing.variants, &display_name)?,
    };

    let target = safety::ensure_within(&slot_dir, &slot_dir.join(&id))?;

    // 先解压到暂存目录，成功后再整体改名 —— 中途失败不会留下半个版本
    let staging = safety::ensure_within(
        &slot_dir,
        &slot_dir.join(format!(".staging-{}", unique_suffix())),
    )?;
    std::fs::create_dir_all(&staging)?;

    let stats = match package::extract_companion_to(
        package,
        &inspection.version_root,
        &inspection.content_root,
        &staging,
        password,
    ) {
        Ok(stats) => stats,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }
    };

    if stats.files == 0 {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(Error::PackageRejected("压缩包为空".to_string()));
    }

    if inspection.version_root != inspection.content_root {
        if let Err(error) =
            package::normalize_companion_manifest(&staging, inspection.companion.as_ref())
        {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }
    }
    // 体积与文件数量都不再拦安装：启动器是搬运工，不是守门员。
    // 磁盘不够时复制本身会报错，那才是真正该告诉用户的原因。
    if stats.files > MAX_ENTRIES {
        eprintln!("[miyin] 这个包文件很多（{} 个），导入会比较慢", stats.files);
    }

    // 覆盖已有版本时先把旧的挪到一边，切换成功后再删 ——
    // 中途失败还能把旧的改回来，不会两头落空
    let mut replaced: Option<PathBuf> = None;
    if target.exists() {
        let parked = safety::ensure_within(
            &slot_dir,
            &slot_dir.join(format!(".replaced-{}", unique_suffix())),
        )?;
        std::fs::rename(&target, &parked)?;
        replaced = Some(parked);
    }

    if let Err(error) = std::fs::rename(&staging, &target) {
        if let Some(parked) = &replaced {
            let _ = std::fs::rename(parked, &target);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error.into());
    }

    if let Some(parked) = replaced {
        // 面板数据不在包里：从旧目录搬进新目录；搬不动就把旧目录留着，
        // 宁可多一份目录，也不能把用户写的东西删掉
        if keep_panel_data(&parked, &target) {
            let _ = std::fs::remove_dir_all(parked);
        }
    }

    // 面板数据目录由启动器建好：清单里的 `--data-dir .miyin-data` 要靠它过静态校验
    let _ = std::fs::create_dir_all(target.join(super::PANEL_DATA_DIR));

    // 启用时地图该落到哪个子目录：以包内声明的资料片为准（进化包 -> swarm/evolution），
    // 声明与所选槽位对不上时退回槽位自己的子目录。
    let declared = inspection.campaign_type.clone();
    let target_sub = if declared.parent() == slot_kind {
        declared.sub_directory().map(str::to_string)
    } else {
        slot_kind.sub_directory().map(str::to_string)
    };

    // 封面：包自报的优先，其次按文件名特征找，都没有就用官方美术
    let cover = resolve_cover(&target, inspection.cover.as_deref());

    let variant = Variant {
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
        main_map: inspection.main_map.clone(),
        // 不写清单 = 还没配过 = 全挂（见 Variant::mounted_mods）
        mounted_mods: None,
        declared_mods: declared_mods_of(&inspection),
        doc: resolve_doc(&target, inspection.doc.as_deref()),
        target_sub,
        cover,
        tags: inspection.tags.clone(),
        registration_id: inspection.id.clone(),
        kind: inspection.kind,
        payloads: inspection.payloads.clone(),
        overrides: inspection.overrides.clone(),
        companion: inspection.companion.clone(),
    };

    // 最新的排在最前面；覆盖更新时先摘掉旧记录
    {
        let slot = index.slots.entry(slot_slug.to_string()).or_default();
        if let Some(replaced) = &overwrite_target {
            slot.variants.retain(|variant| variant.id != replaced.id);
        }
        slot.variants.insert(0, variant.clone());
    }

    // 补丁是全局库：新改版默认拿到全部现有补丁，逐个启用 / 调优先级。
    super::patch::attach_all_patches_to_variant(&mut index, slot_slug, &variant.id);
    library.save_index(&index)?;

    Ok(variant)
}

/// 把面板数据从被换下的旧版本目录搬进新目录；没有数据时返回 `true`（旧目录可以放心删）。
///
/// 返回 `false` = 搬不动：调用方必须留着旧目录，用户的东西还在里面。
fn keep_panel_data(old: &Path, new: &Path) -> bool {
    let from = old.join(super::PANEL_DATA_DIR);
    if !from.is_dir() {
        return true;
    }
    // 包不得自带这个目录；真带了也以用户数据为准（见 PANEL_DATA_DIR）
    let to = new.join(super::PANEL_DATA_DIR);
    let _ = std::fs::remove_dir_all(&to);
    crate::platform::move_path(&from, &to).is_ok()
}

/// 删旧版本目录之前，把它的面板数据挪到槽位目录下暂存；返回落脚点（没有数据返回 `None`）。
fn park_panel_data(library: &Library, slot_slug: &str, variant_id: &str) -> Option<PathBuf> {
    let slot_dir = library.slot_dir(slot_slug);
    let from = slot_dir.join(variant_id).join(super::PANEL_DATA_DIR);
    if !from.is_dir() {
        return None;
    }
    let parked = safety::ensure_within(
        &slot_dir,
        &slot_dir.join(format!(".panel-data-{}", unique_suffix())),
    )
    .ok()?;
    crate::platform::move_path(&from, &parked)
        .ok()
        .map(|()| parked)
}

/// 把暂存的面板数据放进新版本目录；搬不动就给一句提示，数据原样留在暂存处。
fn unpark_panel_data(
    library: &Library,
    slot_slug: &str,
    parked: Option<PathBuf>,
    variant_id: &str,
) -> Vec<String> {
    let Some(parked) = parked else {
        return Vec::new();
    };
    let to = library
        .slot_dir(slot_slug)
        .join(variant_id)
        .join(super::PANEL_DATA_DIR);
    match crate::platform::move_path(&parked, &to) {
        Ok(()) => Vec::new(),
        Err(error) => vec![format!(
            "面板数据没能跟着搬进新版本目录（{error}），原样留在 {}",
            parked.display()
        )],
    }
}

/// 删除库中的一个版本。若它正在启用，会先切回原版战役。
pub fn remove_variant(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
) -> Result<Vec<String>> {
    remove_variant_with(
        library,
        installation,
        slot_slug,
        variant_id,
        &mut AbortOnBusy,
    )
}

/// 同 [`remove_variant`]，但把「删不掉的文件怎么办」交给 `decision`。
pub fn remove_variant_with(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    require_slot(slot_slug)?;

    let mut index = library.index();
    let slot = index.slots.get(slot_slug).cloned().unwrap_or_default();

    if !slot.variants.iter().any(|variant| variant.id == variant_id) {
        return Err(Error::CampaignNotFound(variant_id.to_string()));
    }

    // **「装着没」看安装清单，不看 `slot.active`** —— 后者只记「最后选中的那个」：
    // 历史上多装的那几部、上次激活半途失败的、手改过索引的都不在里面。
    // 按 `active` 判会直接删库目录，把游戏目录里的文件和清单记录一起落下 ——
    // 从此没人认领（R4）。
    let manifest = Manifest::load_migrating(library.root(), installation);
    let owner = Owner::Campaign {
        slot: slot_slug.to_string(),
        variant: variant_id.to_string(),
    };
    let mut warnings = Vec::new();
    if !manifest.of(&owner).is_empty() {
        // 只撤**这一份**，不碰同槽位别的版本（`activate(None)` 会整槽撤掉）。
        // remove_owner 会自己保存索引，所以这里要把本地那份重新读一遍。
        warnings.extend(super::activation::remove_owner_with(
            library,
            installation,
            &owner,
            decision,
        )?);
        index = library.index();
    }

    let slot_dir = library.slot_dir(slot_slug);
    let dir = safety::ensure_within(&slot_dir, &slot_dir.join(variant_id))?;
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir)?;
    }

    if let Some(slot) = index.slots.get_mut(slot_slug) {
        slot.variants.retain(|variant| variant.id != variant_id);
    }
    index.bindings.remove(&binding_key(slot_slug, variant_id));
    library.save_index(&index)?;
    if let Err(error) =
        super::incremental_patch::delete_variant_backups(library, slot_slug, variant_id)
    {
        warnings.push(format!("无法清理该改版的版本备份：{error}"));
    }

    Ok(warnings)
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
/// 注意：改名**不会**改版本目录（目录名是补丁绑定的锚点），只改显示名。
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

/// 找出要覆盖的已有版本：先按注册 ID，再按名字。
fn find_existing<'a>(
    variants: &'a [Variant],
    incoming_id: Option<&str>,
    incoming_name: &str,
) -> Option<&'a Variant> {
    let by_id = incoming_id.and_then(|incoming| {
        variants.iter().find(|variant| {
            variant
                .registration_id
                .as_deref()
                .is_some_and(|existing| existing.eq_ignore_ascii_case(incoming))
        })
    });

    by_id.or_else(|| {
        variants
            .iter()
            .find(|variant| variant.name.eq_ignore_ascii_case(incoming_name))
    })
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
    let candidate = root.join(declared.replace('\\', "/"));
    let resolved = safety::ensure_within(root, &candidate).ok()?;
    if !resolved.is_file() {
        return None;
    }
    relative_to(root, &resolved)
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

// ---------- 来自 React 重构那条分支 ----------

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

/// 同 [`replace_variant_with_password`]，但把「删不掉的文件怎么办」交给 `decision`。
pub fn replace_variant_with(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    old_id: &str,
    package: &Path,
    password: Option<&str>,
    decision: &mut dyn BusyDecision,
) -> Result<Replaced> {
    require_slot(slot_slug)?;

    let index = library.index();
    let slot = index.slots.get(slot_slug).cloned().unwrap_or_default();
    let old = slot
        .variants
        .iter()
        .find(|item| item.id == old_id)
        .cloned()
        .ok_or_else(|| Error::CampaignNotFound(old_id.to_string()))?;

    // 「原来装着」同样按清单算：`slot.active` 只记最后选中的那一个（R4）。
    let was_installed = !Manifest::load_migrating(library.root(), installation)
        .of(&Owner::Campaign {
            slot: slot_slug.to_string(),
            variant: old_id.to_string(),
        })
        .is_empty();
    let keep_mods = old.mounted_mods.clone();
    let keep_main = old.main_map.clone();

    super::incremental_patch::reject_full_import(package)?;

    // 面板数据不在包里：删旧目录之前先挪出来，导完再放进新版本目录
    let parked_data = park_panel_data(library, slot_slug, old_id);

    // 旧的先走：会先切回原版（把游戏目录擦干净）、删目录、摘索引
    let mut warnings = remove_variant_with(library, installation, slot_slug, old_id, decision)?;

    // 新的进来 —— 用 Rename，id 由内容重新生成
    let mut variant = import_named_with_password(
        library,
        package,
        slot_slug,
        ImportMode::Rename,
        password,
        None,
    )?;
    warnings.extend(unpark_panel_data(
        library,
        slot_slug,
        parked_data,
        &variant.id,
    ));

    // 挂载清单**只是一份记录**：谁在名单里、谁就能铺；名单里有但包里没有的，铺的时候自然被忽略
    // （落盘只按包里的载荷走）。所以名单可以放心地"老 ∪ 新"。
    let old_keys = match &keep_mods {
        Some(list) => list.clone(),
        // 老记录没配过 = 全挂：那就拿旧包实际带的那些当"老名单"
        None => super::effective_mounted_mods(&old),
    };
    let new_keys = super::effective_mounted_mods(&variant);
    let added_mods: Vec<String> = new_keys
        .iter()
        .filter(|key| !old_keys.contains(key))
        .cloned()
        .collect();
    let mut merged = old_keys.clone();
    for key in &added_mods {
        if !merged.contains(key) {
            merged.push(key.clone());
        }
    }

    // 把记下的那几样贴回新版本身上（新包自己声明了的就不覆盖）
    let mut index = library.index();
    let mut updated = None;
    if let Some(entry) = index
        .slots
        .get_mut(slot_slug)
        .and_then(|item| item.variants.iter_mut().find(|item| item.id == variant.id))
    {
        entry.mounted_mods = Some(merged.clone());
        if entry.main_map.is_none() {
            entry.main_map = keep_main;
        }
        updated = Some(entry.clone());
    }
    if let Some(entry) = updated {
        variant = entry;
        library.save_index(&index)?;
    }

    // **跟着这一版来的模组记录要跟着改指**：它们只存元数据，内容就在版本目录里，
    // 记录不跟着改就会指向一个已经没了的目录（列表里还在，铺下去却没东西）。
    super::mods::repoint_campaign(library.root(), slot_slug, old_id, &variant.id)?;

    // 原来是装着的，装完再把新版本铺回去
    if was_installed {
        warnings.extend(super::activation::activate_with(
            library,
            installation,
            slot_slug,
            Some(&variant.id),
            decision,
        )?);
    }

    // 到这里新版才真的可用（库里写完 + 原来装着的也重新铺好），100% 放在这里。
    crate::progress::finish();
    variant.mounted_mods = Some(merged);
    Ok(Replaced {
        variant,
        added_mods,
        warnings,
    })
}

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
    Ok(find_existing(&existing.variants, inspection.id.as_deref(), &display_name).cloned())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replaced {
    pub variant: Variant,
    /// 新包里**多出来**的模组（挂载键）。已经按默认挂上了，界面拿它问一句要不要留。
    pub added_mods: Vec<String>,
    /// 本次操作里没能完成、需要用户留意的提示（例如文件被占用而跳过）。
    pub warnings: Vec<String>,
}
