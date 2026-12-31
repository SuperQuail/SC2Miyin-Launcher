//! 本地历史目录。历史版本按**相对当前版本的差异**保存：只记录被改动或删除的旧文件
//! （内容按 SHA-256 去重存于 `blobs/`）以及当前版本中需要移除的路径，未变化的文件
//! 不保存也不复制。还原时由当前版本目录加差异清单重建。旧的全量目录（`files/`）与
//! 早期全量快照清单（`format = 1`）仍可读取。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use super::*;
use crate::library::PANEL_DATA_DIR;

mod clean;
mod delta;
use clean::collect_garbage_at;
pub(in crate::library::store) use clean::remove_all;
pub(super) use clean::{clean_record, collect_garbage, remove_one, validate_tree};
use delta::{blob_path, build_delta, compose, join_rel, link_or_copy, valid_hash};

/// 差异清单（当前格式）与早期全量快照清单各自的格式号。
const DELTA_FORMAT: u64 = 2;
const SNAPSHOT_FORMAT: u64 = 1;
const MANIFEST: &str = "files.json";
/// 共享内容目录（按内容哈希去重，与 `v-*` 条目同级，不参与历史列表）。
const BLOBS: &str = "blobs";

#[derive(Serialize, Deserialize)]
struct Delta {
    format: u64,
    /// 旧版本有、且与当前版本内容不同的文件：从 `blobs/` 取回内容。
    restore: Vec<DeltaFile>,
    /// 当前版本有、旧版本没有的文件：还原旧版本时移除。
    remove: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct DeltaFile {
    path: String,
    sha256: String,
    size: u64,
}

/// 早期全量快照清单（`format = 1`）：列出某版本的完整文件集合。
#[derive(Serialize, Deserialize)]
struct Snapshot {
    format: u64,
    dirs: Vec<String>,
    files: Vec<SnapshotFile>,
}

#[derive(Serialize, Deserialize)]
struct SnapshotFile {
    path: String,
    sha256: String,
    size: u64,
}

enum Manifest {
    Delta(Delta),
    Snapshot(Snapshot),
}

/// 历史条目的内容形态。
pub(super) enum Kind {
    Delta,
    Snapshot,
    Legacy,
}

/// 归档上下文：替换当前版本时随事务传入，提交成功后转为差异记录并重算其余条目。
pub(in crate::library::store) struct Archive {
    entry: Option<TempDir>,
    root: PathBuf,
    affected: Option<Vec<String>>,
}

impl Archive {
    /// 归档旧版本内容先落到的完整目录（提交前暂存，提交成功后压缩为差异）。
    pub(in crate::library::store) fn files_dir(&self, work: &Path) -> PathBuf {
        match &self.entry {
            Some(entry) => entry.path().join("files"),
            None => work.join("old"),
        }
    }

    pub(in crate::library::store) fn disable_cleanup(&mut self) {
        if let Some(entry) = &mut self.entry {
            entry.disable_cleanup(true);
        }
    }

    pub(in crate::library::store) fn restore_cleanup(&mut self) {
        if let Some(entry) = &mut self.entry {
            entry.disable_cleanup(false);
        }
    }
}

fn directory(library: &Library, slot: &str, id: &str, kind: &str) -> Result<PathBuf> {
    require_slot(slot)?;
    paths::component(id)?;
    let root = paths::root(library.root())?;
    let relative = format!("{kind}/{slot}/{id}");
    paths::lookup(&root, &relative, true)?;
    Ok(root.join(relative))
}

fn history_root(library: &Library, slot: &str, id: &str) -> Result<PathBuf> {
    let parent = directory(library, slot, id, "version-history")?;
    fs::create_dir_all(&parent)?;
    Ok(parent)
}

/// 登记一个待归档的历史版本（旧内容以完整目录形式暂存，提交成功后压缩）。
pub(in crate::library::store) fn archive(
    library: &Library,
    slot: &str,
    old: &Variant,
    affected: Option<Vec<String>>,
) -> Result<Archive> {
    patch::variant_root(library, slot, &old.id)?;
    let parent = history_root(library, slot, &old.id)?;
    let entry = tempfile::Builder::new().prefix("v-").tempdir_in(&parent)?;
    let mut file = fs::File::create_new(entry.path().join("variant.json"))?;
    serde_json::to_writer(&mut file, old)?;
    file.sync_all()?;
    Ok(Archive {
        entry: Some(entry),
        root: parent,
        affected,
    })
}

/// 归档上下文：旧版本不保留为历史（接替版本直接替换当前），只需重算其余历史条目的基准。
pub(in crate::library::store) fn discard(
    library: &Library,
    slot: &str,
    old: &Variant,
    affected: Option<Vec<String>>,
) -> Result<Archive> {
    patch::variant_root(library, slot, &old.id)?;
    let root = history_root(library, slot, &old.id)?;
    Ok(Archive {
        entry: None,
        root,
        affected,
    })
}

fn record(parent: &Path, id: &str) -> Result<PathBuf> {
    paths::component(id)?;
    if !id.starts_with("v-") || paths::lookup(parent, id, true)?.is_none() {
        return Err(invalid("历史版本不存在，请刷新后重试。"));
    }
    Ok(parent.join(id))
}

fn write_manifest(entry: &Path, manifest: &Delta) -> Result<()> {
    let tmp = entry.join("files.json.tmp");
    fs::write(&tmp, serde_json::to_vec(manifest)?)?;
    fs::rename(&tmp, entry.join(MANIFEST))?;
    Ok(())
}

/// 提交成功后把归档的完整旧目录压成差异记录，并把其余差异条目重算到新当前版本上。
pub(in crate::library::store) fn finish(
    archive: &Archive,
    old: &Path,
    current: &Path,
) -> Result<Vec<String>> {
    let others = other_delta_entries(&archive.root, archive.entry.as_ref().map(|e| e.path()))?;
    if archive.entry.is_none() && others.is_empty() {
        return Ok(Vec::new());
    }
    let shift = build_delta(&archive.root, old, current, archive.affected.as_deref())?;
    let mut warnings = Vec::new();
    if let Some(entry) = &archive.entry {
        match write_manifest(entry.path(), &shift).and_then(|()| {
            fs::remove_dir_all(old)?;
            Ok(())
        }) {
            Ok(()) => {}
            Err(error) => {
                // 完整旧目录仍在归档条目里，按旧格式继续可用
                return Ok(vec![format!(
                    "历史版本已保存为完整目录，差异存储失败：{error}"
                )]);
            }
        }
    }
    for entry in others {
        let path = entry.join(MANIFEST);
        let Some(existing) = read_delta(&entry)? else {
            continue;
        };
        let merged = compose(&existing, &shift);
        if let Err(error) = {
            let tmp = entry.join("files.json.tmp");
            fs::write(&tmp, serde_json::to_vec(&merged)?).and_then(|()| fs::rename(&tmp, path))
        } {
            warnings.push(format!(
                "部分历史版本的差异基准更新失败：{}（{error}）",
                entry.display()
            ));
        }
    }
    let _ = collect_garbage_at(&archive.root);
    Ok(warnings)
}

fn other_delta_entries(root: &Path, skip: Option<&Path>) -> Result<Vec<PathBuf>> {
    let mut entries = Vec::new();
    if !root.try_exists()? {
        return Ok(entries);
    }
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.starts_with("v-") || !item.file_type()?.is_dir() {
            continue;
        }
        let path = item.path();
        if skip.is_some_and(|skip| skip == path) {
            continue;
        }
        if read_delta(&path)?.is_some() {
            entries.push(path);
        }
    }
    Ok(entries)
}

fn read_delta(entry: &Path) -> Result<Option<Delta>> {
    match read_manifest(entry)? {
        Some(Manifest::Delta(delta)) => Ok(Some(delta)),
        _ => Ok(None),
    }
}

fn read_manifest(entry: &Path) -> Result<Option<Manifest>> {
    let path = entry.join(MANIFEST);
    if paths::metadata(&path)?.is_none() {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)
        .map_err(|_| invalid("历史版本内容不完整，请检查战役库目录。"))?;
    let format = value
        .get("format")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid("历史版本内容不完整，请检查战役库目录。"))?;
    match format {
        DELTA_FORMAT => {
            let delta: Delta = serde_json::from_value(value)
                .map_err(|_| invalid("历史版本内容不完整，请检查战役库目录。"))?;
            validate_delta(&delta)?;
            Ok(Some(Manifest::Delta(delta)))
        }
        SNAPSHOT_FORMAT => {
            let snapshot: Snapshot = serde_json::from_value(value)
                .map_err(|_| invalid("历史版本内容不完整，请检查战役库目录。"))?;
            validate_snapshot(&snapshot)?;
            Ok(Some(Manifest::Snapshot(snapshot)))
        }
        _ => Err(invalid("历史版本格式不受支持，请检查战役库目录。")),
    }
}

fn validate_delta(delta: &Delta) -> Result<()> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for file in &delta.restore {
        paths::patch_target(&file.path)?;
        if !valid_hash(&file.sha256) || !seen.insert(file.path.to_uppercase()) {
            return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
        }
    }
    for path in &delta.remove {
        paths::patch_target(path)?;
        if !seen.insert(path.to_uppercase()) {
            return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
        }
    }
    Ok(())
}

fn validate_snapshot(saved: &Snapshot) -> Result<()> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for dir in &saved.dirs {
        paths::patch_target(dir)?;
        if !seen.insert(dir.to_uppercase()) {
            return Err(invalid("历史版本路径冲突，请检查战役库目录。"));
        }
    }
    for file in &saved.files {
        paths::patch_target(&file.path)?;
        if !valid_hash(&file.sha256) || !seen.insert(file.path.to_uppercase()) {
            return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
        }
    }
    Ok(())
}

pub(super) fn kind(entry: &Path) -> Result<Kind> {
    if let Some(manifest) = read_manifest(entry)? {
        return Ok(match manifest {
            Manifest::Delta(_) => Kind::Delta,
            Manifest::Snapshot(_) => Kind::Snapshot,
        });
    }
    if paths::lookup(entry, "files", true)?.is_some() {
        return Ok(Kind::Legacy);
    }
    Err(invalid("历史版本内容不完整，请检查战役库目录。"))
}

pub(super) fn load(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: &str,
) -> Result<(Variant, PathBuf)> {
    let parent = directory(library, slot, variant_id, "version-history")?;
    let entry = record(&parent, id)?;
    if paths::lookup(&entry, "variant.json", false)?.is_none() {
        return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
    }
    kind(&entry)?;
    let saved: Variant = serde_json::from_slice(&fs::read(entry.join("variant.json"))?)?;
    if saved.id != variant_id {
        return Err(invalid("历史版本与所选 Mod 不符，请检查战役库目录。"));
    }
    for path in saved
        .payloads
        .iter()
        .map(|p| p.source.as_str())
        .chain(saved.doc.as_deref())
        .chain(saved.cover.as_deref())
        .chain(saved.main_map.as_deref())
    {
        paths::patch_target(&path.replace('\\', "/"))?;
    }
    Ok((saved, entry))
}

/// 从当前版本目录加差异清单还原历史版本到独立目录；返回受影响的路径，供归档时精确比较。
pub(super) fn materialize_delta(
    current: &Path,
    entry: &Path,
    dest: &Path,
) -> Result<Option<Vec<String>>> {
    let root = entry
        .parent()
        .ok_or_else(|| invalid("历史版本目录无效，请检查战役库目录。"))?;
    let Some(delta) = read_delta(entry)? else {
        return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
    };
    fs::create_dir(dest)?;
    for item in walkdir::WalkDir::new(current)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_entry(|item| {
            item.depth() != 1 || !item.file_name().eq_ignore_ascii_case(PANEL_DATA_DIR)
        })
    {
        let item = item.map_err(|error| invalid(format!("读取版本目录失败：{error}")))?;
        let meta = paths::metadata(item.path())?
            .ok_or_else(|| invalid("版本文件已变化，请刷新后重试。"))?;
        let relative = item
            .path()
            .strip_prefix(current)
            .map_err(|_| invalid("版本文件路径无效，请检查战役库目录。"))?;
        let target = dest.join(relative);
        if meta.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(dir) = target.parent() {
                fs::create_dir_all(dir)?;
            }
            link_or_copy(item.path(), &target)?;
        }
    }
    for path in &delta.remove {
        let target = join_rel(dest, path);
        match fs::remove_file(&target) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    for file in &delta.restore {
        let source = blob_path(root, &file.sha256);
        if paths::metadata(&source)?
            .filter(|meta| meta.is_file() && meta.len() == file.size)
            .is_none()
        {
            return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
        }
        let target = join_rel(dest, &file.path);
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        match fs::remove_file(&target) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::copy(source, &target)?;
    }
    let mut keys: Vec<String> = delta.restore.iter().map(|f| f.path.clone()).collect();
    keys.extend(delta.remove.iter().cloned());
    Ok(Some(keys))
}

/// 早期全量快照清单还原：按清单从 `blobs/` 复制出完整目录。
pub(super) fn materialize_snapshot(entry: &Path, dest: &Path) -> Result<()> {
    let root = entry
        .parent()
        .ok_or_else(|| invalid("历史版本目录无效，请检查战役库目录。"))?;
    let Some(Manifest::Snapshot(saved)) = read_manifest(entry)? else {
        return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
    };
    fs::create_dir(dest)?;
    for dir in &saved.dirs {
        fs::create_dir_all(join_rel(dest, dir))?;
    }
    for file in &saved.files {
        let source = blob_path(root, &file.sha256);
        if paths::metadata(&source)?
            .filter(|meta| meta.is_file() && meta.len() == file.size)
            .is_none()
        {
            return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
        }
        let target = join_rel(dest, &file.path);
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::copy(source, &target)?;
    }
    Ok(())
}

pub(super) fn history(library: &Library, slot: &str, id: &str) -> Result<Vec<VersionRow>> {
    let parent = directory(library, slot, id, "version-history")?;
    let mut rows = Vec::new();
    if parent.try_exists()? {
        for item in fs::read_dir(&parent)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with("v-") {
                let entry = record(&parent, &name)?;
                if kind(&entry).is_err() {
                    continue;
                }
                let (variant, _) = load(library, slot, id, &name)?;
                rows.push(row(&variant, name));
            }
        }
    }
    rows.sort_by(|a, b| (b.imported_at, &b.id).cmp(&(a.imported_at, &a.id)));
    Ok(rows)
}
