use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

use super::{
    IGNORE_FILE, PatchIndex, TrackedPath, WorkspaceIgnore, WorkspaceSpec, invalid, parent,
};
use crate::error::Result;

pub(super) fn validate_relative(path: &str, allow_empty: bool) -> Result<()> {
    if path.is_empty() && allow_empty {
        return Ok(());
    }
    for part in path.split('/') {
        let stem = part.split('.').next().unwrap_or("").trim_end_matches(' ');
        let stem = stem.to_ascii_uppercase();
        let device = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || "\\:<>\"|?*".contains(c))
            || device
        {
            return Err(invalid(format!("补丁相对路径无效：{path}")));
        }
    }
    Ok(())
}

pub(super) fn validate_rules(spec: &WorkspaceSpec) -> Result<()> {
    for selection in &spec.selections {
        validate_relative(&selection.path, selection.is_dir)?;
    }
    let mut prefixes = BTreeSet::new();
    for rule in &spec.remaps {
        validate_relative(&rule.from, true)?;
        validate_relative(&rule.to, true)?;
        if !prefixes.insert(fold_path(&rule.from)) {
            return Err(invalid(format!("重复的补丁重映射前缀：{}", rule.from)));
        }
    }
    Ok(())
}

fn suffix<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        Some(path)
    } else if path == prefix {
        Some("")
    } else {
        path.strip_prefix(prefix)?.strip_prefix('/')
    }
}

pub(super) fn is_tracked(spec: &WorkspaceSpec, path: &str) -> bool {
    spec.selections.iter().any(|selection| {
        selection.path == path || (selection.is_dir && suffix(path, &selection.path).is_some())
    })
}

pub(super) fn remap(spec: &WorkspaceSpec, path: &str) -> String {
    let Some((rule, rest)) = spec
        .remaps
        .iter()
        .filter_map(|rule| Some((rule, suffix(path, &rule.from)?)))
        .max_by_key(|(rule, _)| rule.from.len())
    else {
        return path.to_owned();
    };
    match (rule.to.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_owned(),
        (_, true) => rule.to.clone(),
        _ => format!("{}/{rest}", rule.to),
    }
}

pub(super) fn destination(index: &PatchIndex, source: &str) -> String {
    index
        .path_overrides
        .get(source)
        .cloned()
        .unwrap_or_else(|| remap(&index.workspace, source))
}

pub(super) fn fold_path(path: &str) -> String {
    path.to_uppercase()
}

/// Reject duplicates, file/directory conflicts and inconsistent casing of any component.
pub(super) fn validate_file_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut entries = BTreeMap::new();
    for path in paths {
        validate_relative(path, false)?;
        for (component, is_file) in std::iter::once((path, true))
            .chain(path.match_indices('/').map(|(i, _)| (&path[..i], false)))
        {
            let existing = entries.insert(fold_path(component), (component, is_file));
            if let Some((previous, previous_is_file)) = existing
                && (previous != component || is_file || previous_is_file)
            {
                return Err(invalid(format!("补丁路径冲突：{component} / {previous}")));
            }
        }
    }
    Ok(())
}

pub(super) fn canonical_root(root: &Path) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err(invalid(format!("工作区源目录无效：{}", root.display())));
    }
    crate::safety::resolve(root)
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

/// Check every component, including directory selections whose path has a linked ancestor.
pub(super) fn check_source_path(root: &Path, relative: &str) -> Result<Option<Metadata>> {
    let mut path = root.to_owned();
    let mut metadata = fs::symlink_metadata(root)?;
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(invalid(format!(
                "工作区路径包含链接或非目录：{}",
                path.display()
            )));
        }
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(found) => metadata = found,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    }
    if is_link(&metadata) || (!metadata.is_file() && !metadata.is_dir()) {
        return Err(invalid(format!(
            "工作区不跟踪链接或特殊文件：{}",
            path.display()
        )));
    }
    Ok(Some(metadata))
}

/// List the selectable files and directories immediately below a source-relative directory.
pub fn list_source_children(root: &Path, relative: &str) -> Result<Vec<TrackedPath>> {
    validate_relative(relative, true)?;
    let root = canonical_root(root)?;
    let _guard = super::workspace_ignore::scan_guard();
    let ignored = WorkspaceIgnore::load(&root)?;
    if ignored.is_ignored(Path::new(relative), true) {
        return Ok(Vec::new());
    }
    let directory = root.join(relative);
    if !check_source_path(&root, relative)?.is_some_and(|metadata| metadata.is_dir())
        || crate::safety::resolve(&directory)? != directory
    {
        return Err(invalid(format!(
            "找不到工作区目录：{}",
            directory.display()
        )));
    }

    let mut children = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if validate_relative(&name, false).is_err() {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        if is_link(&metadata) || (!metadata.is_file() && !metadata.is_dir()) {
            continue;
        }
        let path = if relative.is_empty() {
            name
        } else {
            format!("{relative}/{name}")
        };
        if !ignored.ignores_entry(Path::new(&path), metadata.is_dir()) {
            children.push(TrackedPath {
                path,
                is_dir: metadata.is_dir(),
            });
        }
    }
    children.sort_unstable_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.path.cmp(&right.path))
    });
    Ok(children)
}

pub(super) fn collect_sources(
    index: &PatchIndex,
    allow_missing: bool,
    ignored: &WorkspaceIgnore,
) -> Result<BTreeMap<String, String>> {
    let spec = &index.workspace;
    let mut sources = BTreeSet::new();
    for selection in &spec.selections {
        if ignored.is_ignored(Path::new(&selection.path), selection.is_dir) {
            continue;
        }
        let Some(metadata) = check_source_path(&spec.source_root, &selection.path)? else {
            if allow_missing {
                continue;
            }
            return Err(invalid(format!("找不到跟踪路径：{}", selection.path)));
        };
        let selected = spec.source_root.join(&selection.path);
        if metadata.is_dir() != selection.is_dir || crate::safety::resolve(&selected)? != selected {
            return Err(invalid(format!(
                "跟踪路径类型或名称不匹配：{}",
                selection.path
            )));
        }
        if selection.is_dir {
            collect_directory(&spec.source_root, &selection.path, ignored, &mut sources)?;
        } else {
            sources.insert(selection.path.clone());
        }
    }
    let mut mapped = BTreeMap::new();
    for source in sources {
        let path = destination(index, &source);
        if let Some(previous) = mapped.insert(path.clone(), source.clone()) {
            return Err(invalid(format!(
                "{previous} 和 {source} 重映射到了同一路径：{path}"
            )));
        }
    }
    Ok(mapped)
}

fn collect_directory(
    root: &Path,
    selected: &str,
    ignored: &WorkspaceIgnore,
    sources: &mut BTreeSet<String>,
) -> Result<()> {
    let mut directories = vec![selected.to_owned()];
    while let Some(relative) = directories.pop() {
        for entry in fs::read_dir(root.join(&relative))? {
            let entry = entry?;
            let entry_path = entry.path();
            let name = entry.file_name();
            let metadata = fs::symlink_metadata(&entry_path)?;
            if ignored.ignores_entry(&Path::new(&relative).join(&name), metadata.is_dir()) {
                continue;
            }
            let name = name.to_str().ok_or_else(|| {
                invalid(format!("工作区路径不是 UTF-8：{}", entry_path.display()))
            })?;
            validate_relative(name, false)?;
            let path = if relative.is_empty() {
                name.to_owned()
            } else {
                format!("{relative}/{name}")
            };
            if is_link(&metadata) || (!metadata.is_file() && !metadata.is_dir()) {
                return Err(invalid(format!("工作区不跟踪链接或特殊文件：{path}")));
            }
            if metadata.is_dir() {
                directories.push(path);
            } else {
                sources.insert(path);
            }
        }
    }
    Ok(())
}

pub(super) fn output_path(path: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("补丁输出文件名无效"))?;
    validate_relative(name, false)?;
    let dir = crate::safety::resolve(parent(path))?;
    let target = dir.join(name);
    match fs::symlink_metadata(&target) {
        Ok(meta) if is_link(&meta) || !meta.is_file() => {
            return Err(invalid(format!(
                "补丁输出必须是普通文件：{}",
                target.display()
            )));
        }
        Ok(_) => return crate::safety::resolve(&target),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(target)
}

pub(super) fn same_location(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    return fold_path(&left.to_string_lossy()) == fold_path(&right.to_string_lossy());
    #[cfg(not(windows))]
    return left == right;
}

pub(super) fn check_untracked(spec: &WorkspaceSpec, path: &Path) -> Result<()> {
    // resolve strips Windows' verbatim disk prefix from both paths.
    let root = crate::safety::resolve(&spec.source_root)?;
    let root_depth = root.components().count();
    let inside = path
        .ancestors()
        .find(|ancestor| same_location(ancestor, &root));
    if inside.is_some() {
        if same_location(path, &root.join(IGNORE_FILE)) {
            return Err(invalid(format!("补丁输出不能覆盖 {IGNORE_FILE}")));
        }
        let relative = path
            .components()
            .skip(root_depth)
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        for selection in &spec.selections {
            let selected = root.join(&selection.path);
            let output_is_ancestor = selected
                .ancestors()
                .any(|ancestor| same_location(path, ancestor));
            let tracked = if cfg!(windows) {
                let selection_path = fold_path(&selection.path);
                let relative = fold_path(&relative);
                selection_path == relative
                    || (selection.is_dir && suffix(&relative, &selection_path).is_some())
            } else {
                selection.path == relative
                    || (selection.is_dir && suffix(&relative, &selection.path).is_some())
            };
            if tracked || output_is_ancestor {
                return Err(invalid(format!(
                    "补丁输出不能与跟踪路径重叠：{}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}
