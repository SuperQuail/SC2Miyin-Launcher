//! 战役库的可重建缓存。只接受固定子目录和摘要文件名，拒绝链接和特殊文件。
use super::incremental_patch::paths;
use crate::error::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_CACHE: u64 = 2 << 20;

pub(super) struct Cache<'a> {
    root: &'a Path,
    kind: &'static str,
    file: String,
}

impl<'a> Cache<'a> {
    pub(super) fn new(root: &'a Path, kind: &'static str, key: &[u8]) -> Self {
        Self {
            root,
            kind,
            file: format!("{:x}.json", Sha256::digest(key)),
        }
    }

    fn path(&self, create: bool) -> Option<PathBuf> {
        let mut dir = self.root.to_owned();
        if !paths::metadata(&dir).ok()??.is_dir() {
            return None;
        }
        for part in ["cache", self.kind] {
            dir.push(part);
            if create && paths::metadata(&dir).ok()?.is_none() {
                let _ = fs::create_dir(&dir);
            }
            if !paths::metadata(&dir).ok()??.is_dir() {
                return None;
            }
        }
        Some(dir.join(&self.file))
    }

    pub(super) fn read<T: DeserializeOwned>(&self) -> Option<T> {
        let path = self.path(false)?;
        let meta = paths::metadata(&path).ok()??;
        if !meta.is_file() || meta.len() > MAX_CACHE {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(MAX_CACHE)
            .read_to_end(&mut bytes)
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) fn write(&self, value: &impl Serialize) -> Result<()> {
        let Some(path) = self.path(true) else {
            return Ok(());
        };
        if paths::metadata(&path)?.is_some_and(|m| !m.is_file()) {
            return Ok(());
        }
        let bytes = serde_json::to_vec(value)?;
        if bytes.len() as u64 <= MAX_CACHE
            && let Some(dir) = path.parent()
        {
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(&bytes)?;
            file.persist(path).map_err(|e| Error::Io(e.error))?;
        }
        Ok(())
    }
}
