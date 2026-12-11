//! Portable patch paths and link-free access to managed directories.

use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::invalid;
use crate::error::Result;

pub(super) fn relative(path: &str) -> Result<()> {
    for part in path.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(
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
        if reserved
            || part.is_empty()
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || "\\:<>\"|?*".contains(c))
        {
            return Err(invalid(format!("补丁相对路径无效：{path}")));
        }
    }
    Ok(())
}

/// Validate a portable patch destination, including protected directories.
pub(crate) fn patch_target(path: &str) -> Result<()> {
    relative(path)?;
    if path
        .split('/')
        .next()
        .is_some_and(|part| part.eq_ignore_ascii_case(crate::library::PANEL_DATA_DIR))
    {
        return Err(invalid(format!("补丁不能修改控制面板的用户数据：{path}")));
    }
    Ok(())
}

pub(super) fn component(name: &str) -> Result<()> {
    relative(name)?;
    if name.contains('/') {
        return Err(invalid(format!("库标识无效：{name}")));
    }
    Ok(())
}

/// Register paths with their implicit directories to reject aliases and file/dir conflicts.
#[derive(Default)]
pub(super) struct PathSet<'a>(BTreeMap<String, (&'a str, bool, bool)>);

impl<'a> PathSet<'a> {
    pub(super) fn add(&mut self, path: &'a str, is_dir: bool) -> Result<()> {
        relative(path)?;
        for (part, directory, explicit) in std::iter::once((path, is_dir, true)).chain(
            path.match_indices('/')
                .map(|(i, _)| (&path[..i], true, false)),
        ) {
            let key = part.to_uppercase();
            if let Some((old, old_dir, old_explicit)) = self.0.get_mut(&key) {
                if *old != part || !*old_dir || !directory || (*old_explicit && explicit) {
                    return Err(invalid(format!("补丁路径冲突：{old} / {part}")));
                }
                *old_explicit |= explicit;
            } else {
                self.0.insert(key, (part, directory, explicit));
            }
        }
        Ok(())
    }
}

pub(super) fn metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) || (!meta.is_file() && !meta.is_dir()) => Err(invalid(format!(
            "补丁路径包含链接或特殊文件：{}",
            path.display()
        ))),
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub(super) fn root(path: &Path) -> Result<PathBuf> {
    if !metadata(path)?.is_some_and(|meta| meta.is_dir()) {
        return Err(invalid(format!("目录不存在：{}", path.display())));
    }
    Ok(fs::canonicalize(path)?)
}

/// Validate every ancestor, including those in a library-controlled directory tree.
pub(super) fn lookup(root: &Path, path: &str, directory: bool) -> Result<Option<Metadata>> {
    relative(path)?;
    let mut parts = path.split('/').peekable();
    let mut current = root.to_owned();
    while let Some(part) = parts.next() {
        // Windows accepts 8.3 aliases and case-insensitive lookups. Refuse aliases and
        // inconsistent casing to keep one transaction entry per actual file on all platforms.
        let exact = exact_child(&current, part)?;
        current.push(part);
        let Some(meta) = metadata(&current)? else {
            return Ok(None);
        };
        if !exact || meta.is_dir() != (parts.peek().is_some() || directory) {
            return Err(invalid(format!(
                "补丁路径类型或名称不匹配：{}",
                current.display()
            )));
        }
        if parts.peek().is_none() {
            return Ok(Some(meta));
        }
    }
    Ok(None)
}

fn exact_child(parent: &Path, part: &str) -> Result<bool> {
    let folded = part.to_uppercase();
    let mut exact = false;
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == part {
            exact = true;
        } else if name.to_string_lossy().to_uppercase() == folded {
            return Err(invalid(format!(
                "补丁路径大小写冲突：{}",
                entry.path().display()
            )));
        }
    }
    Ok(exact)
}

pub(super) fn create_parents(root: &Path, file: &str, created: &mut Vec<PathBuf>) -> Result<()> {
    if let Some((parents, _)) = file.rsplit_once('/') {
        let mut current = root.to_owned();
        for part in parents.split('/') {
            current.push(part);
            match metadata(&current)? {
                Some(meta) if meta.is_dir() => {}
                Some(_) => {
                    return Err(invalid(format!(
                        "补丁父路径不是目录：{}",
                        current.display()
                    )));
                }
                None => {
                    fs::create_dir(&current)?;
                    created.push(current.clone());
                }
            }
        }
    }
    Ok(())
}
