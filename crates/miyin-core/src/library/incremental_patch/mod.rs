//! Incremental patches for campaign variants and their version backups.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::{Library, LibraryIndex, Variant};
use crate::error::{Error, Result};

mod package;
pub(super) mod paths;
pub(crate) use paths::patch_target as validate_patch_target;
#[cfg(test)]
mod tests;
mod transaction;
mod versions;
pub(super) use versions::version_update;

/// At this size the player must explicitly decide whether to retain a backup.
pub const BACKUP_THRESHOLD: u64 = 50_000_000;
static EDIT: Mutex<()> = Mutex::new(());

/// Identity and supported baselines declared by a patch package.
#[derive(Debug, Serialize)]
pub struct PatchPackage {
    pub mod_name: String,
    pub available_from_versions: Vec<String>,
    pub latest_version: String,
}

/// An installed variant and the versions reachable from its current version.
#[derive(Debug, Serialize)]
pub struct PatchTarget {
    pub slot: String,
    pub variant_id: String,
    pub variant_name: String,
    pub current_version: String,
    pub target_versions: Vec<String>,
}

/// The effect of a patch on an individual file.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchAction {
    Add,
    Replace,
    Delete,
}

/// A file affected by the selected route, relative to the variant root.
#[derive(Debug, Serialize)]
pub struct PatchEntry {
    pub path: String,
    pub action: PatchAction,
    pub existing_bytes: u64,
    pub size: u64,
}

/// Whether a backup is automatic or needs an explicit choice.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupPolicy {
    Automatic,
    ChoiceRequired,
}

/// Player decision for large backups.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupChoice {
    Retain,
    Discard,
}

/// The selected route and its net effect on the installed variant.
#[derive(Debug, Serialize)]
pub struct PatchPreview {
    pub mod_name: String,
    pub from_version: String,
    pub target_versions: Vec<String>,
    pub target_version: String,
    pub entries: Vec<PatchEntry>,
    pub existing_bytes: u64,
    pub backup_policy: BackupPolicy,
}

/// A retained snapshot that can undo a version transition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionBackup {
    pub id: String,
    pub from_version: String,
    pub to_version: String,
    pub size_bytes: u64,
    pub created_at: u64,
}

/// The final library version and optionally its retained backup.
#[derive(Debug, Serialize)]
pub struct PatchApplied {
    pub version: String,
    pub backup: Option<VersionBackup>,
}

/// 排除增量补丁后，普通 ZIP 的预检可以复用清单。加密包仍走完整的验密流程。
pub(crate) fn full_import_listing(source: &Path) -> Result<Option<Vec<crate::archive::RawEntry>>> {
    let Some(entries) = package::zip_listing(source)? else {
        return Ok(None);
    };
    if package::has_marker(&entries) {
        return Err(invalid("请在「管理此 Mod → 版本管理」导入增量更新包"));
    }
    Ok((!entries.iter().any(|entry| entry.encrypted)).then_some(entries))
}

/// Identify an incremental ZIP without interpreting a regular campaign or overlay as a patch.
pub fn inspect(source: &Path) -> Result<Option<PatchPackage>> {
    Ok(package::open(source)?.map(|package| package.summary()))
}

/// Read the package once and identify compatible library variants.
pub fn targets(
    library: &Library,
    source: &Path,
) -> Result<Option<(PatchPackage, Vec<PatchTarget>)>> {
    let Some(package) = package::open(source)? else {
        return Ok(None);
    };
    let mut targets = Vec::new();
    for (slot, entry) in library.index().slots {
        for variant in entry.variants {
            if !matches_name(&variant, &package.name) {
                continue;
            }
            let Some(current_version) = variant.version else {
                continue;
            };
            let Ok(route) = package.route(&current_version) else {
                continue;
            };
            targets.push(PatchTarget {
                slot: slot.clone(),
                variant_id: variant.id,
                variant_name: variant.name,
                current_version,
                target_versions: package.targets(route),
            });
        }
    }
    Ok(Some((package.summary(), targets)))
}

/// Preview a route from the current variant version to the selected or latest target.
pub fn preview(
    library: &Library,
    source: &Path,
    slot: &str,
    variant_id: &str,
    target_version: Option<&str>,
) -> Result<PatchPreview> {
    let _guard = edit()?;
    let package = open(source)?;
    let variant = current(library, slot, variant_id)?;
    let root = variant_root(library, slot, variant_id)?;
    Ok(plan(&package, &variant, &root, target_version)?.preview)
}

/// Verify the package and apply a route, retaining a backup according to the current preview.
pub fn apply(
    library: &Library,
    source: &Path,
    slot: &str,
    variant_id: &str,
    target_version: Option<&str>,
    backup_choice: Option<BackupChoice>,
) -> Result<PatchApplied> {
    apply_checked(
        library,
        source,
        slot,
        variant_id,
        target_version,
        backup_choice,
        |_| Ok(()),
    )
}

/// Recheck the caller's confirmed preview under the same operation lock before writing.
pub fn apply_checked(
    library: &Library,
    source: &Path,
    slot: &str,
    variant_id: &str,
    target_version: Option<&str>,
    backup_choice: Option<BackupChoice>,
    confirm: impl FnOnce(&PatchPreview) -> Result<()>,
) -> Result<PatchApplied> {
    let _guard = edit()?;
    let package = open(source)?;
    let mut index = library.index();
    let variant = find(&mut index, slot, variant_id)?;
    let root = variant_root(library, slot, variant_id)?;
    require_inactive(library, slot, variant_id)?;
    let plan = plan(&package, variant, &root, target_version)?;
    confirm(&plan.preview)?;
    let retain = match (plan.preview.backup_policy, backup_choice) {
        (BackupPolicy::Automatic, _) | (_, Some(BackupChoice::Retain)) => true,
        (_, Some(BackupChoice::Discard)) => false,
        (_, None) => return Err(invalid("此更新需要确认是否保留版本备份")),
    };
    let backup = VersionBackup {
        id: format!("{}", super::unique_suffix()),
        from_version: plan.preview.from_version,
        to_version: plan.preview.target_version.clone(),
        size_bytes: plan.preview.existing_bytes,
        created_at: super::now_seconds(),
    };
    let txn = transaction::Transaction::new(&root)?;
    package.stage(plan.route, &txn.staged)?;
    let files = txn.snapshot(&root, &plan.preview.entries)?;
    let previous = transaction::VariantContent::capture(variant);
    txn.save_snapshot(&backup, &files, &previous)?;
    txn.commit(&root, &files, |txn, created| {
        transaction::install(&root, &txn.staged, &files, created)?;
        let variant = find(&mut index, slot, variant_id)?;
        transaction::refresh(variant, &root, &plan.preview.entries)?;
        variant.version = Some(backup.to_version.clone());
        variant.note_files = super::author_notes::collect(&root);
        if retain {
            txn.publish(library, slot, variant_id, &backup.id)?;
        }
        library.save_index(&index)
    })?;
    Ok(PatchApplied {
        version: backup.to_version.clone(),
        backup: retain.then_some(backup),
    })
}

/// List the saved transitions for a variant, newest first.
pub fn list_backups(library: &Library, slot: &str, variant_id: &str) -> Result<Vec<VersionBackup>> {
    let _guard = edit()?;
    transaction::list_backups(library, slot, variant_id)
}

/// Delete one retained backup.
pub fn delete_backup(
    library: &Library,
    slot: &str,
    variant_id: &str,
    backup_id: &str,
) -> Result<()> {
    let _guard = edit()?;
    transaction::delete_backup(library, slot, variant_id, Some(backup_id))
}

/// Undo one transition when its destination still matches the current version.
pub fn restore_backup(
    library: &Library,
    slot: &str,
    variant_id: &str,
    backup_id: &str,
) -> Result<()> {
    restore_for_installation(library, None, slot, variant_id, backup_id)
}

/// 桌面端恢复旧式备份时同步游戏目录；离线调用仍需先停用。
pub fn restore_for_installation(
    library: &Library,
    installation: Option<&crate::sc2::Installation>,
    slot: &str,
    variant_id: &str,
    backup_id: &str,
) -> Result<()> {
    let _guard = edit()?;
    let mut index = library.read_index()?;
    let variant = find(&mut index, slot, variant_id)?;
    let root = variant_root(library, slot, variant_id)?;
    if installation.is_none() {
        require_inactive(library, slot, variant_id)?;
    }
    let saved = transaction::load_backup(library, slot, variant_id, backup_id)?;
    if variant.version.as_deref() != Some(&saved.info.to_version) {
        return Err(invalid("当前版本与备份的目标版本不一致"));
    }
    let work = tempfile::Builder::new()
        .prefix(".restore-")
        .tempdir_in(library.slot_dir(slot))?;
    let staged = work.path().join("new");
    std::fs::create_dir(&staged)?;
    let entries = saved.entries_for_restore(&root, &staged)?;
    versions::complete_tree(&root, &staged, &entries)?;
    let old = variant.clone();
    saved.content.restore(variant);
    variant.version = Some(saved.info.from_version);
    variant.note_files = super::author_notes::collect(&staged);
    super::store::publish_restored(
        library,
        slot,
        &old,
        work,
        &root,
        &staged,
        || match installation {
            Some(installation) => {
                super::store::sync_variant(library, installation, &index, slot, variant_id)
            }
            None => library.save_index(&index),
        },
    )?;
    transaction::delete_backup(library, slot, variant_id, Some(backup_id))
}

struct Plan<'a> {
    route: &'a [usize],
    preview: PatchPreview,
}

fn plan<'a>(
    package: &'a package::Package,
    variant: &Variant,
    root: &Path,
    target: Option<&str>,
) -> Result<Plan<'a>> {
    if !matches_name(variant, &package.name) {
        return Err(invalid("补丁模组名称与所选改版不匹配"));
    }
    let from_version = variant
        .version
        .clone()
        .ok_or_else(|| invalid("所选改版未记录版本号"))?;
    let full = package.route(&from_version)?;
    let target_versions = package.targets(full);
    let end = match target {
        None => full.len(),
        Some(target) => {
            let version = package::parse_version(target)?;
            target_versions
                .iter()
                .position(|item| package::parse_version(item).is_ok_and(|v| v == version))
                .map(|i| i + 1)
                .ok_or_else(|| invalid("所选目标版本不可达"))?
        }
    };
    let route = &full[..end];
    let target_version = target_versions[end - 1].clone();
    let mut existing_bytes = 0u64;
    let mut entries = Vec::new();
    for change in package.changes(route)? {
        let previous = paths::lookup(root, &change.path, false)?;
        let action = match (previous.is_some(), change.write.is_some()) {
            (true, true) => PatchAction::Replace,
            (false, true) => PatchAction::Add,
            (true, false) => PatchAction::Delete,
            (false, false) => continue,
        };
        let size = change.write.map_or(0, |write| write.size);
        let old_size = previous.map_or(0, |metadata| metadata.len());
        existing_bytes = existing_bytes
            .checked_add(old_size)
            .ok_or_else(|| invalid("备份体积超出支持范围"))?;
        entries.push(PatchEntry {
            path: change.path,
            action,
            existing_bytes: old_size,
            size,
        });
    }
    Ok(Plan {
        route,
        preview: PatchPreview {
            mod_name: package.name.clone(),
            from_version,
            target_versions,
            target_version,
            entries,
            existing_bytes,
            backup_policy: if existing_bytes < BACKUP_THRESHOLD {
                BackupPolicy::Automatic
            } else {
                BackupPolicy::ChoiceRequired
            },
        },
    })
}

pub(super) fn matches_name(variant: &Variant, name: &str) -> bool {
    variant.name.eq_ignore_ascii_case(name)
        || variant
            .registration_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(name))
}

fn current(library: &Library, slot: &str, variant_id: &str) -> Result<Variant> {
    library
        .variant(slot, variant_id)
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_owned()))
}

pub(super) fn find<'a>(
    index: &'a mut LibraryIndex,
    slot: &str,
    variant_id: &str,
) -> Result<&'a mut Variant> {
    index
        .slots
        .get_mut(slot)
        .and_then(|entry| entry.variants.iter_mut().find(|v| v.id == variant_id))
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_owned()))
}

pub(super) fn variant_root(library: &Library, slot: &str, variant_id: &str) -> Result<PathBuf> {
    super::require_slot(slot)?;
    paths::component(variant_id)?;
    let root = paths::root(library.root())?;
    let relative = format!("campaigns/{slot}/{variant_id}");
    if paths::lookup(&root, &relative, true)?.is_none() {
        return Err(Error::CampaignNotFound(variant_id.to_owned()));
    }
    Ok(root.join(relative))
}

pub(super) fn require_inactive(library: &Library, slot: &str, variant_id: &str) -> Result<()> {
    let manifest_path = super::Manifest::path(library.root());
    let manifest: super::Manifest = match std::fs::File::open(manifest_path) {
        Ok(file) => serde_json::from_reader(std::io::BufReader::new(file))
            .map_err(|error| invalid(format!("无法验证改版的安装状态：{error}")))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let owner = super::Owner::Campaign {
        slot: slot.to_owned(),
        variant: variant_id.to_owned(),
    };
    if !manifest.of(&owner).is_empty() {
        return Err(invalid("请先停用此改版，再更新、切换或删除当前版本"));
    }
    Ok(())
}

fn open(source: &Path) -> Result<package::Package> {
    package::open(source)?.ok_or_else(|| invalid("所选文件不是增量补丁包"))
}

pub(super) fn edit() -> Result<std::sync::MutexGuard<'static, ()>> {
    EDIT.lock().map_err(|_| invalid("增量补丁操作异常中断"))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::PackageRejected(message.into())
}
