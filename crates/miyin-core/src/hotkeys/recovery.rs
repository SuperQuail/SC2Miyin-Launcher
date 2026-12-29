//! 按热键档记录最近的恢复点。只允许撤销当前档案最后一次成功写入。
use super::{Entry, WRITING, parse, replace, validate};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Record {
    profile: String,
    folder: String,
    before: String,
    after: String,
}

pub(super) fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub(super) fn profile_id(path: &Path) -> Result<String> {
    Ok(digest(path.canonicalize()?.as_os_str().as_encoded_bytes()))
}

fn index(root: &Path, profile: &str) -> PathBuf {
    root.join(format!("last-{profile}.json"))
}

pub(super) fn save(path: &Path, updated: &str, root: &Path, before: &[u8]) -> Result<PathBuf> {
    let profile = profile_id(path)?;
    let backup = replace(path, updated, root, before)?;
    // 备份和热键档均已落盘。索引不可写时保留原始备份，不让界面误报保存失败。
    if let Some(folder) = backup
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
    {
        let record = Record {
            profile,
            folder: folder.into(),
            before: digest(before),
            after: digest(updated.as_bytes()),
        };
        if let Ok(text) = serde_json::to_string(&record) {
            let _ = crate::library::write_atomic(&index(root, &record.profile), &text);
        }
    }
    Ok(backup)
}

/// 校验当前账号、热键档、保存后快照和备份内容，完整恢复原文件（含 BOM 和注释）。
/// 恢复本身也会备份，便于撤销误操作。
pub fn restore_last(
    documents: &Path,
    path: &Path,
    expected: &[Entry],
    backup_root: &Path,
) -> Result<Vec<Entry>> {
    let _guard = WRITING
        .lock()
        .map_err(|_| Error::Parse("热键档写入中断，请重试".into()))?;
    validate(documents, path)?;
    let profile = profile_id(path)?;
    let unavailable = || Error::Parse("此热键档没有可恢复的备份，或备份已损坏".into());
    let bytes = fs::read(index(backup_root, &profile)).map_err(|_| unavailable())?;
    let record: Record = serde_json::from_slice(&bytes).map_err(|_| unavailable())?;
    if record.profile != profile
        || record.folder.is_empty()
        || !record
            .folder
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-')
    {
        return Err(unavailable());
    }
    let current = fs::read_to_string(path)?;
    if digest(current.as_bytes()) != record.after
        || parse(current.trim_start_matches('\u{feff}')) != expected
    {
        return Err(Error::Parse(
            "热键档已变化，为避免覆盖外部修改，未恢复备份".into(),
        ));
    }
    let dir = backup_root.join(record.folder);
    let source = dir.join(path.file_name().ok_or_else(unavailable)?);
    if source.is_symlink()
        || dir.is_symlink()
        || !source.is_file()
        || !source
            .canonicalize()?
            .starts_with(backup_root.canonicalize()?)
    {
        return Err(unavailable());
    }
    let old = fs::read_to_string(source)?;
    if digest(old.as_bytes()) != record.before {
        return Err(unavailable());
    }
    save(path, &old, backup_root, current.as_bytes())?;
    Ok(parse(old.trim_start_matches('\u{feff}')))
}
