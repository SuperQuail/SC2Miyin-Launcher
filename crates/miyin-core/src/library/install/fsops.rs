//! 写盘用的文件系统小工具：路径解析、写盘闸门、拷贝与体积统计。

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::{Error, Result};
use crate::safety;
use crate::sc2::Installation;

impl super::Item {
    pub(super) fn append_dirs(&self, target: &str, needed: &mut Vec<String>) {
        if let Some(tree) = &self.tree {
            needed.extend(
                tree.entries
                    .values()
                    .filter(|m| m.dir)
                    .map(|m| format!("{target}/{}", m.relative)),
            );
            return;
        }
        for entry in walkdir::WalkDir::new(&self.source)
            .min_depth(1)
            .into_iter()
            .flatten()
        {
            if entry.file_type().is_dir() {
                if let Ok(relative) = entry.path().strip_prefix(&self.source) {
                    let relative = relative.to_string_lossy().replace('\\', "/");
                    needed.push(format!("{target}/{relative}"));
                }
            }
        }
    }

    pub(super) fn copy_tree(&self, staged: &Path, created: impl FnMut(&Path)) -> Result<()> {
        match &self.tree {
            Some(tree) => tree.copy_to(staged, created),
            None => crate::platform::copy_tree(&self.source, staged, created),
        }
    }

    pub(super) fn installed(
        &self,
        data: &Path,
        owner: &super::Owner,
        backup: Option<String>,
    ) -> super::Installed {
        super::Installed {
            target: self.target.clone(),
            owner: owner.clone(),
            backup,
            source: Some(source_key(data, &self.source)),
        }
    }
}

/// 清单里记的「来源」：**优先相对库根**（统一 `/` 分隔），库外的源退回绝对路径。
///
/// 库根会跟着数据迁移 / 游戏目录搬家而变（`AGENTS.md` §14.1）：记绝对路径的话，
/// 搬一次家反查就再也对不上装到哪了 —— 打开地图只能退回库里那份，
/// 而那份在游戏目录外，打不开（R3）。库外的源（老调用方）保留绝对路径。
pub(super) fn source_key(data: &Path, source: &Path) -> String {
    match source.strip_prefix(data) {
        Ok(rest) if !rest.as_os_str().is_empty() => rest.to_string_lossy().replace('\\', "/"),
        _ => source.to_string_lossy().to_string(),
    }
}

/// 把相对路径解析成游戏目录下的绝对路径，并过白名单校验。
pub(super) fn resolve(installation: &Installation, relative: &str) -> Result<PathBuf> {
    let path = installation
        .root
        .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
    allowed_target(installation, &path)
}

/// 校验目标落在**星际争霸安装目录之内**。
///
/// 早先只放行 `Maps` / `Mods` / `Interfaces` 三个根，代价是复刻战役整包装不进去：
/// 地图要落在 `Maps/Starcraft Mass Recall/…`（启动器地图按这个相对 `Maps/` 的
/// 路径联动关卡），却被自己的闸门拒绝，用户看到的是「拒绝往 … 写东西」。
///
/// 现在放开成**目录内任意位置**：想覆盖 `SC2Data/`、想换 `Versions/` 里的东西
/// 都随作者 —— 自由度归作者，**出目录一律拒绝**。
///
/// 安全感不来自收窄路径，而来自**动之前先备份**：`apply` 会把要覆盖的原件挪进
/// `data/backup/` 并记账，`remove` 原样还原；`preview` 先把要动的东西列出来。
/// 见 `docs/developer-workflow.md` §2。
///
/// 这是写盘的最后一道闸门 —— 不依赖上游校验过没有。
fn allowed_target(installation: &Installation, path: &Path) -> Result<PathBuf> {
    safety::ensure_within(&installation.root, path).map_err(|_| {
        Error::PackageRejected(format!(
            "无法写入 {}：只能写入星际争霸 II 安装目录内的文件",
            path.display()
        ))
    })
}

/// 一个文件或一棵目录树有多大；不存在就是 0。
pub(super) fn path_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }

    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

/// 大地图按范围分给同一组线程。无论目录中有多少文件，最多同时读八对。
pub(super) fn matches_payloads(installation: &Installation, items: &[super::Item]) -> Result<bool> {
    let limit = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let mut jobs = Vec::new();
    for item in items {
        // 逐文件合成包含多个来源，不能只比较本体目录后复用旧安装。
        if item.tree.is_some() {
            return Ok(false);
        }
        let target = resolve(installation, &item.target)?;
        if !target.try_exists()? || !collect_pairs(&item.source, &target, limit, &mut jobs)? {
            return Ok(false);
        }
    }
    compare(&mut jobs, limit)
}

struct Part {
    source: PathBuf,
    target: PathBuf,
    offset: u64,
    len: u64,
    last: bool,
}

fn compare(jobs: &mut [Part], limit: usize) -> Result<bool> {
    // 大块优先，空闲线程继续领下一块，避免几个大组件恰好排在同一批。
    jobs.sort_unstable_by_key(|part| std::cmp::Reverse(part.len));
    let next = AtomicUsize::new(0);
    let check = || -> io::Result<bool> {
        let mut buffer = vec![0; 2 * 256 * 1024];
        while let Some(part) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            if !part.matches(&mut buffer)? {
                next.store(jobs.len(), Ordering::Relaxed);
                return Ok(false);
            }
        }
        Ok(true)
    };
    if jobs.len() <= 1 || limit == 1 {
        return Ok(check()?);
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..limit.min(jobs.len()) {
            workers.push(std::thread::Builder::new().spawn_scoped(scope, check)?);
        }
        let mut matches = true;
        for worker in workers {
            matches &= worker
                .join()
                .map_err(|_| std::io::Error::other("战役文件检查线程异常退出"))??;
        }
        Ok(matches)
    })
}

impl Part {
    fn matches(&self, buffer: &mut [u8]) -> io::Result<bool> {
        // 各段独立打开，避免共享文件位置导致漏读。即使两边同时被截断也不能判为相同。
        let mut left = std::fs::File::open(&self.source)?;
        let mut right = std::fs::File::open(&self.target)?;
        if self.offset > 0 {
            left.seek(SeekFrom::Start(self.offset))?;
            right.seek(SeekFrom::Start(self.offset))?;
        }
        let (a, b) = buffer.split_at_mut(buffer.len() / 2);
        let mut remaining = self.len;
        while remaining != 0 {
            let n = remaining.min(a.len() as u64) as usize;
            let read = left
                .read_exact(&mut a[..n])
                .and_then(|_| right.read_exact(&mut b[..n]));
            if let Err(error) = read {
                if error.kind() == io::ErrorKind::UnexpectedEof {
                    return Ok(false);
                }
                return Err(error);
            }
            if a[..n] != b[..n] {
                return Ok(false);
            }
            remaining -= n as u64;
        }
        Ok(!self.last || (left.read(&mut a[..1])? == 0 && right.read(&mut b[..1])? == 0))
    }
}

/// 先核对相对路径、类型和长度。目录不跟随链接，长度相同的文件仍要逐字节比对。
fn collect_pairs(
    source: &Path,
    target: &Path,
    limit: usize,
    jobs: &mut Vec<Part>,
) -> io::Result<bool> {
    let entries = |path: &Path| {
        walkdir::WalkDir::new(path)
            .follow_root_links(false)
            .sort_by_file_name()
            .into_iter()
    };
    let mut installed = entries(target);
    for entry in entries(source) {
        let src = entry?;
        let Some(dst) = installed.next().transpose()? else {
            return Ok(false);
        };
        if src.path().strip_prefix(source).ok() != dst.path().strip_prefix(target).ok()
            || src.file_type() != dst.file_type()
        {
            return Ok(false);
        }
        if src.file_type().is_dir() {
            continue;
        }
        let len = src.metadata()?.len();
        if !src.file_type().is_file() || len != dst.metadata()?.len() {
            return Ok(false);
        }
        let count = len.div_ceil(16 * 1024 * 1024).clamp(1, limit as u64);
        let block = len.div_ceil(count);
        for i in 0..count {
            let offset = i * block;
            jobs.push(Part {
                source: src.path().to_owned(),
                target: dst.path().to_owned(),
                offset,
                len: block.min(len - offset),
                last: i + 1 == count,
            });
        }
    }
    Ok(installed.next().transpose()?.is_none())
}

/// 目录载荷整棵复制成功后再放入目标位置，避免失败时与还原的原件合并。
pub(super) fn copy_entry(item: &super::Item, target: &Path) -> Result<()> {
    if item.tree.is_none() && !item.source.is_dir() {
        return crate::platform::copy_path(&item.source, target);
    }
    let parent = target
        .parent()
        .ok_or_else(|| Error::UnresolvablePath(target.into()))?;
    let temp = tempfile::Builder::new()
        .prefix(".miyin-copy-")
        .tempdir_in(parent)?;
    let staged = temp.path().join("content");
    item.copy_tree(&staged, |_| {})?;
    std::fs::rename(staged, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;

    #[test]
    fn ranges_cover_the_whole_file_and_detect_changes_across_boundaries() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("source");
        let dst = temp.path().join("installed");
        let len = 32 * 1024 * 1024 + 3;
        File::create(&src).unwrap().set_len(len).unwrap();
        let mut file = File::create(&dst).unwrap();
        file.set_len(len).unwrap();
        let mut parts = Vec::new();
        assert!(collect_pairs(&src, &dst, 8, &mut parts).unwrap());
        assert_eq!(parts.len(), 3);
        assert_eq!(parts.iter().map(|p| p.len).sum::<u64>(), len);
        let boundary = parts[1].offset;
        assert!(compare(&mut parts, 8).unwrap());
        for offset in [0, boundary - 1, boundary, len - 1] {
            file.seek(SeekFrom::Start(offset)).unwrap();
            file.write_all(&[1]).unwrap();
            assert!(!compare(&mut parts, 8).unwrap(), "{offset}");
            file.seek(SeekFrom::Start(offset)).unwrap();
            file.write_all(&[0]).unwrap();
        }
        assert!(compare(&mut parts, 1).unwrap());
        file.set_len(len - 1).unwrap();
        assert!(!compare(&mut parts, 8).unwrap());
        file.set_len(len + 1).unwrap();
        assert!(!compare(&mut parts, 8).unwrap());
    }

    #[test]
    fn compare_includes_empty_files_and_rejects_extra_or_renamed_entries() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("source");
        let dst = temp.path().join("installed");
        for root in [&src, &dst] {
            fs::create_dir_all(root.join("empty")).unwrap();
            fs::write(root.join("a"), []).unwrap();
        }
        let mut jobs = Vec::new();
        assert!(collect_pairs(&src, &dst, 8, &mut jobs).unwrap());
        assert!(compare(&mut jobs, 8).unwrap());
        fs::write(dst.join("a"), [0]).unwrap();
        assert!(!compare(&mut jobs, 8).unwrap());
        assert!(!collect_pairs(&src, &dst, 8, &mut Vec::new()).unwrap());
        fs::write(dst.join("a"), []).unwrap();
        fs::create_dir(dst.join("extra")).unwrap();
        assert!(!collect_pairs(&src, &dst, 8, &mut Vec::new()).unwrap());
        fs::create_dir(src.join("renamed")).unwrap();
        assert!(!collect_pairs(&src, &dst, 8, &mut Vec::new()).unwrap());
    }
}
