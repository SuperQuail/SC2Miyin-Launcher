//! 历史版本差异清单的计算与合成：文件哈希、按改动路径比较新旧版本、旧文件内容进入共享内容目录，
//! 以及把旧差异与新差异合成为相对新当前版本的差异。

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::*;

pub(super) fn blob_path(root: &Path, hash: &str) -> PathBuf {
    root.join(BLOBS).join(&hash[..2]).join(&hash[2..])
}
pub(super) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), size))
}
pub(super) fn link_or_copy(from: &Path, to: &Path) -> Result<()> {
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to)?;
    }
    Ok(())
}
pub(super) fn join_rel(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
    }
    path
}
/// 相对版本根的文件路径：排除控制面板数据目录，其余按补丁路径规则校验。
fn relative_of(root: &Path, path: &Path) -> Result<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| invalid("版本文件路径无效，请检查战役库目录。"))?
        .to_str()
        .ok_or_else(|| invalid("版本文件名无效，请检查战役库目录。"))?
        .replace('\\', "/");
    paths::patch_target(&relative)?;
    Ok(relative)
}
/// 旧版本的某个文件进入共享内容目录，返回清单项。
fn store_old(root: &Path, relative: &str, path: &Path) -> Result<DeltaFile> {
    let (sha256, size) = hash_file(path)?;
    let blob = blob_path(root, &sha256);
    if !blob.try_exists()? {
        if let Some(dir) = blob.parent() {
            fs::create_dir_all(dir)?;
        }
        link_or_copy(path, &blob)?;
    }
    Ok(DeltaFile {
        path: relative.to_string(),
        sha256,
        size,
    })
}
/// 两份内容是否相同：大小不同直接判定不同，大小相同再比较哈希。
fn differs(old: &Path, new: &Path, old_size: u64) -> Result<bool> {
    let new_size = fs::metadata(new)?.len();
    if new_size != old_size {
        return Ok(true);
    }
    let (old_hash, _) = hash_file(old)?;
    let (new_hash, _) = hash_file(new)?;
    Ok(old_hash != new_hash)
}
/// 计算旧版本相对当前版本的差异。`affected` 为已知的改动路径（增量补丁条目）；
/// 为空时完整比较新旧目录。
pub(super) fn build_delta(
    root: &Path,
    old: &Path,
    current: &Path,
    affected: Option<&[String]>,
) -> Result<Delta> {
    let mut restore: BTreeMap<String, DeltaFile> = BTreeMap::new();
    let mut remove: BTreeSet<String> = BTreeSet::new();
    match affected {
        Some(list) => {
            let mut seen = BTreeSet::new();
            for relative in list {
                paths::patch_target(relative)?;
                if !seen.insert(relative.to_uppercase()) {
                    continue;
                }
                let old_path = join_rel(old, relative);
                let new_path = join_rel(current, relative);
                let old_meta = paths::metadata(&old_path)?.filter(|meta| meta.is_file());
                let new_meta = paths::metadata(&new_path)?.filter(|meta| meta.is_file());
                match (old_meta, new_meta) {
                    (Some(_), None) => {
                        restore.insert(relative.clone(), store_old(root, relative, &old_path)?);
                    }
                    (None, Some(_)) => {
                        remove.insert(relative.clone());
                    }
                    (Some(old_meta), Some(_)) => {
                        if differs(&old_path, &new_path, old_meta.len())? {
                            restore.insert(relative.clone(), store_old(root, relative, &old_path)?);
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        None => {
            for item in walkdir::WalkDir::new(old).min_depth(1).follow_links(false) {
                let item = item.map_err(|error| invalid(format!("读取版本目录失败：{error}")))?;
                let meta = paths::metadata(item.path())?
                    .ok_or_else(|| invalid("版本文件已变化，请刷新后重试。"))?;
                if meta.is_dir() {
                    continue;
                }
                let relative = relative_of(old, item.path())?;
                let new_path = join_rel(current, &relative);
                match paths::metadata(&new_path)?.filter(|meta| meta.is_file()) {
                    Some(_) => {
                        if differs(item.path(), &new_path, meta.len())? {
                            restore
                                .insert(relative.clone(), store_old(root, &relative, item.path())?);
                        }
                    }
                    None => {
                        restore.insert(relative.clone(), store_old(root, &relative, item.path())?);
                    }
                }
            }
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
                if meta.is_dir() {
                    continue;
                }
                let relative = relative_of(current, item.path())?;
                if paths::metadata(&join_rel(old, &relative))?.is_none() {
                    remove.insert(relative);
                }
            }
        }
    }
    Ok(Delta {
        format: DELTA_FORMAT,
        restore: restore.into_values().collect(),
        remove: remove.into_iter().collect(),
    })
}
/// 把历史条目清单里的路径整理成 `(restore 映射, remove 集合)`。
pub(super) fn delta_maps(delta: &Delta) -> (BTreeMap<&str, &DeltaFile>, BTreeSet<&str>) {
    (
        delta
            .restore
            .iter()
            .map(|file| (file.path.as_str(), file))
            .collect(),
        delta.remove.iter().map(String::as_str).collect(),
    )
}
/// 把 `older`（相对旧当前版本）与 `shift`（旧当前版本相对新当前版本）合成为
/// 相对新当前版本的差异。
pub(super) fn compose(older: &Delta, shift: &Delta) -> Delta {
    let (older_restore, older_remove) = delta_maps(older);
    let (shift_restore, shift_remove) = delta_maps(shift);
    let mut paths: BTreeSet<&str> = BTreeSet::new();
    paths.extend(older_restore.keys().copied());
    paths.extend(older_remove.iter().copied());
    paths.extend(shift_restore.keys().copied());
    paths.extend(shift_remove.iter().copied());
    let mut restore = BTreeMap::new();
    let mut remove = BTreeSet::new();
    for path in paths {
        if let Some(file) = older_restore.get(path) {
            restore.insert(path.to_string(), (*file).clone());
        } else if older_remove.contains(path) {
            remove.insert(path.to_string());
        } else if let Some(file) = shift_restore.get(path) {
            restore.insert(path.to_string(), (*file).clone());
        } else if shift_remove.contains(path) {
            remove.insert(path.to_string());
        }
    }
    Delta {
        format: DELTA_FORMAT,
        restore: restore.into_values().collect(),
        remove: remove.into_iter().collect(),
    }
}
