//! **任意打包形式**的统一读取层。
//!
//! 所有格式（zip / 7z / rar / tar / cpio / …）都由内置 7-Zip 读 —— 见 crate::archive。
//! 这一层只做两件事：把 7-Zip 的条目清单翻译成 ContentEntry，
//! 以及把「目录」这种来源当成包来读（「从文件夹导入」不复制）。
//!
//! # 为什么不再自己解 zip
//!
//! 原生 zip 确实更快，但它带来第二套编码与加密行为：中文名在 zip crate 与 7-Zip
//! 之间可能解出不一样的结果，加密包的 PasswordRequired / WrongPassword 也要各判一次。
//! 用户遇到的是「同名包有时能导入有时不能」，而这点速度在导入这种一次性操作上不值。
//!
//! # 密码
//!
//! 加密的包**不当作"文件坏了"**：缺密码返回 Error::PasswordRequired，
//! 密码错返回 Error::WrongPassword，调用方据此去问用户。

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
}

impl Contents {
    /// 打开一个包。
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_source(path, None)
    }

    /// 打开一个包，带密码。
    ///
    /// 加密的包缺密码 / 密码错会分别返回 PasswordRequired / WrongPassword ——
    /// 调用方据此去要密码，而不是把它当成"文件坏了"。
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

        let listing = archive::list(path, password)?;
        let mut entries = Vec::with_capacity(listing.len());
        for item in listing {
            entries.push(ContentEntry {
                name: item.name,
                size: item.size,
                is_dir: item.is_dir,
            });
        }

        Ok(Self {
            archive: Some(path.to_path_buf()),
            files: Vec::new(),
            entries,
            password: password.map(str::to_string),
        })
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
        collect_dir(dir, dir, &mut collected)?;
        collected.sort_by(|left, right| left.0.cmp(&right.0));
        let (files, entries) = split_collected(collected);

        Ok(Self {
            archive: None,
            files,
            entries,
            password: None,
        })
    }

    /// 条目清单。
    pub fn entries(&self) -> &[ContentEntry] {
        &self.entries
    }

    /// 读出一个条目的全部字节。
    pub fn read(&mut self, index: usize) -> Option<Vec<u8>> {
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
    /// 逐条 copy_to 对压缩包就是「一个条目起一个 7-Zip 进程」—— 几百个条目的包会慢到
    /// 不可接受，所以整包落盘走这一条。返回 false 表示来源是目录，没有整体解压这回事。
    pub fn unpack_all(&mut self, destination: &Path, strip: usize) -> Result<bool> {
        self.unpack_all_with_progress(destination, strip, &mut |_| {})
    }

    /// 同 [`Self::unpack_all`]，但把 7-Zip 的进度（0–100）透传给调用方。
    pub fn unpack_all_with_progress(
        &mut self,
        destination: &Path,
        strip: usize,
        progress: &mut dyn FnMut(u8),
    ) -> Result<bool> {
        let Some(archive) = &self.archive else {
            return Ok(false);
        };

        // 7-Zip 不认「剥掉前缀」，所以先整包解到暂存目录，再按内容根搬过去。
        let temp = archive::TempDir::new("unpack")?;
        archive::extract_with_progress(archive, temp.path(), self.password.as_deref(), progress)?;
        copy_stripped(temp.path(), destination, strip)?;
        Ok(true)
    }
}

/// 把 source 下的内容按 strip 段前缀搬到 destination。
///
/// 常见形态（包只多套一层目录）走**整目录搬**：一万多个文件逐个 rename 在 Windows 上
/// 要几分钟（每个文件都要过一次安全校验），而目录搬只要几次 rename。
fn copy_stripped(source: &Path, destination: &Path, strip: usize) -> Result<()> {
    if let Some(root) = stripped_root(source, strip) {
        for item in std::fs::read_dir(&root)?.flatten() {
            let name = item.file_name();
            let target = crate::safety::ensure_within(destination, &destination.join(&name))?;
            crate::platform::move_path(&item.path(), &target)?;
        }
        return Ok(());
    }

    // 兜底：内容根不是唯一一条目录链（同一层有多个条目）时只能按条目逐个搬。
    let mut collected = Vec::new();
    collect_dir(source, source, &mut collected)?;

    for (name, path) in collected {
        if path.as_os_str().is_empty() {
            continue;
        }
        let parts: Vec<&str> = name.split('/').collect();
        if parts.len() <= strip {
            continue;
        }
        let relative = parts[strip..].join("/");
        let target = crate::safety::ensure_within(destination, &destination.join(relative))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::platform::move_path(&path, &target)?;
    }

    Ok(())
}

/// 顺着 strip 层唯一目录往下走；某一层不是一个目录、或有多个条目时返回 None。
fn stripped_root(source: &Path, strip: usize) -> Option<PathBuf> {
    let mut current = source.to_path_buf();
    for _ in 0..strip {
        let mut entries = std::fs::read_dir(&current).ok()?.flatten();
        let first = entries.next()?;
        if entries.next().is_some() || !first.path().is_dir() {
            return None;
        }
        current = first.path();
    }
    Some(current)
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

        if path.is_dir() {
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
