//! 解压：把包里（剥掉内容根之后的）内容铺到目标目录。
//!
//! 这里也放「读一个条目 / 去掉内容根前缀」这两个最小的访问助手 ——
//! 预检（元数据解析、地图依赖扫描）和解压都要用。

use std::collections::HashSet;
use std::path::Path;

use crate::campaign::contents;
use crate::error::Result;

use super::paths::{safe_entry_path, strip_prefix};
use super::payloads::payload_root;
use super::types::Entry;

/// 解压统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExtractStats {
    pub files: usize,
    pub maps: usize,
    pub mods: usize,
    pub bytes: u64,
}

/// 把压缩包内容解压到目标目录（自动剥离内容根）。
///
/// 每一条落盘路径都会**再做一次包含性校验**：这是写盘的最后一道闸门，
/// 不依赖上游已经校验过。
pub fn extract_to(package: &Path, content_root: &str, destination: &Path) -> Result<ExtractStats> {
    extract_to_with_password(package, content_root, destination, None)
}

/// 同上，带密码（加密包预检通过之后才走到这里）。
///
/// 来源是目录时直接 `std::fs::copy`（见 `Contents` 的 Dir 后端），不从临时目录过一道。
pub fn extract_to_with_password(
    package: &Path,
    content_root: &str,
    destination: &Path,
    password: Option<&str>,
) -> Result<ExtractStats> {
    let mut archive = contents::Contents::open_source(package, password)?;
    let entries: Vec<Entry> = archive
        .entries()
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let relative = strip_prefix(&safe_entry_path(&item.name)?, content_root)?;
            (!relative.as_os_str().is_empty()).then_some(Entry {
                index,
                relative,
                size: item.size,
            })
        })
        .collect();
    let mut stats = ExtractStats::default();
    let mut roots = HashSet::new();
    for entry in entries
        .iter()
        .filter(|entry| !archive.entries()[entry.index].is_dir)
    {
        if let Some((root, is_mod)) = payload_root(&entry.relative)
            && roots.insert(root)
        {
            if is_mod {
                stats.mods += 1;
            } else {
                stats.maps += 1;
            }
        }
    }
    let total_files = entries
        .iter()
        .filter(|entry| !archive.entries()[entry.index].is_dir)
        .count();

    // 压缩包一次解完，避免每个条目都启动 7-Zip。
    if archive.unpack_all(destination, content_root)? {
        stats.files = total_files;
        stats.bytes = entries
            .iter()
            .filter(|entry| !archive.entries()[entry.index].is_dir)
            .map(|entry| entry.size)
            .sum();
        report(stats, total_files);
        return Ok(stats);
    }

    for entry in entries {
        let target = crate::safety::ensure_within(destination, &destination.join(&entry.relative))?;
        if archive.entries()[entry.index].is_dir {
            std::fs::create_dir_all(&target)?;
            continue;
        }

        archive.copy_to(entry.index, &target)?;
        stats.files += 1;
        stats.bytes += std::fs::metadata(&target)
            .map(|meta| meta.len())
            .unwrap_or(0);
        report(stats, total_files);
    }

    Ok(stats)
}

/// 读取包内某个条目的全部字节。
pub(crate) fn read_entry(archive: &mut contents::Contents, index: usize) -> Option<Vec<u8>> {
    archive.read(index)
}

fn report(stats: ExtractStats, total_files: usize) {
    crate::progress::report(crate::progress::Snapshot {
        percent: None,
        files: stats.files as u64,
        total_files: total_files as u64,
        bytes: stats.bytes,
        stage: crate::progress::Stage::Install,
    });
}
