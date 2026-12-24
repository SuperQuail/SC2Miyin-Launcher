//! Incremental patch authoring. Paths in the index and manifests use portable `/` separators.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::archive::Staging;
use crate::error::{Error, Result};

mod aggregate;
mod changes;
mod paths;
#[cfg(test)]
mod tests;
mod workspace_ignore;

pub use aggregate::{
    AGGREGATE_MANIFEST, AggregateManifest, AggregatePatch, AggregatePlan, PatchAsset,
    export_aggregate, plan_aggregate, scan_output_directory,
};
pub use paths::list_source_children;
pub use workspace_ignore::{IGNORE_FILE, WorkspaceIgnore, read_ignore, write_ignore};

pub const PATCH_MANIFEST: &str = "miyin-patch.json";
const FORMAT: u32 = 1;

// Serialize publication within the launcher and check that the baseline still matches the preview.
static PUBLISH: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSpec {
    pub mod_name: String,
    pub source_root: PathBuf,
    pub selections: Vec<TrackedPath>,
    #[serde(default)]
    pub remaps: Vec<PrefixRemap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedPath {
    /// Relative to `source_root`. An empty path selects the whole root as a directory.
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefixRemap {
    /// Source-relative prefix. An empty prefix matches every selected file.
    pub from: String,
    /// Packaged prefix. An empty value strips the source prefix.
    pub to: String,
}

/// An exact write destination edit for the current patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathEdit {
    /// The path in the unedited patch preview.
    pub from: String,
    /// The desired package-relative file path.
    pub to: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HashMode {
    #[default]
    Strict,
    /// Trust matching size and modification time for a previously indexed source file.
    Fast,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchIndex {
    pub format: u32,
    pub workspace: WorkspaceSpec,
    pub version: String,
    /// Keyed by the last published package path.
    pub files: BTreeMap<String, IndexedFile>,
    /// Exact source-relative paths with custom package destinations.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub path_overrides: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedFile {
    pub source_path: String,
    pub sha256: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchManifest {
    pub format: u32,
    pub mod_name: String,
    pub from_version: String,
    pub to_version: String,
    pub writes: Vec<PatchWrite>,
    pub deletes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchWrite {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// Capture a baseline. Every non-ignored selection must exist at initialization.
pub fn initialize(index_path: &Path, spec: &WorkspaceSpec, version: &str) -> Result<PatchIndex> {
    parse_version(version)?;
    validate_spec(spec)?;
    let mut workspace = spec.clone();
    workspace.source_root = paths::canonical_root(&workspace.source_root)?;
    let index_path = paths::output_path(index_path)?;
    paths::check_untracked(&workspace, &index_path)?;
    let mut index = PatchIndex {
        format: FORMAT,
        workspace,
        version: version.to_owned(),
        files: BTreeMap::new(),
        path_overrides: BTreeMap::new(),
    };
    index.files = scan(&index, false, HashMode::Strict)?;
    let _guard = PUBLISH.lock().unwrap_or_else(|e| e.into_inner());
    if fs::symlink_metadata(&index_path).is_ok() {
        return Err(Error::AlreadyExists(index_path));
    }
    PendingFile::json(&index_path, &index)?.publish(&index_path)?;
    Ok(index)
}

pub fn load_index(index_path: &Path) -> Result<PatchIndex> {
    let index_path = paths::output_path(index_path)?;
    let index: PatchIndex = serde_json::from_reader(io::BufReader::new(File::open(index_path)?))?;
    validate_index(&index)?;
    Ok(index)
}

/// Compute writes and deletes without modifying the index or producing an archive.
pub fn preview(index_path: &Path, to_version: &str, mode: HashMode) -> Result<PatchManifest> {
    preview_selected(index_path, to_version, mode, None)
}

/// Preview the changes matching the given remapped paths, or all changes if omitted.
pub fn preview_selected(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    selected_paths: Option<&[String]>,
) -> Result<PatchManifest> {
    preview_with_path_edits(index_path, to_version, mode, selected_paths, &[])
}

/// Preview selected changes with optional destination edits, without advancing the index.
pub fn preview_with_path_edits(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    selected_paths: Option<&[String]>,
    path_edits: &[PathEdit],
) -> Result<PatchManifest> {
    let baseline = load_index(index_path)?;
    changes::plan(
        &baseline,
        to_version,
        mode,
        selected_paths,
        path_edits,
        false,
    )
    .map(|(manifest, _)| manifest)
}

/// Export all pending writes and deletes, then advance the index.
pub fn export_patch(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    dest: &Path,
) -> Result<PatchManifest> {
    export_selected_patch(index_path, to_version, mode, dest, None)
}

/// Publish the selected remapped paths (or all changes if omitted), then atomically advance
/// the index. If publishing the index fails, the completed ZIP remains available.
pub fn export_selected_patch(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    dest: &Path,
    selected_paths: Option<&[String]>,
) -> Result<PatchManifest> {
    export_patch_with_path_edits(index_path, to_version, mode, dest, selected_paths, &[])
}

/// Publish selected changes with destination edits to the specified ZIP path.
pub fn export_patch_with_path_edits(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    dest: &Path,
    selected_paths: Option<&[String]>,
    path_edits: &[PathEdit],
) -> Result<PatchManifest> {
    export_patch_impl(
        index_path,
        to_version,
        mode,
        dest,
        selected_paths,
        path_edits,
        false,
    )
    .map(|(manifest, _)| manifest)
}

/// Export selected changes into an existing directory under a version-based name.
/// Occupied names are skipped without replacing any existing files.
pub fn export_patch_to_directory(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    directory: &Path,
    selected_paths: Option<&[String]>,
) -> Result<(PatchManifest, PathBuf)> {
    export_patch_to_directory_with_path_edits(
        index_path,
        to_version,
        mode,
        directory,
        selected_paths,
        &[],
    )
}

/// Publish selected changes with destination edits to a unique ZIP in the given directory.
pub fn export_patch_to_directory_with_path_edits(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    directory: &Path,
    selected_paths: Option<&[String]>,
    path_edits: &[PathEdit],
) -> Result<(PatchManifest, PathBuf)> {
    export_patch_impl(
        index_path,
        to_version,
        mode,
        directory,
        selected_paths,
        path_edits,
        true,
    )
}

fn export_patch_impl(
    index_path: &Path,
    to_version: &str,
    mode: HashMode,
    output: &Path,
    selected_paths: Option<&[String]>,
    path_edits: &[PathEdit],
    use_directory: bool,
) -> Result<(PatchManifest, PathBuf)> {
    let index_path = paths::output_path(index_path)?;
    let baseline = load_index(&index_path)?;
    let dest = if use_directory {
        validate_versions(&baseline.version, to_version)?;
        let name = format!("patch-{}-{to_version}.zip", baseline.version);
        paths::validate_relative(&name, false)?;
        resolve_output_directory(output)?.join(name)
    } else {
        paths::output_path(output)?
    };
    paths::check_untracked(&baseline.workspace, &index_path)?;
    paths::check_untracked(&baseline.workspace, &dest)?;
    if !use_directory && paths::same_location(&dest, &index_path) {
        return Err(invalid("补丁包不能覆盖工作区索引"));
    }

    let (manifest, next) = changes::plan(
        &baseline,
        to_version,
        mode,
        selected_paths,
        path_edits,
        true,
    )?;
    if manifest.writes.is_empty() && manifest.deletes.is_empty() {
        return Err(invalid("补丁没有可导出的变更，请至少选择一项变更"));
    }

    let staging = Staging::new()?;
    staging.write_text(PATCH_MANIFEST, &serde_json::to_string_pretty(&manifest)?)?;
    for write in &manifest.writes {
        let indexed = &next.files[&write.path];
        let source = baseline.workspace.source_root.join(&indexed.source_path);
        paths::check_source_path(&baseline.workspace.source_root, &indexed.source_path)?
            .ok_or_else(|| changed(&source))?;
        let target = staging.path().join("payload").join(&write.path);
        let (size, sha256, _) = fingerprint(&source, Some(&target))?;
        if size != write.size || sha256 != write.sha256 {
            return Err(changed(&source));
        }
    }
    let zip = PendingFile::pack(staging, &dest)?;

    let _guard = PUBLISH.lock().unwrap_or_else(|e| e.into_inner());
    if load_index(&index_path)? != baseline {
        return Err(invalid("工作区索引已更新，请重新预览补丁"));
    }
    let index = PendingFile::json(&index_path, &next)?;
    let dest = if use_directory {
        zip.publish_unique(&dest, &baseline.workspace, &index_path)?
    } else {
        zip.publish(&dest)?;
        dest
    };
    index.publish(&index_path)?;
    Ok((manifest, dest))
}

fn resolve_output_directory(directory: &Path) -> Result<PathBuf> {
    if !directory.is_absolute() || !fs::metadata(directory)?.is_dir() {
        return Err(invalid("补丁输出目录必须是已存在的绝对路径"));
    }
    crate::safety::resolve(directory)
}

fn scan(
    index: &PatchIndex,
    allow_missing: bool,
    mode: HashMode,
) -> Result<BTreeMap<String, IndexedFile>> {
    let spec = &index.workspace;
    if paths::canonical_root(&spec.source_root)? != spec.source_root {
        return Err(invalid("工作区源目录已重定向"));
    }
    let (ignored, sources) = {
        let _guard = workspace_ignore::scan_guard();
        let ignored = WorkspaceIgnore::load(&spec.source_root)?;
        let sources = paths::collect_sources(index, allow_missing, &ignored)?;
        (ignored, sources)
    };
    // An ignore rule opts a file out of this scan. Preserve its last published fingerprint
    // so excluding it cannot create a deletion, and re-including it can detect changes.
    let mut files: BTreeMap<_, _> = index
        .files
        .iter()
        .filter(|(_, old)| ignored.is_ignored(Path::new(&old.source_path), false))
        .map(|(path, old)| (path.clone(), old.clone()))
        .collect();
    paths::validate_file_paths(files.keys().chain(sources.keys()).map(String::as_str))?;
    for (path, source_path) in sources {
        let source = spec.source_root.join(&source_path);
        let metadata = paths::check_source_path(&spec.source_root, &source_path)?
            .ok_or_else(|| changed(&source))?;
        let file = if mode == HashMode::Fast
            && let Some(old) = index.files.get(&path)
            && old.matches(&source_path, &metadata)
        {
            old.clone()
        } else {
            IndexedFile::read(&source, source_path)?
        };
        files.insert(path, file);
    }
    Ok(files)
}

impl IndexedFile {
    /// 快速模式只复用同一个来源且大小、修改时间都未变的记录。游戏目录不使用此捷径。
    pub(crate) fn matches(&self, source: &str, metadata: &fs::Metadata) -> bool {
        self.source_path == source
            && metadata.is_file()
            && self.size == metadata.len()
            && self.modified.is_some_and(|time| {
                time >= SystemTime::UNIX_EPOCH && Some(time) == metadata.modified().ok()
            })
    }

    /// 从实物生成与开发者工作区相同的指纹，读取期间发生变化时中止。
    pub(crate) fn read(source: &Path, source_path: String) -> Result<Self> {
        let (size, sha256, modified) = fingerprint(source, None)?;
        Ok(Self {
            source_path,
            sha256,
            size,
            modified,
        })
    }
}

/// 校验已部署的文件时总是重新读取内容，不从库索引推断游戏内的状态。
pub(crate) fn file_sha256(source: &Path) -> Result<String> {
    Ok(fingerprint(source, None)?.1)
}

/// Optionally copy the exact bytes being hashed into staging, using bounded memory.
fn fingerprint(source: &Path, copy_to: Option<&Path>) -> Result<(u64, String, Option<SystemTime>)> {
    let mut input = File::open(source)?;
    let before = input.metadata()?;
    if !before.is_file() {
        return Err(invalid(format!("不是普通文件：{}", source.display())));
    }
    let mut output = if let Some(target) = copy_to {
        fs::create_dir_all(parent(target))?;
        Some(File::create_new(target)?)
    } else {
        None
    };
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = match input.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        size += read as u64;
        digest.update(&buffer[..read]);
        if let Some(file) = &mut output {
            file.write_all(&buffer[..read])?;
        }
    }
    let after = input.metadata()?;
    if size != before.len()
        || size != after.len()
        || before.modified().ok() != after.modified().ok()
    {
        return Err(changed(source));
    }
    let modified = after
        .modified()
        .ok()
        .filter(|time| *time >= SystemTime::UNIX_EPOCH);
    Ok((size, format!("{:x}", digest.finalize()), modified))
}

fn validate_spec(spec: &WorkspaceSpec) -> Result<()> {
    validate_mod_name(&spec.mod_name)?;
    if spec.selections.is_empty() {
        return Err(invalid("工作区至少需要跟踪一个文件或目录"));
    }
    paths::validate_rules(spec)
}

fn validate_index(index: &PatchIndex) -> Result<()> {
    if index.format != FORMAT || !index.workspace.source_root.is_absolute() {
        return Err(invalid("工作区索引格式或源目录无效"));
    }
    parse_version(&index.version)?;
    validate_spec(&index.workspace)?;
    paths::validate_file_paths(index.files.keys().map(String::as_str))?;
    for (source, target) in &index.path_overrides {
        paths::validate_relative(source, false)?;
        crate::library::incremental_patch::validate_patch_target(target)?;
        if !paths::is_tracked(&index.workspace, source) {
            return Err(invalid(format!("工作区路径覆盖未跟踪此文件：{source}")));
        }
    }
    for (path, file) in &index.files {
        paths::validate_relative(&file.source_path, false)?;
        if !paths::is_tracked(&index.workspace, &file.source_path)
            || paths::destination(index, &file.source_path) != *path
            || !valid_sha256(&file.sha256)
        {
            return Err(invalid(format!("工作区索引条目无效：{path}")));
        }
    }
    Ok(())
}

fn validate_manifest(manifest: &PatchManifest) -> Result<()> {
    if manifest.format != FORMAT {
        return Err(invalid("不支持的补丁格式"));
    }
    validate_mod_name(&manifest.mod_name)?;
    validate_versions(&manifest.from_version, &manifest.to_version)?;
    paths::validate_file_paths(
        manifest
            .writes
            .iter()
            .map(|write| write.path.as_str())
            .chain(manifest.deletes.iter().map(String::as_str)),
    )?;
    if manifest
        .writes
        .iter()
        .any(|write| !valid_sha256(&write.sha256))
    {
        return Err(invalid("补丁中的 SHA-256 无效"));
    }
    Ok(())
}

fn valid_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn validate_mod_name(name: &str) -> Result<()> {
    if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        return Err(invalid("补丁模组名称无效"));
    }
    Ok(())
}

fn validate_versions(from: &str, to: &str) -> Result<()> {
    if parse_version(from)? >= parse_version(to)? {
        return Err(invalid(format!(
            "补丁目标版本必须高于起始版本：{from} → {to}"
        )));
    }
    Ok(())
}

fn parse_version(raw: &str) -> Result<crate::update::version::Version> {
    let error = || invalid(format!("补丁版本号无效：{raw}"));
    let version = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let (version, build) = version.split_once('+').unwrap_or((version, ""));
    let (core, pre) = version.split_once('-').unwrap_or((version, ""));
    let identifiers_valid = |text: &str| {
        text.split('.')
            .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    };
    if (raw.contains('+') && !identifiers_valid(build))
        || (version.contains('-') && !identifiers_valid(pre))
    {
        return Err(error());
    }
    let parts: Vec<_> = core.split('.').collect();
    if parts.len() > 3 {
        return Err(error());
    }
    for (i, part) in parts.iter().enumerate() {
        let end = part.bytes().take_while(u8::is_ascii_digit).count();
        let (number, suffix) = part.split_at(end);
        if number.parse::<u64>().is_err() || (number.len() > 1 && number.starts_with('0')) {
            return Err(error());
        }
        if !suffix.is_empty() {
            let compact = ["rc", "a", "b"].iter().any(|prefix| {
                suffix.strip_prefix(prefix).is_some_and(|n| {
                    !n.is_empty()
                        && n.bytes().all(|b| b.is_ascii_digit())
                        && n.parse::<u64>().is_ok()
                })
            });
            if i != 2 || !pre.is_empty() || !compact {
                return Err(error());
            }
        }
    }
    // The shared comparator treats an overflowing numeric prerelease identifier as text.
    if pre.split('.').any(|id| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && (id.parse::<u64>().is_err() || (id.len() > 1 && id.starts_with('0')))
    }) {
        return Err(error());
    }
    crate::update::version::parse(raw).ok_or_else(error)
}

fn changed(path: &Path) -> Error {
    invalid(format!("扫描期间源文件已更改，请重试：{}", path.display()))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::PackageRejected(message.into())
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// A unique sibling directory lets publication use a same-volume rename even when staging is on
/// another drive. Drop removes abandoned writes without touching anything at the destination.
struct PendingFile {
    directory: PathBuf,
    file: PathBuf,
}

impl PendingFile {
    fn new(target: &Path) -> Result<Self> {
        let directory = parent(target).join(format!(
            ".miyin-patch-{}-{}",
            std::process::id(),
            crate::library::unique_suffix(),
        ));
        fs::create_dir_all(parent(target))?;
        fs::create_dir(&directory)?;
        let file = directory.join("pending.zip");
        Ok(Self { directory, file })
    }

    fn pack(staging: Staging, target: &Path) -> Result<Self> {
        let pending = Self::new(target)?;
        staging.pack(&pending.file)?;
        File::options()
            .write(true)
            .open(&pending.file)?
            .sync_all()?;
        Ok(pending)
    }

    fn json(target: &Path, value: &impl Serialize) -> Result<Self> {
        let pending = Self::new(target)?;
        let mut file = File::create_new(&pending.file)?;
        serde_json::to_writer_pretty(&mut file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(pending)
    }

    fn publish(self, target: &Path) -> Result<()> {
        fs::rename(&self.file, target)?;
        Ok(())
    }

    fn publish_unique(
        self,
        target: &Path,
        workspace: &WorkspaceSpec,
        index: &Path,
    ) -> Result<PathBuf> {
        let stem = target
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| invalid("补丁输出文件名无效"))?;
        let mut pending = tempfile::TempPath::try_from_path(&self.file)?;
        for number in 1..=1000 {
            let candidate = if number == 1 {
                target.to_owned()
            } else {
                target.with_file_name(format!("{stem}-{number}.zip"))
            };
            match fs::symlink_metadata(&candidate) {
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            paths::check_untracked(workspace, &candidate)?;
            if paths::same_location(&candidate, index) {
                continue;
            }
            match pending.persist_noclobber(&candidate) {
                Ok(()) => return Ok(candidate),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                    pending = error.path;
                }
                Err(error) => return Err(error.error.into()),
            }
        }
        Err(invalid("没有可用的补丁输出文件名，请更改输出目录"))
    }
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}
