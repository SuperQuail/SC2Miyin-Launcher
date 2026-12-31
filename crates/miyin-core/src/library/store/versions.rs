//! 同一卡片的可切换版本。索引只登记当前版本，历史内容和元数据按槽位、目录标识隔离。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{AbortOnBusy, ImportMode, Library, Update, Variant, package, transaction};
use crate::campaign::metadata::PackageKind;
use crate::error::{Error, Result};
use crate::library::{LibraryIndex, incremental_patch as patch, now_seconds, require_slot};
use crate::sc2::Installation;
use patch::paths;

pub(in crate::library::store) mod storage;
pub(super) use storage::{archive, remove_all};

/// 当前版本与历史版本的显示信息。历史标识由本地生成，与包内路径无关。
#[derive(Serialize, Debug)]
pub struct VersionRow {
    pub id: String,
    pub version: Option<String>,
    pub size_bytes: u64,
    pub imported_at: u64,
    pub source: Option<String>,
}

/// 以当前版本指纹拒绝过期的删除和更新请求。
#[derive(Serialize, Debug)]
pub struct Versions {
    pub current: VersionRow,
    pub history: Vec<VersionRow>,
}

/// 预览时核对的包身份、版本和改动范围。
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Preview {
    pub incremental: bool,
    #[serde(default)]
    pub targets: Vec<String>,
    pub name: String,
    pub registration_id: Option<String>,
    pub version: String,
    pub writes: usize,
    pub deletes: usize,
    pub bytes: u64,
}

/// 删除当前版需要明确接替版本，只有无历史时才接受删除整个改版。
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Deactivate,
    Import { preview: Preview },
    Switch { id: String },
    Delete { id: String },
    DeleteCurrent { replacement: String },
    DeleteLast,
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::PackageRejected(reason.into())
}

fn row(v: &Variant, id: String) -> VersionRow {
    VersionRow {
        id,
        version: v.version.clone(),
        size_bytes: v.size_bytes,
        imported_at: v.imported_at,
        source: v.source.clone(),
    }
}

fn fingerprint(v: &Variant) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(v)?)))
}

/// 只读查询，不扫描或修改游戏和玩家存档目录。
pub fn list(library: &Library, slot: &str, variant_id: &str) -> Result<Versions> {
    let _guard = patch::edit()?;
    let mut index = library.read_index()?;
    let current = patch::find(&mut index, slot, variant_id)?;
    let history = storage::history(library, slot, variant_id)?;
    Ok(Versions {
        current: row(current, fingerprint(current)?),
        history,
    })
}

fn check_unique(index: &LibraryIndex, slot: &str, old: &Variant, name: &str) -> Result<()> {
    if !patch::matches_name(old, name) {
        return Err(invalid(
            "包内名称或注册 ID 与所选 Mod 不符。请核对更新包，其他 Mod 请从战役库单独导入。",
        ));
    }
    if index.slots.iter().any(|(slug, entry)| {
        entry
            .variants
            .iter()
            .any(|v| (slug != slot || v.id != old.id) && patch::matches_name(v, name))
    }) {
        return Err(invalid(
            "库中有多个同名 Mod，无法确认更新目标。请使用指定注册 ID 的包。",
        ));
    }
    Ok(())
}

fn full_preview(
    index: &LibraryIndex,
    slot: &str,
    old: &Variant,
    package: &package::PackageInspection,
) -> Result<Preview> {
    if package.has_blocking_issue() {
        return Err(invalid(
            package
                .issues
                .iter()
                .find(|issue| issue.level == crate::campaign::HealthLevel::Broken)
                .map_or("无法读取更新包，请检查包内容。", |issue| {
                    issue.message.as_str()
                }),
        ));
    }
    if package.kind != PackageKind::Campaign
        || package
            .suggested_slot
            .as_deref()
            .is_some_and(|slug| slug != slot)
    {
        return Err(invalid(
            "所选文件是覆盖补丁或属于其他战役。请从战役库导入对应的包。",
        ));
    }
    match (&old.registration_id, &package.id) {
        (Some(a), Some(b)) if !a.is_empty() && a.eq_ignore_ascii_case(b) => (),
        (Some(_), Some(_)) => return Err(invalid("同名包的注册 ID 与此 Mod 不符。请核对更新包。")),
        _ => {
            let name = package
                .name
                .as_deref()
                .ok_or_else(|| invalid("完整包缺少可匹配的名称或注册 ID，请核对包内元数据。"))?;
            check_unique(index, slot, old, name)?;
            if let (Some(a), Some(b)) = (&old.author, &package.author)
                && [a, b]
                    .iter()
                    .all(|s| !s.is_empty() && s.as_str() != package::UNKNOWN_AUTHOR)
                && !a.eq_ignore_ascii_case(b)
            {
                return Err(invalid(
                    "同名包的作者与此 Mod 不符。请使用指定注册 ID 的更新包。",
                ));
            }
        }
    }
    let version = package
        .version
        .clone()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid("完整包未声明版本号，请核对包内元数据。"))?;
    Ok(Preview {
        incremental: false,
        targets: Vec::new(),
        name: package.name.clone().unwrap_or_else(|| old.name.clone()),
        registration_id: package.id.clone(),
        version,
        writes: package.entry_count,
        deletes: 0,
        bytes: package.unpacked_bytes,
    })
}

fn delta_preview(
    index: &LibraryIndex,
    slot: &str,
    old: &Variant,
    p: &patch::PatchPreview,
) -> Result<Preview> {
    check_unique(index, slot, old, &p.mod_name)?;
    let deletes = p
        .entries
        .iter()
        .filter(|entry| entry.action == patch::PatchAction::Delete)
        .count();
    Ok(Preview {
        incremental: true,
        targets: p.target_versions.clone(),
        name: p.mod_name.clone(),
        registration_id: None,
        version: p.target_version.clone(),
        writes: p.entries.len() - deletes,
        deletes,
        bytes: p.entries.iter().map(|entry| entry.size).sum(),
    })
}

fn check_new(library: &Library, slot: &str, old: &Variant, preview: &Preview) -> Result<()> {
    if old.version.as_ref() == Some(&preview.version)
        || storage::history(library, slot, &old.id)?
            .iter()
            .any(|row| row.version.as_ref() == Some(&preview.version))
    {
        return Err(invalid("此版本已在库中，请直接切换。"));
    }
    Ok(())
}

/// 预览所选卡片的更新，聚合增量取当前基线可达的最新版本。
pub fn preview(library: &Library, slot: &str, variant_id: &str, path: &Path) -> Result<Preview> {
    preview_selected(library, slot, variant_id, path, None)
}

/// 聚合包可以明确指定中间版本。提交时按同一路线重新验证预览。
pub fn preview_selected(
    library: &Library,
    slot: &str,
    variant_id: &str,
    path: &Path,
    target_version: Option<&str>,
) -> Result<Preview> {
    preview_selected_with_password(library, slot, variant_id, path, target_version, None)
}

pub fn preview_selected_with_password(
    library: &Library,
    slot: &str,
    variant_id: &str,
    path: &Path,
    target_version: Option<&str>,
    password: Option<&str>,
) -> Result<Preview> {
    let _guard = patch::edit()?;
    let mut index = library.read_index()?;
    let old = patch::find(&mut index, slot, variant_id)?.clone();
    let root = patch::variant_root(library, slot, variant_id)?;
    let result = match patch::version_update(path, &old, &root, target_version, None)? {
        Some(p) => delta_preview(&index, slot, &old, &p)?,
        None if target_version.is_some() => return Err(invalid("更新包类型已变化，请重新预览。")),
        None => {
            let info = package::inspect_with_password(path, password)?;
            if info.needs_password {
                return Err(Error::PasswordRequired("请输入更新包密码".into()));
            }
            full_preview(&index, slot, &old, &info)?
        }
    };
    check_new(library, slot, &old, &result)?;
    Ok(result)
}

/// 仅替换本卡片。已启用时同步更新游戏文件，索引与游戏文件同时成功才提交。
pub fn manage(
    library: &Library,
    installation: &Installation,
    slot: &str,
    variant_id: &str,
    expected: &str,
    action: Action,
    path: Option<&Path>,
) -> Result<Vec<String>> {
    manage_with_password(
        library,
        installation,
        slot,
        variant_id,
        expected,
        action,
        (path, None),
    )
}

pub fn manage_with_password(
    library: &Library,
    installation: &Installation,
    slot: &str,
    variant_id: &str,
    expected: &str,
    action: Action,
    source: (Option<&Path>, Option<&str>),
) -> Result<Vec<String>> {
    let (path, password) = source;
    let _guard = patch::edit()?;
    let mut index = library.read_index()?;
    let old = patch::find(&mut index, slot, variant_id)?.clone();
    let target = patch::variant_root(library, slot, variant_id)?;
    if fingerprint(&old)? != expected {
        return Err(invalid("当前版本已变化，请刷新后重试。"));
    }
    if let Action::Delete { id } = &action {
        return storage::remove_one(library, slot, variant_id, id);
    }
    if matches!(action, Action::Deactivate) {
        return super::deactivate_locked(
            library,
            installation,
            slot,
            variant_id,
            &mut AbortOnBusy,
        )?
        .ok_or_else(|| invalid("此 Mod 已停用，请刷新后重试。"));
    }
    if matches!(action, Action::DeleteLast) {
        if !storage::history(library, slot, variant_id)?.is_empty() {
            return Err(invalid("仍有其他版本，请刷新后选择接替版本。"));
        }
        return super::remove_locked(library, installation, slot, variant_id, &mut AbortOnBusy);
    }
    let work = tempfile::Builder::new()
        .prefix(".versions-")
        .tempdir_in(library.slot_dir(slot))?;
    let changed = || invalid("更新包或当前版本已变化，请重新预览。");
    let discard = matches!(action, Action::DeleteCurrent { .. });
    let mut consumed = None;
    let mut affected: Option<Vec<String>> = None;
    let (mut next, staged) = match action {
        Action::Import { preview } => {
            let path = path.ok_or_else(|| invalid("请选择更新包。"))?;
            check_new(library, slot, &old, &preview)?;
            if !preview.incremental {
                let inspection = package::inspect_with_password(path, password)?;
                if full_preview(&index, slot, &old, &inspection)? != preview {
                    return Err(changed());
                }
                let result = super::import_inspected(
                    library,
                    path,
                    slot,
                    ImportMode::Overwrite,
                    (password, None),
                    Some(Update {
                        installation,
                        decision: &mut AbortOnBusy,
                        explicit_id: Some(variant_id),
                    }),
                    inspection,
                )?;
                crate::progress::finish();
                return Ok(result.warnings);
            }
            let staged = work.path().join("new");
            fs::create_dir(&staged)?;
            let mut next = old.clone();
            let info = patch::version_update(
                path,
                &old,
                &target,
                Some(&preview.version),
                Some((&staged, &mut next)),
            )?
            .ok_or_else(changed)?;
            if delta_preview(&index, slot, &old, &info)? != preview {
                return Err(changed());
            }
            affected = Some(
                info.entries
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect(),
            );
            next.source = path.file_name().map(|s| s.to_string_lossy().into_owned());
            next.imported_at = now_seconds();
            next.note_files = crate::library::author_notes::collect(&staged);
            next.doc = super::resolve_doc(&staged, next.doc.as_deref());
            next.cover = super::resolve_cover(&staged, next.cover.as_deref());
            (next, staged)
        }
        Action::Switch { id } | Action::DeleteCurrent { replacement: id } => {
            let (next, entry) = storage::load(library, slot, variant_id, &id)?;
            let staged = match storage::kind(&entry)? {
                storage::Kind::Delta => {
                    let staged = work.path().join("history");
                    affected = storage::materialize_delta(&target, &entry, &staged)?;
                    staged
                }
                storage::Kind::Snapshot => {
                    let staged = work.path().join("snapshot");
                    storage::materialize_snapshot(&entry, &staged)?;
                    staged
                }
                storage::Kind::Legacy => {
                    let files = entry.join("files");
                    storage::validate_tree(&files)?;
                    files
                }
            };
            for payload in &next.payloads {
                let path = staged.join(&payload.source);
                if paths::metadata(&path)?.is_none_or(|m| m.is_dir() != payload.expanded) {
                    return Err(invalid(format!(
                        "历史版本缺少地图或模组，请检查版本目录：{}",
                        payload.source
                    )));
                }
            }
            consumed = Some(entry);
            (next, staged)
        }
        _ => return Err(invalid("版本操作无效。")),
    };
    next.save_identity = Some(crate::saves::identity_of(&old));
    if next.registration_id.is_none() {
        next.registration_id.clone_from(&old.registration_id);
    }
    *patch::find(&mut index, slot, variant_id)? = next.clone();
    let archive = if discard {
        storage::discard(library, slot, &old, affected)?
    } else {
        archive(library, slot, &old, affected)?
    };
    let mut warnings = transaction::publish(work, &target, &staged, Some(archive), || {
        transaction::reinstall(
            library,
            &index,
            slot,
            &next,
            Update {
                installation,
                decision: &mut AbortOnBusy,
                explicit_id: Some(variant_id),
            },
        )
    })?;
    if let Some(entry) = consumed {
        match storage::clean_record(&entry) {
            Ok(()) => {
                if let Err(error) = storage::collect_garbage(library, slot, variant_id) {
                    warnings.push(format!("共享历史内容清理失败：{error}"));
                }
            }
            Err(error) => warnings.push(format!("版本已切换，旧记录清理失败：{error}")),
        }
    }
    Ok(warnings)
}
