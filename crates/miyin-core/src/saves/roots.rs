//! 真实的存档根：`Accounts/<账号>/<地域>/Banks` 可能有好几个，**整体一起切**。
//!
//! 本机核实（2026-10，Windows）：游戏读的是
//! `Documents/StarCraft II/Accounts/<账号>/<地域>/Banks`；
//! `Documents/StarCraft II/Banks` 一般存在但是空的、游戏根本不读 —— 只切那一个目录等于空转。
//! macOS 上用户根是 `~/Library/Application Support/Blizzard/StarCraft II`
//! （不存在时退回 `~/Documents/StarCraft II`，见 docs/macos-port.md §1），
//! 层级与 Windows 相同，本模块按传入的根推导、不关心平台。
//!
//! 同一台机器上可能有好几个账号 / 地域，**同一个战役组覆盖所有账号的进度**（不按账号拆组）：
//! 组里按 `Accounts/<账号>/<地域>/Banks/…` 的层级存，切回时按层级原样铺回去。

use std::path::{Path, PathBuf};

use super::transaction::{entry_metadata, metadata};
use crate::error::{Error, Result};

/// 一个存档文件：相对 `documents` 的路径（`/` 分隔，组里就按它存）、绝对路径、字节数。
pub(super) type FileRef = (String, PathBuf, u64);

/// 只在一次操作内复用。尚未生成 Banks 的地域仍可能有游戏存档或待还原的进度。
#[derive(Default, PartialEq, Eq)]
pub(super) struct BankLayout {
    pub regions: Vec<PathBuf>,
    pub banks: Vec<PathBuf>,
}

/// 一台机器上的全部真实存档根，外加它们的共同上级 `documents`
/// （`Documents/StarCraft II`，组里的相对路径都相对它）。
#[derive(Debug, Clone)]
pub struct SavesRoots {
    documents: PathBuf,
    banks: Vec<PathBuf>,
}

fn accounts_missing(documents: &Path) -> bool {
    documents
        .join("Accounts")
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

impl SavesRoots {
    /// 老位置：只有 `documents/Banks` 一个目录。组里存的是**相对这个目录**的平铺路径
    /// （旧 API / 单元测试用；既有的组也是这个形状）。
    pub fn single(banks: &Path) -> Self {
        Self {
            documents: banks.to_path_buf(),
            banks: vec![banks.to_path_buf()],
        }
    }

    /// 从用户文档目录（`…/StarCraft II`）扫出所有真实存档根。
    ///
    /// `Accounts/<账号>/<地域>/Banks` **存在的都算**；只有完全没有 `Accounts` 结构
    /// （老机器 / 单元测试）才退回 `<documents>/Banks`。
    ///
    /// 退回的旧目录用 [`SavesRoots::single`]（组里存平铺文件名）—— 和
    /// [`SavesRoots::from_banks`] 落到同一个形状，两个入口写进同一个组的格式才一致。
    ///
    /// `Accounts` 在、但一个 `Banks` 都不存在（还没玩过）时返回空集合 ——
    /// 那是「没地方可动」，不是「退回旧目录」。
    pub fn discover(documents: &Path) -> Self {
        if accounts_missing(documents) {
            return Self::single(&documents.join("Banks"));
        }
        let mut roots = Self {
            documents: documents.to_owned(),
            banks: Vec::new(),
        };
        roots.banks = roots.layout().unwrap_or_default().banks;
        roots
    }

    // 读界面容许目录暂不可用，写盘前必须完整枚举，不能把权限错误当成空账号。
    fn regions(&self) -> Result<Vec<PathBuf>> {
        if self
            .banks
            .first()
            .is_some_and(|path| path == &self.documents)
        {
            return Ok(Vec::new());
        }
        let accounts = self.documents.join("Accounts");
        metadata(&self.documents)?;
        if !metadata(&accounts)?.is_some_and(|meta| meta.is_dir()) {
            return Err(Error::PackageRejected(
                "账号目录不可用，请检查存档路径和访问权限。".into(),
            ));
        }
        let mut regions = Vec::new();
        for item in walkdir::WalkDir::new(accounts)
            .follow_root_links(false)
            .max_depth(2)
        {
            let entry = item.map_err(std::io::Error::from)?;
            let meta = entry_metadata(&entry)?;
            if entry.depth() == 2 && meta.is_dir() {
                regions.push(entry.into_path());
            }
        }
        regions.sort();
        Ok(regions)
    }

    pub(super) fn layout(&self) -> Result<BankLayout> {
        if self
            .banks
            .first()
            .is_some_and(|path| path == &self.documents)
        {
            if self
                .documents
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Banks"))
                && let Some(parent) = self.documents.parent()
            {
                metadata(parent)?;
                if !accounts_missing(parent) {
                    return Err(Error::PackageRejected(
                        "账号目录已变化，请重新读取存档。".into(),
                    ));
                }
            }
            return Ok(BankLayout {
                regions: Vec::new(),
                banks: self.banks.clone(),
            });
        }
        let regions = self.regions()?;
        let mut banks = Vec::new();
        for region in &regions {
            let dir = region.join("Banks");
            if metadata(&dir)?.is_some() {
                banks.push(dir);
            }
        }
        Ok(BankLayout { regions, banks })
    }

    pub(super) fn verify_layout(&self, layout: &BankLayout) -> Result<()> {
        if self.layout()? != *layout {
            return Err(Error::PackageRejected(
                "账号或 Banks 目录已变化，已停止切换".into(),
            ));
        }
        Ok(())
    }

    /// 调用方手上只有老的 `Banks` 路径时用：旁边有 `Accounts/` 就按真实的多根来。
    ///
    /// 旧 API（`snapshot` / `backup` / `switch` …）都走它 —— 包括不能改的
    /// `commands::campaign`，它传的正是 `installation.banks_root`。
    /// 老的平铺组 / 测试目录（旁边没有 `Accounts`）仍是单目录模式，行为不变。
    pub fn from_banks(banks: &Path) -> Self {
        match banks.parent() {
            Some(parent) if !accounts_missing(parent) => Self::discover(parent),
            _ => Self::single(banks),
        }
    }

    /// 组里的相对路径以它为基准。
    pub fn documents(&self) -> &Path {
        &self.documents
    }

    /// 所有真实 `Banks` 目录（可能一个都不存在：还没玩过）。
    pub fn banks(&self) -> &[PathBuf] {
        &self.banks
    }

    /// 一个根都没有 —— 这台机器上还没有可看 / 可切的地方。
    pub fn is_empty(&self) -> bool {
        self.banks.is_empty()
    }

    /// 所有根下现有的文件；`missing` = 连一个根目录都不存在（不是「空」）。
    ///
    /// 目录不存在不算错误（第一次玩之前它就是不存在的）。
    pub(super) fn files(&self) -> Result<(bool, Vec<FileRef>)> {
        self.files_in(&self.layout()?.banks)
    }

    pub(super) fn files_in(&self, dirs: &[PathBuf]) -> Result<(bool, Vec<FileRef>)> {
        let mut out: Vec<FileRef> = Vec::new();
        let mut found = false;
        for root in dirs {
            let Some(meta) = metadata(root)? else {
                continue;
            };
            if !meta.is_dir() {
                return Err(Error::PackageRejected(format!(
                    "不是存档目录：{}",
                    root.display()
                )));
            }
            found = true;
            let prefix = self.prefix_of(root);
            for entry in walkdir::WalkDir::new(root)
                .follow_root_links(false)
                .into_iter()
                .map(|item| item.map_err(std::io::Error::from))
            {
                let entry = entry?;
                let meta = entry_metadata(&entry)?;
                if !meta.is_file() {
                    continue;
                }
                let inside = entry
                    .path()
                    .strip_prefix(root)
                    .map_err(|_| Error::PackageRejected("路径越界".to_string()))?
                    .to_str()
                    .ok_or_else(|| Error::PackageRejected("无法识别存档文件名".into()))?
                    .replace('\\', "/");
                let rel = if prefix.is_empty() {
                    inside
                } else {
                    format!("{prefix}/{inside}")
                };
                out.push((rel, entry.into_path(), meta.len()));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok((!found, out))
    }

    /// 一个根相对 `documents` 的层级（`Accounts/A/CN/Banks`）；单目录模式是空串。
    pub(super) fn prefix_of(&self, root: &Path) -> String {
        root.strip_prefix(&self.documents)
            .map(|rest| rest.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    }
}
