//! Root-only Git ignore rules shared by patch indexing and the source tree.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use super::{PendingFile, invalid, paths};
use crate::error::{Error, Result};

/// Name of the root-only authoring configuration file.
pub const IGNORE_FILE: &str = ".miyinignore";

// A scan must not see the temporary sibling used to publish the configuration.
static CONFIG_WRITE: RwLock<()> = RwLock::new(());

pub(super) fn scan_guard() -> RwLockReadGuard<'static, ()> {
    CONFIG_WRITE.read().unwrap_or_else(|e| e.into_inner())
}

/// A snapshot of the workspace root's Git ignore rules.
pub struct WorkspaceIgnore(Gitignore);

impl WorkspaceIgnore {
    /// Load the workspace rules. A missing configuration is equivalent to an empty one.
    pub fn load(source_root: &Path) -> Result<Self> {
        Self::parse(&read_ignore(source_root)?)
    }

    fn parse(contents: &str) -> Result<Self> {
        // Match against source-relative paths, regardless of the workspace's location.
        let config = PathBuf::from(IGNORE_FILE);
        let mut builder = GitignoreBuilder::new(".");
        let contents = contents.strip_prefix('\u{feff}').unwrap_or(contents);
        for (index, line) in contents.lines().enumerate() {
            builder
                .add_line(Some(config.clone()), line)
                .map_err(|error| Error::Parse(format!("{IGNORE_FILE}:{}：{error}", index + 1)))?;
        }
        builder
            .build()
            .map(Self)
            .map_err(|error| Error::Parse(format!("{IGNORE_FILE}：{error}")))
    }

    /// Test a source-relative entry, including whether any parent would have been pruned.
    ///
    /// Git cannot re-include a file inside an excluded directory. Each ancestor therefore
    /// needs its own final match, even when the entry itself matches a negation.
    pub fn is_ignored(&self, relative: &Path, is_dir: bool) -> bool {
        self.ignores_entry(relative, is_dir)
            || relative
                .ancestors()
                .skip(1)
                .any(|parent| self.ignores_entry(parent, true))
    }

    // Walkers that already pruned parents can avoid matching them again for every child.
    pub(super) fn ignores_entry(&self, relative: &Path, is_dir: bool) -> bool {
        if relative.as_os_str().is_empty() {
            return false;
        }
        if relative == Path::new(IGNORE_FILE)
            || (cfg!(windows) && relative.as_os_str().eq_ignore_ascii_case(IGNORE_FILE))
        {
            return true;
        }
        self.0.matched(relative, is_dir).is_ignore()
    }
}

/// Read the UTF-8 root configuration verbatim. A missing file returns an empty string.
pub fn read_ignore(source_root: &Path) -> Result<String> {
    let root = paths::canonical_root(source_root)?;
    if check_config(&root)? {
        Ok(fs::read_to_string(root.join(IGNORE_FILE))?)
    } else {
        Ok(String::new())
    }
}

/// Validate and atomically replace the UTF-8 root configuration.
///
/// The source root must exist. Links and special files are rejected, including Windows
/// junctions. Invalid rules leave the existing file intact.
pub fn write_ignore(source_root: &Path, contents: &str) -> Result<()> {
    WorkspaceIgnore::parse(contents)?;
    let _guard = CONFIG_WRITE.write().unwrap_or_else(|e| e.into_inner());
    let root = paths::canonical_root(source_root)?;
    let target = root.join(IGNORE_FILE);
    check_config(&root)?;
    let pending = PendingFile::new(&target)?;
    let mut file = File::create_new(&pending.file)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()?;
    drop(file);
    pending.publish(&target)
}

fn check_config(root: &Path) -> Result<bool> {
    match paths::check_source_path(root, IGNORE_FILE)? {
        Some(metadata) if metadata.is_file() => Ok(true),
        Some(_) => Err(invalid(format!("{IGNORE_FILE} 必须是普通文件"))),
        None => Ok(false),
    }
}
