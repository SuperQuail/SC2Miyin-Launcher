//! 「收编」：把已位于游戏目录中的自制战役收入库（AGENTS.md §12.2）。
//!
//! 该流程面向**先玩后整理**的用户：战役由他人提供的压缩包解开，直接放进
//! `Maps/CustomCampaigns` 即可游玩 —— 玩过一段时间后才想用启动器管理。
//!
//! 此处**只负责查看**：列出游戏目录里有什么、多大。导入本身走 `library::import`
//! （它认得目录形态的包，见 `campaign::contents`），
//! 因此收编与从压缩包导入是**同一条路径**，不产生第二套逻辑。
//!
//! 收编**不删原目录** —— 用户自行放置的文件夹须由其本人确认后才能删除。

use std::path::Path;

use serde::Serialize;

use crate::error::Result;
use crate::sc2::Installation;

/// 游戏目录里已经装着的一个自制战役。
#[derive(Debug, Clone, Serialize)]
pub struct InstalledCampaign {
    /// 绝对路径 —— 导入时直接拿它当包路径。
    pub dir: String,
    /// 目录名（界面先按它显示；正式名称在 inspect 之后确定）。
    pub name: String,
    pub bytes: u64,
    pub files: usize,
}

/// 扫 `<游戏>/Maps/CustomCampaigns/*`。目录不存在就返回空 —— 不是错误。
pub fn installed_campaigns(installation: &Installation) -> Result<Vec<InstalledCampaign>> {
    let root = installation.maps_root.join("CustomCampaigns");
    if !root.is_dir() {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let (bytes, files) = measure(&entry.path(), 0);
        out.push(InstalledCampaign {
            dir: entry.path().to_string_lossy().into_owned(),
            name: entry.file_name().to_string_lossy().into_owned(),
            bytes,
            files,
        });
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// 计算一个目录的体积与文件数。**限制深度** —— 战役目录层级有限，
/// 无限递归遇到符号链接会形成环路。
fn measure(dir: &Path, depth: usize) -> (u64, usize) {
    if depth > 6 {
        return (0, 0);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };

    let mut bytes = 0;
    let mut files = 0;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            let (inner_bytes, inner_files) = measure(&entry.path(), depth + 1);
            bytes += inner_bytes;
            files += inner_files;
        } else if kind.is_file() {
            bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            files += 1;
        }
    }
    (bytes, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_directories_under_custom_campaigns() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        crate::sc2::test_support::write_install_markers(root);
        let installation =
            Installation::from_root(root, crate::sc2::DiscoverySource::Manual).expect("安装");

        // 没有 CustomCampaigns 时是空，不是错误
        assert!(installed_campaigns(&installation).expect("扫").is_empty());

        let custom = installation.maps_root.join("CustomCampaigns");
        std::fs::create_dir_all(custom.join("复刻战役")).expect("建目录");
        std::fs::write(custom.join("复刻战役").join("a.SC2Map"), b"12345").expect("写");
        std::fs::create_dir_all(custom.join("另一个战役")).expect("建目录");
        // 根下的散文件不算一个"战役"
        std::fs::write(custom.join("说明.txt"), b"x").expect("写");

        let list = installed_campaigns(&installation).expect("扫");
        assert_eq!(list.len(), 2, "只数目录");
        assert_eq!(list[0].name, "另一个战役");
        let one = list
            .iter()
            .find(|item| item.name == "复刻战役")
            .expect("有它");
        assert_eq!(one.files, 1);
        assert_eq!(one.bytes, 5);
    }
}
