//! File snapshots and rollback for library-only writes.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{PatchAction, PatchEntry, VersionBackup, invalid, paths};
use crate::campaign::package::{self, Payload};
use crate::error::Result;
use crate::library::{Library, Variant, unique_suffix};

#[derive(Serialize, Deserialize)]
pub(super) struct VariantContent {
    payloads: Vec<Payload>,
    map_count: usize,
    mod_count: usize,
    size_bytes: u64,
}

impl VariantContent {
    pub(super) fn capture(variant: &Variant) -> Self {
        Self {
            payloads: variant.payloads.clone(),
            map_count: variant.map_count,
            mod_count: variant.mod_count,
            size_bytes: variant.size_bytes,
        }
    }

    pub(super) fn restore(self, variant: &mut Variant) {
        variant.payloads = self.payloads;
        variant.map_count = self.map_count;
        variant.mod_count = self.mod_count;
        variant.size_bytes = self.size_bytes;
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedFile {
    path: String,
    // The previous size, or None if the path must be removed during rollback.
    before: Option<u64>,
    write: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    pub info: VersionBackup,
    pub content: VariantContent,
    files: Vec<SavedFile>,
    #[serde(skip)]
    root: PathBuf,
}

impl Snapshot {
    pub(super) fn entries_for_restore(
        &self,
        root: &Path,
        staged: &Path,
    ) -> Result<Vec<PatchEntry>> {
        let mut entries = Vec::new();
        for file in &self.files {
            let current = paths::lookup(root, &file.path, false)?;
            let action = match (file.before, current.is_some()) {
                (Some(size), exists) => {
                    let relative = format!("files/{}", file.path);
                    if paths::lookup(&self.root, &relative, false)?.map(|m| m.len()) != Some(size) {
                        return Err(invalid(format!("备份文件缺失或大小不符：{}", file.path)));
                    }
                    paths::create_parents(staged, &file.path, &mut Vec::new())?;
                    crate::platform::copy_file_retry(
                        &self.root.join(relative),
                        &staged.join(&file.path),
                    )?;
                    if exists {
                        PatchAction::Replace
                    } else {
                        PatchAction::Add
                    }
                }
                (None, true) => PatchAction::Delete,
                (None, false) => continue,
            };
            entries.push(PatchEntry {
                path: file.path.clone(),
                action,
                existing_bytes: current.map_or(0, |m| m.len()),
                size: file.before.unwrap_or(0),
            });
        }
        Ok(entries)
    }
}

pub(super) struct Transaction {
    root: PathBuf,
    pub staged: PathBuf,
    snapshot: RefCell<PathBuf>,
}

#[derive(Default)]
pub(super) struct Journal {
    created: Vec<PathBuf>,
    changed: usize,
}

impl Transaction {
    pub(super) fn new(variant: &Path) -> Result<Self> {
        let parent = variant.parent().ok_or_else(|| invalid("改版目录无效"))?;
        let root = parent.join(format!(".incremental-{}", unique_suffix()));
        fs::create_dir(&root)?;
        let txn = Self {
            staged: root.join("staged"),
            snapshot: RefCell::new(root.join("snapshot")),
            root,
        };
        fs::create_dir(&txn.staged)?;
        fs::create_dir(&*txn.snapshot.borrow())?;
        Ok(txn)
    }

    pub(super) fn snapshot(&self, root: &Path, entries: &[PatchEntry]) -> Result<Vec<SavedFile>> {
        let mut files = Vec::with_capacity(entries.len());
        let snapshot = self.snapshot.borrow();
        for entry in entries {
            let before = paths::lookup(root, &entry.path, false)?.map(|m| m.len());
            let expected = (entry.action != PatchAction::Add).then_some(entry.existing_bytes);
            if before != expected {
                return Err(invalid(format!("文件已更改，请重新预览：{}", entry.path)));
            }
            if let Some(size) = before {
                let destination = format!("files/{}", entry.path);
                paths::create_parents(&snapshot, &destination, &mut Vec::new())?;
                if crate::platform::copy_file_retry(
                    &root.join(&entry.path),
                    &snapshot.join(&destination),
                )? != size
                {
                    return Err(invalid(format!("备份期间文件已更改：{}", entry.path)));
                }
            }
            files.push(SavedFile {
                path: entry.path.clone(),
                before,
                write: entry.action != PatchAction::Delete,
            });
        }
        Ok(files)
    }

    pub(super) fn save_snapshot(
        &self,
        info: &VersionBackup,
        files: &[SavedFile],
        content: &VariantContent,
    ) -> Result<()> {
        let file = File::create_new(self.snapshot.borrow().join("backup.json"))?;
        serde_json::to_writer(&file, &(info, content, files))?;
        file.sync_all()?;
        Ok(())
    }

    pub(super) fn publish(
        &self,
        library: &Library,
        slot: &str,
        variant_id: &str,
        id: &str,
    ) -> Result<()> {
        let root = paths::root(library.root())?;
        let relative = backup_path(slot, variant_id, Some(id))?;
        if paths::lookup(&root, &relative, true)?.is_some() {
            return Err(invalid("版本备份标识已经存在"));
        }
        paths::create_parents(&root, &relative, &mut Vec::new())?;
        let target = root.join(relative);
        crate::platform::rename_retry(&self.snapshot.borrow(), &target)?;
        self.snapshot.replace(target);
        Ok(())
    }

    pub(super) fn commit(
        mut self,
        root: &Path,
        files: &[SavedFile],
        operation: impl FnOnce(&Self, &mut Journal) -> Result<()>,
    ) -> Result<()> {
        let mut journal = Journal::default();
        let Err(error) = operation(&self, &mut journal) else {
            return Ok(());
        };
        let snapshot = self.snapshot.borrow().clone();
        let result = undo(root, &snapshot, &files[..journal.changed], &journal.created);
        if let Err(rollback_error) = result {
            // Leave the snapshot and its manifest intact for manual recovery.
            let location = snapshot.display();
            self.root.clear();
            return Err(invalid(format!(
                "补丁写入失败（{error}），自动恢复失败（{rollback_error}）。备份保留在 {location}"
            )));
        }
        if !snapshot.starts_with(&self.root) {
            fs::remove_dir_all(snapshot)?;
        }
        Err(error)
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if !self.root.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

pub(super) fn install(
    root: &Path,
    staged: &Path,
    files: &[SavedFile],
    journal: &mut Journal,
) -> Result<()> {
    for file in files {
        let target = root.join(&file.path);
        if file.write {
            paths::create_parents(root, &file.path, &mut journal.created)?;
            // Both paths are on the same volume. Rename atomically replaces an existing file.
            crate::platform::replace_file(&staged.join(&file.path), &target)?;
        } else {
            crate::platform::remove_file_retry(&target)?;
        }
        journal.changed += 1;
    }
    Ok(())
}

fn undo(root: &Path, snapshot: &Path, files: &[SavedFile], created: &[PathBuf]) -> Result<()> {
    for file in files.iter().rev() {
        let target = root.join(&file.path);
        if file.before.is_some() {
            crate::platform::copy_file_retry(&snapshot.join("files").join(&file.path), &target)?;
        } else if let Err(error) = crate::platform::remove_file_retry(&target)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error.into());
        }
    }
    for path in created.iter().rev() {
        fs::remove_dir(path)?;
    }
    Ok(())
}

pub(super) fn refresh(variant: &mut Variant, root: &Path, entries: &[PatchEntry]) -> Result<()> {
    let mut affected = BTreeSet::new();
    for entry in entries {
        variant.size_bytes = variant
            .size_bytes
            .saturating_sub(entry.existing_bytes)
            .saturating_add(entry.size);
        if let Some(payload) = package::payload_root(Path::new(&entry.path)) {
            affected.insert(payload);
        }
    }
    let mirror = root.join("Mods").is_dir() && root.join("Maps").is_dir();
    for (source, is_mod) in affected {
        let target = root.join(&source);
        let metadata = paths::metadata(&target)?;
        let index = variant
            .payloads
            .iter()
            .position(|payload| payload.source == source);
        let Some(metadata) = metadata.filter(|m| m.is_file() || has_files(&target)) else {
            if let Some(index) = index {
                variant.payloads.remove(index);
            }
            continue;
        };
        if let Some(index) = index {
            variant.payloads[index].expanded = metadata.is_dir();
        } else {
            variant.payloads.push(Payload {
                target: package::payload_target(&source, is_mod, "", mirror),
                source,
                is_mod,
                expanded: metadata.is_dir(),
            });
        }
    }
    (variant.map_count, variant.mod_count) = package::count_payloads(&variant.payloads);
    Ok(())
}

fn has_files(path: &Path) -> bool {
    walkdir::WalkDir::new(path)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .any(|entry| entry.is_ok_and(|entry| entry.file_type().is_file()))
}

fn backup_path(slot: &str, variant_id: &str, id: Option<&str>) -> Result<String> {
    crate::library::require_slot(slot)?;
    paths::component(variant_id)?;
    let mut relative = format!("version-backups/{slot}/{variant_id}");
    if let Some(id) = id {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("版本备份标识无效"));
        }
        relative.push('/');
        relative.push_str(id);
    }
    Ok(relative)
}

pub(super) fn list_backups(
    library: &Library,
    slot: &str,
    variant_id: &str,
) -> Result<Vec<VersionBackup>> {
    let relative = backup_path(slot, variant_id, None)?;
    if !library.root().exists() {
        return Ok(Vec::new());
    }
    let root = paths::root(library.root())?;
    if paths::lookup(&root, &relative, true)?.is_none() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for directory in fs::read_dir(root.join(relative))? {
        let directory = directory?;
        let name = directory.file_name();
        if let Some(id) = name
            .to_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            && directory.file_type()?.is_dir()
        {
            backups.push(load_backup(library, slot, variant_id, id)?.info);
        }
    }
    backups.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
    Ok(backups)
}

pub(super) fn load_backup(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: &str,
) -> Result<Snapshot> {
    let root = paths::root(library.root())?;
    let relative = backup_path(slot, variant_id, Some(id))?;
    let manifest = format!("{relative}/backup.json");
    if paths::lookup(&root, &manifest, false)?.is_none() {
        return Err(invalid("版本备份不存在"));
    }
    let (info, content, files): (VersionBackup, VariantContent, Vec<SavedFile>) =
        serde_json::from_reader(io::BufReader::new(File::open(root.join(manifest))?))?;
    let mut seen = paths::PathSet::default();
    for file in &files {
        paths::patch_target(&file.path)?;
        seen.add(&file.path, false)?;
    }
    if info.id != id {
        return Err(invalid("版本备份标识与清单不一致"));
    }
    Ok(Snapshot {
        info,
        content,
        files,
        root: root.join(relative),
    })
}

pub(super) fn delete_backup(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: Option<&str>,
) -> Result<()> {
    let relative = backup_path(slot, variant_id, id)?;
    let root = paths::root(library.root())?;
    if paths::lookup(&root, &relative, true)?.is_some() {
        fs::remove_dir_all(root.join(relative))?;
    }
    Ok(())
}
