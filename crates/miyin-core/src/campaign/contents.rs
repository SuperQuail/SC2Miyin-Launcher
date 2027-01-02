//! **任意打包形式**的统一读取层。
//!
//! 所有格式（zip / 7z / rar / tar / cpio / …）都由内置 7-Zip 读 —— 见 crate::archive。
//! 这一层只做两件事：把 7-Zip 的条目清单翻译成 ContentEntry，
//! 以及把「目录」这种来源当成包来读（「从文件夹导入」不复制）。
//!
//! # 为什么不自带 zip 解析
//!
//! 原生 zip 更快，但会引入第二套编码与加密行为：中文名在 zip crate 与 7-Zip
//! 之间可能解出不同结果，加密包的 PasswordRequired / WrongPassword 也需各判一次。
//! 代价是「同名包有时能导入有时不能」，而这点速度在导入这种一次性操作上并不值得。
//!
//! # 密码
//!
//! 加密的包**不视为「文件已损坏」**：缺密码返回 `Error::PasswordRequired`，
//! 密码错返回 `Error::WrongPassword`，调用方据此向用户索取密码。

use std::path::{Path, PathBuf};

use crate::archive;
use crate::error::{Error, Result};

/// 包里的一个条目。
#[derive(Debug, Clone)]
pub struct ContentEntry {
    /// 包内相对路径（正斜杠）。
    pub name: String,
    /// 解压后的字节数。
    pub size: u64,
    /// 是不是目录。
    pub is_dir: bool,
}

/// 一个包的内容。
pub struct Contents {
    /// 压缩包本体；来源是目录时是 None。
    archive: Option<PathBuf>,
    /// 与 entries 一一对齐的磁盘路径；目录来源才有，压缩包条目是空路径。
    files: Vec<PathBuf>,
    entries: Vec<ContentEntry>,
    /// 读加密条目用的密码。
    password: Option<String>,
    /// 普通单卷 RAR 可以独立读取各张地图。
    pub(super) independent_maps: bool,
}

impl Contents {
    /// 打开一个包。
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_source(path, None)
    }

    /// 打开一个包，带密码。
    ///
    /// 加密的包缺密码 / 密码错会分别返回 PasswordRequired / WrongPassword ——
    /// 调用方据此向用户索取密码，而不视为「文件已损坏」。
    pub fn open_with_password(path: &Path, password: Option<&str>) -> Result<Self> {
        Self::open_source(path, password)
    }

    /// 打开一个来源：**目录**直接就着盘读（「从文件夹导入」不复制），文件交给 7-Zip。
    pub fn open_source(path: &Path, password: Option<&str>) -> Result<Self> {
        if path.is_dir() {
            return Self::open_dir(path);
        }

        if !path.is_file() {
            return Err(Error::PackageRejected(format!(
                "未找到文件：{}",
                path.display()
            )));
        }

        let (listing, independent_maps) = archive::list_for_inspection(path, password)?;
        let mut contents = Self::from_listing(path, password, listing);
        contents.independent_maps = independent_maps;
        Ok(contents)
    }

    pub(super) fn from_listing(
        path: &Path,
        password: Option<&str>,
        listing: Vec<archive::RawEntry>,
    ) -> Self {
        let mut entries = Vec::with_capacity(listing.len());
        for item in listing {
            entries.push(ContentEntry {
                name: item.name,
                size: item.size,
                is_dir: item.is_dir,
            });
        }

        Self {
            archive: Some(path.to_path_buf()),
            files: Vec::new(),
            entries,
            password: password.map(str::to_string),
            independent_maps: false,
        }
    }

    /// 直接把一个**目录**当成包读：只列清单，不复制、不落盘。
    ///
    /// 「从文件夹导入」和收编游戏目录里已有的战役都走这里。
    pub fn open_dir(dir: &Path) -> Result<Self> {
        if !dir.is_dir() {
            return Err(Error::PackageRejected(format!(
                "未找到文件夹：{}",
                dir.display()
            )));
        }

        let mut collected = Vec::new();
        let mut root = dir;
        // 选中的是解开的载荷时，包内路径要保留 .SC2Map / .SC2Mod 这一层。
        if let (Some(parent), Some(name)) = (dir.parent(), dir.file_name())
            && super::package::payload_root(Path::new(name)).is_some()
        {
            root = parent;
            collected.push((name.to_string_lossy().into_owned(), PathBuf::new()));
        }
        collect_dir(root, dir, &mut collected)?;
        collected.sort_by(|left, right| left.0.cmp(&right.0));
        let (files, entries) = split_collected(collected);

        Ok(Self {
            archive: None,
            files,
            entries,
            password: None,
            independent_maps: false,
        })
    }

    /// 条目清单。
    pub fn entries(&self) -> &[ContentEntry] {
        &self.entries
    }

    /// 读出一个条目的全部字节。
    pub fn read(&mut self, index: usize) -> Option<Vec<u8>> {
        self.read_at(index)
    }

    pub(super) fn read_at(&self, index: usize) -> Option<Vec<u8>> {
        let entry = self.entries.get(index)?;
        match &self.archive {
            Some(archive) => {
                archive::read_entry(archive, &entry.name, self.password.as_deref()).ok()
            }
            None => {
                let path = self.files.get(index)?;
                std::fs::read(path).ok()
            }
        }
    }

    /// 把一个条目复制到目标路径（大文件不必先读进内存）。
    pub fn copy_to(&mut self, index: usize, target: &Path) -> Result<()> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| Error::PackageRejected("条目下标越界".to_string()))?;

        match &self.archive {
            Some(archive) => {
                archive::extract_entry(archive, &entry.name, target, self.password.as_deref())
            }
            None => {
                let source = self
                    .files
                    .get(index)
                    .filter(|path| !path.as_os_str().is_empty())
                    .ok_or_else(|| Error::PackageRejected("条目下标越界".to_string()))?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(source, target)?;
                Ok(())
            }
        }
    }

    /// 把**整个包**一次解到目标目录。
    ///
    /// 逐条 `copy_to` 对压缩包等于「一个条目起一个 7-Zip 进程」—— 数百个条目的包会慢到
    /// 不可接受，因此整包落盘走这一条。返回 false 表示来源是目录，不存在整体解压。
    pub fn unpack_all(&mut self, destination: &Path, content_root: &str) -> Result<bool> {
        let Some(archive) = &self.archive else {
            return Ok(false);
        };

        *self = Self::unpack_archive(archive, content_root, destination, self.password.as_deref())?;
        Ok(true)
    }

    /// 用本次解压前校验过的清单统计文件，避免额外列包和验证密码。
    pub(super) fn unpack_archive(
        archive: &Path,
        content_root: &str,
        destination: &Path,
        password: Option<&str>,
    ) -> Result<Self> {
        // 7-Zip 不认「剥掉前缀」，所以先整包解到暂存目录，再按内容根搬过去。
        let temp = archive::TempDir::new("unpack")?;
        let listing = archive::extract_campaign(archive, &temp, password)?;

        let strip = content_root
            .replace('\\', "/")
            .split('/')
            .filter(|part| !part.is_empty())
            .count();
        // 逐文件逐个 rename 的代价是「一万个文件 = 一万次 rename」。内容根是包外又多套的
        // 一层时按顶层条目整体 rename（见 `promote`），无法整体移动的布局才退回逐文件。
        if !promote(temp.path(), content_root, destination)? {
            copy_stripped(temp.path(), destination, strip)?;
        }
        Ok(Self::from_listing(archive, password, listing))
    }
}

/// 把内容根下面的顶层条目整体 rename 到 destination。
///
/// 目录 rename 是 O(1)：一万个文件也只要搬内容根下那几十个顶层条目。
/// 返回 false = 布局不适用（内容根之外还有兄弟条目、或目标位置已撞名），
/// 交给 [`copy_stripped`] 逐文件搬，与既有的逐文件路径行为一致。
fn promote(temp: &Path, content_root: &str, destination: &Path) -> Result<bool> {
    let normalized = content_root.replace('\\', "/");
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();

    // 内容根路径上每一层都必须只有一个条目：旁边还有其它条目时，逐文件搬只会保留
    // 内容根内的部分，整体 rename 无法做到这一点，因此该布局直接退回逐文件。
    for depth in 1..=parts.len() {
        let ancestor = parts[..depth]
            .iter()
            .fold(temp.to_path_buf(), |path, part| path.join(part));
        let parent = ancestor.parent().unwrap_or(temp);
        if read_children(parent)?.len() != 1 {
            return Ok(false);
        }
    }

    let source = parts
        .iter()
        .fold(temp.to_path_buf(), |path, part| path.join(part));
    if !source.is_dir() {
        return Ok(false);
    }

    std::fs::create_dir_all(destination)?;
    let children = read_children(&source)?;
    let mut targets = Vec::with_capacity(children.len());
    for child in &children {
        let Some(name) = child.file_name() else {
            return Ok(false);
        };
        let target = crate::safety::ensure_within(destination, &destination.join(name))?;
        if target.exists() {
            return Ok(false);
        }
        targets.push(target);
    }
    for (child, target) in children.iter().zip(targets) {
        crate::platform::rename_locked_or_retry(child, &target)?;
    }
    Ok(true)
}

/// 目录下的条目（排序只是为了结果稳定，便于测试与排查）。
fn read_children(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut items: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|item| item.path())
        .collect();
    items.sort();
    Ok(items)
}

/// 把 source 下的内容按 strip 段前缀移动到 destination。
///
/// 解压之后的主要耗时就在这里（上万个小文件逐个 rename，跨卷时还需复制）：按已移动的
/// 文件数上报铺设进度，否则界面会一直停在解压的 100%。
fn copy_stripped(source: &Path, destination: &Path, strip: usize) -> Result<()> {
    let mut collected = Vec::new();
    collect_dir(source, source, &mut collected)?;

    let moves: Vec<(String, PathBuf)> = collected
        .into_iter()
        .filter_map(|(name, path)| {
            if path.as_os_str().is_empty() {
                return None;
            }
            let parts: Vec<&str> = name.split('/').collect();
            if parts.len() <= strip {
                return None;
            }
            Some((parts[strip..].join("/"), path))
        })
        .collect();
    let total = moves.len() as u64;

    for (done, (relative, path)) in moves.into_iter().enumerate() {
        let target = crate::safety::ensure_within(destination, &destination.join(relative))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::platform::move_path(&path, &target)?;
        crate::progress::report(crate::progress::Snapshot {
            percent: None,
            files: done as u64 + 1,
            total_files: total,
            bytes: 0,
            stage: crate::progress::Stage::Install,
        });
    }

    Ok(())
}

/// 递归收集目录：返回 (包内相对路径, 磁盘路径)。
///
/// 目录的磁盘路径用**空串**占位，保证与条目清单一一对齐。
fn collect_dir(root: &Path, current: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    for item in std::fs::read_dir(current)?.flatten() {
        let path = item.path();
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let name = relative.to_string_lossy().replace('\\', "/");

        // 目录包直接复制会把链接目标变成普通文件，入库后无法再判断说明是否来自包外。
        let meta = item.metadata()?;
        if crate::safety::is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            out.push((name, PathBuf::new()));
            collect_dir(root, &path, out)?;
        } else {
            out.push((name, path));
        }
    }

    Ok(())
}

/// 把 collect_dir 的结果拆成「与条目一一对齐的磁盘路径」+ 条目清单。
///
/// 两半必须**一一对齐**（目录的路径占空串），否则按下标读内容会串位。
fn split_collected(collected: Vec<(String, PathBuf)>) -> (Vec<PathBuf>, Vec<ContentEntry>) {
    let files: Vec<PathBuf> = collected.iter().map(|(_, path)| path.clone()).collect();
    let entries = collected
        .into_iter()
        .map(|(name, path)| ContentEntry {
            size: if path.as_os_str().is_empty() {
                0
            } else {
                std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0)
            },
            is_dir: path.as_os_str().is_empty(),
            name,
        })
        .collect();
    (files, entries)
}

#[cfg(test)]
mod tests;
