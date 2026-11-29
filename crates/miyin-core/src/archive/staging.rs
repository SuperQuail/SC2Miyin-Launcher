//! 打压缩包：先把要写的东西铺进暂存目录，最后交给 7-Zip 压一次。
//!
//! 为什么不再用 zip crate 直接流式写：读已经只走 7-Zip（见上层模块），
//! 写再留一条独立实现，就等于要同时维护两套编码与压缩行为。
//! 代价是打包期间要多占一份磁盘 —— 导出本来就是用户主动发起、能等的事。

use std::path::{Path, PathBuf};

use crate::error::Result;

use super::{TempDir, is_safe_name};

/// 一个待打包的目录。
pub struct Staging {
    temp: TempDir,
}

impl Staging {
    /// 开一个空的暂存目录（在 MIYIN_TEMP 下，随对象一起删掉）。
    pub fn new() -> Result<Self> {
        Ok(Self {
            temp: TempDir::new("pack")?,
        })
    }

    /// 暂存目录的路径。
    pub fn path(&self) -> &Path {
        self.temp.path()
    }

    /// 写一个文本文件（自动建父目录）。
    pub fn write_text(&self, name: &str, content: &str) -> Result<()> {
        let target = self.target(name)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, content.as_bytes())?;
        Ok(())
    }

    /// 放一个空目录（空目录也要能进包）。
    pub fn add_dir(&self, name: &str) -> Result<()> {
        std::fs::create_dir_all(self.target(name)?)?;
        Ok(())
    }

    /// 放一个文件或一棵目录树；返回写进去的文件数。
    pub fn add_path(&self, source: &Path, name: &str) -> Result<usize> {
        if source.is_dir() {
            return self.add_tree(source, name);
        }
        let target = self.target(name)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(source, target)?;
        Ok(1)
    }

    /// 把一棵目录树按内部结构放进 name 下；返回文件数。
    fn add_tree(&self, root: &Path, prefix: &str) -> Result<usize> {
        let mut files = 0;
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(std::result::Result::ok)
        {
            let Ok(relative) = entry.path().strip_prefix(root) else {
                continue;
            };
            if relative.as_os_str().is_empty() {
                continue;
            }
            let name = format!("{prefix}/{}", relative.to_string_lossy().replace('\\', "/"));

            if entry.file_type().is_dir() {
                self.add_dir(&name)?;
                continue;
            }
            let target = self.target(&name)?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), target)?;
            files += 1;
        }
        Ok(files)
    }

    /// 压成 target（已存在就覆盖）。目标文件不存在时 7-Zip 才算成功，所以这里兜一道。
    pub fn pack(self, target: &Path) -> Result<()> {
        super::create_zip(self.temp.path(), target)
    }

    /// 包内路径 -> 暂存目录里的真实路径（越界一律拒绝）。
    fn target(&self, name: &str) -> Result<PathBuf> {
        let relative = name.replace('\\', "/");
        if !is_safe_name(&relative) {
            return Err(crate::error::Error::PackageRejected(format!(
                "包内路径不合法：{name}"
            )));
        }
        Ok(self
            .temp
            .path()
            .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_texts_dirs_and_trees() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("tree");
        std::fs::create_dir_all(source.join("sub")).expect("mkdir");
        std::fs::write(source.join("sub/a.txt"), b"a").expect("write");

        let staging = Staging::new().expect("staging");
        staging.write_text("metadata.txt", "title=x").expect("text");
        staging.add_dir("Maps/Campaign").expect("dir");
        let files = staging.add_path(&source, "Miyin/tree").expect("tree");
        assert_eq!(files, 1);
        assert!(staging.path().join("Miyin/tree/sub/a.txt").is_file());
        assert!(staging.path().join("Maps/Campaign").is_dir());
    }

    #[test]
    fn refuses_escaping_names() {
        let staging = Staging::new().expect("staging");
        assert!(staging.write_text("../evil.txt", "x").is_err());
        assert!(staging.add_dir("C:/windows").is_err());
    }
}
