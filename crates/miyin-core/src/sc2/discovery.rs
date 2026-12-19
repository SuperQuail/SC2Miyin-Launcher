//! 星际争霸 II 安装的发现、校验与路径推导。
//!
//! 发现顺序：Windows 注册表 / macOS Applications 目录 →（失败则）由用户手动指定。
//! 校验标记按平台而定：Windows 看根目录下的 `StarCraft II.exe`，
//! macOS 看 `StarCraft II.app` 包与 `.build.info` 是否同时存在（见 `macos` 模块）。
//!
//! 本模块刻意规避了旧实现（星际枢纽）中几处已知的脆弱假设：
//!
//! 1. **不假设 `Maps` / `Mods` 存在**——它们只在用户首次使用自制内容后才出现，
//!    因此这里只推导路径，「按需创建」交给 ensure_dir。
//! 2. **不硬编码版本号**——版本一律从 `.build.info` 读取，版本目录由 `Versions/Base*` 扫描得到。
//! 3. 注册表同时尝试 32 位与 64 位视图，避免因安装方式不同而找不到游戏。

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::build_info::BuildInfo;
use crate::error::{Error, Result};

/// 判定目录是否为有效安装的标记文件。
pub const MARKER: &str = "StarCraft II.exe";

/// 安装信息的来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverySource {
    /// 由 Windows 注册表 / macOS Applications 目录发现。
    Registry,
    /// 由用户在设置中手动指定。
    Manual,
    /// 由 macOS Applications 目录扫描发现。
    Applications,
}

/// 游戏目录 `Mods/` 里的一个模组。
#[derive(Debug, Clone, Serialize)]
pub struct GameModEntry {
    /// 显示名（文件名去掉 .SC2Mod 后缀）。
    pub display: String,
    /// 实际的文件 / 目录名。
    pub name: String,
    /// 是解开后的目录树（而不是单个文件）。
    pub expanded: bool,
    pub size_bytes: u64,
}

/// 递归量一个目录的体积。
pub(crate) fn directory_size(root: &Path) -> u64 {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

/// 一份可用的星际争霸 II 安装。
#[derive(Debug, Clone, Serialize)]
pub struct Installation {
    /// 安装根目录（已解析为绝对路径）。
    pub root: PathBuf,
    /// 该安装是如何被找到的。
    pub source: DiscoverySource,
    /// 完整版本号，如 `5.0.16.97579`。
    pub version: Option<String>,
    /// 构建号，如 `97579`。
    pub build: Option<u32>,
    /// 安装分支，如 `cn`。
    pub branch: Option<String>,

    /// 根目录下的启动器 `StarCraft II.exe`。
    pub executable: PathBuf,
    /// `Support64/SC2Switcher_x64.exe`（版本切换器，建议的启动入口）。
    pub switcher: Option<PathBuf>,
    /// `Support64/SC2Editor_x64.exe`（地图编辑器）。
    pub editor: Option<PathBuf>,

    /// `Versions`（每个构建号一个 `Base<build>` 目录）。
    pub versions_root: PathBuf,
    /// `Maps`。
    pub maps_root: PathBuf,
    /// `Mods`。
    pub mods_root: PathBuf,
    /// `Interfaces`（界面 Mod）。
    pub interfaces_root: PathBuf,
    /// `Maps/CustomCampaigns`（CCM 自制战役根目录）。
    pub custom_campaigns_root: PathBuf,
    /// `Maps/Campaign`（官方战役地图）。
    pub campaign_maps_root: PathBuf,

    /// 用户文档目录下的 `StarCraft II`。
    pub documents_root: Option<PathBuf>,
    /// 文档目录下的 `Maps`。
    pub user_maps_root: Option<PathBuf>,
    /// 文档目录下的 `Banks`（战役存档，可能不存在）。
    pub banks_root: Option<PathBuf>,
    /// 文档目录下的 `ArcadeBanks`（大厅存档，可能不存在）。
    pub arcade_banks_root: Option<PathBuf>,
}

impl Installation {
    /// 校验目录是否为有效的游戏安装。
    pub fn validate(root: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        if super::macos::is_install_root(root) {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        return Err(Error::InvalidInstallation {
            path: root.to_path_buf(),
            marker: super::macos::MARKER_APP,
        });

        #[cfg(not(target_os = "macos"))]
        if root.join(MARKER).is_file() {
            Ok(())
        } else {
            Err(Error::InvalidInstallation {
                path: root.to_path_buf(),
                marker: MARKER,
            })
        }
    }

    /// 从已知根目录构造安装信息（用于「手动指定游戏目录」）。
    pub fn from_root(root: impl AsRef<Path>, source: DiscoverySource) -> Result<Self> {
        let root = crate::safety::resolve(root.as_ref())?;
        Self::validate(&root)?;
        Ok(Self::build(root, source))
    }

    /// 自动发现安装：先查注册表 / Applications 目录，失败即报 `InstallationNotFound`。
    pub fn discover() -> Result<Self> {
        if let Some(root) = registry_install_location()? {
            if let Ok(installation) = Self::from_root(&root, auto_discovery_source()) {
                return Ok(installation);
            }
        }
        Err(Error::InstallationNotFound)
    }

    /// 组装各推导路径。
    fn build(root: PathBuf, source: DiscoverySource) -> Self {
        let maps_root = root.join("Maps");
        #[cfg(windows)]
        let (executable, switcher, editor, documents_root) = {
            let support64 = root.join("Support64");
            (
                root.join(MARKER),
                existing(support64.join("SC2Switcher_x64.exe")),
                existing(support64.join("SC2Editor_x64.exe")),
                dirs::document_dir().map(|documents| documents.join("StarCraft II")),
            )
        };
        #[cfg(target_os = "macos")]
        let (executable, switcher, editor, documents_root) = super::macos::layout(&root);
        // 其余平台（如 Linux CI）沿用 Windows 语义，保证测试可跑
        #[cfg(not(any(windows, target_os = "macos")))]
        let (executable, switcher, editor, documents_root) = {
            let support64 = root.join("Support64");
            (
                root.join(MARKER),
                existing(support64.join("SC2Switcher_x64.exe")),
                existing(support64.join("SC2Editor_x64.exe")),
                dirs::document_dir().map(|documents| documents.join("StarCraft II")),
            )
        };

        let build_info = BuildInfo::read(&root.join(".build.info")).ok();

        Self {
            version: build_info
                .as_ref()
                .and_then(|info| info.version().map(str::to_string)),
            build: build_info.as_ref().and_then(BuildInfo::build_number),
            branch: build_info
                .as_ref()
                .and_then(|info| info.branch().map(str::to_string)),

            executable,
            switcher,
            editor,

            versions_root: root.join("Versions"),
            mods_root: root.join("Mods"),
            interfaces_root: root.join("Interfaces"),
            custom_campaigns_root: maps_root.join("CustomCampaigns"),
            campaign_maps_root: maps_root.join("Campaign"),
            maps_root,
            user_maps_root: documents_root.as_ref().map(|dir| dir.join("Maps")),
            banks_root: documents_root.as_ref().map(|dir| dir.join("Banks")),
            arcade_banks_root: documents_root.as_ref().map(|dir| dir.join("ArcadeBanks")),
            documents_root,
            root,
            source,
        }
    }

    /// 真正执行游戏的客户端，即 `Versions/Base<build>/SC2_x64.exe`。
    ///
    /// 优先匹配与当前构建号一致的目录，找不到时退回编号最大的那个。
    pub fn client_executable(&self) -> Option<PathBuf> {
        let version_dir = self.version_dir()?;
        #[cfg(target_os = "macos")]
        let candidates = {
            let mut names = Vec::new();
            for app in ["SC2.app", "StarCraft II.app"] {
                names.push(
                    version_dir
                        .join(app)
                        .join("Contents")
                        .join("MacOS")
                        .join("SC2"),
                );
            }
            names.push(version_dir.join("SC2_x64.exe"));
            names
        };
        #[cfg(not(target_os = "macos"))]
        let candidates: Vec<PathBuf> = ["SC2_x64.exe", "SC2.exe"]
            .iter()
            .map(|name| version_dir.join(name))
            .collect();
        candidates.into_iter().find(|candidate| candidate.is_file())
    }

    /// 定位 `Versions/Base<build>` 目录。
    pub fn version_dir(&self) -> Option<PathBuf> {
        let entries = std::fs::read_dir(&self.versions_root).ok()?;
        let mut newest: Option<(u32, PathBuf)> = None;

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(number) = name
                .strip_prefix("Base")
                .and_then(|rest| rest.parse::<u32>().ok())
            else {
                continue;
            };

            // 构建号一致则直接命中
            if self.build == Some(number) {
                return Some(path);
            }
            if newest.as_ref().is_none_or(|(best, _)| number > *best) {
                newest = Some((number, path));
            }
        }

        newest.map(|(_, path)| path)
    }

    /// 推荐给用户的启动入口：优先版本切换器，退回根启动器。
    pub fn preferred_launcher(&self) -> &Path {
        match &self.switcher {
            Some(switcher) => switcher.as_path(),
            None => self.executable.as_path(),
        }
    }

    /// 允许写入的根目录白名单（见 `AGENTS.md` 10.5 节）。
    pub fn allowed_roots(&self) -> Vec<&Path> {
        let mut roots = vec![
            self.root.as_path(),
            self.maps_root.as_path(),
            self.mods_root.as_path(),
            self.interfaces_root.as_path(),
        ];
        if let Some(documents) = &self.documents_root {
            roots.push(documents.as_path());
        }
        roots
    }

    /// 按需创建目录，并校验其位于白名单内。
    pub fn ensure_dir(&self, dir: &Path) -> Result<PathBuf> {
        let resolved = crate::safety::ensure_within_any(self.allowed_roots(), dir)?;
        std::fs::create_dir_all(&resolved)?;
        Ok(resolved)
    }

    /// 按需创建自制战役根目录 `Maps/CustomCampaigns`。
    pub fn ensure_custom_campaigns_dir(&self) -> Result<PathBuf> {
        self.ensure_dir(&self.custom_campaigns_root)
    }

    /// 扫一遍游戏目录的 `Mods/`，列出里面已经放着的模组。
    ///
    /// 给「模组管理」用：让用户看见游戏目录里**实际**有什么 ——
    /// 包括我们自己铺进去的，也包括他手动放的、别的工具留下的。
    pub fn game_mods(&self) -> Vec<GameModEntry> {
        let mut rows = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.mods_root) else {
            return rows;
        };

        for entry in entries.filter_map(std::result::Result::ok) {
            let path = entry.path();
            let Some(name) = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
            else {
                continue;
            };
            // 只认 .SC2Mod：文件形态或解开后的目录树都算
            if !name.to_ascii_lowercase().ends_with(".sc2mod") {
                continue;
            }

            let meta = entry.metadata().ok();
            let expanded = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
            let size_bytes = match (&meta, expanded) {
                (Some(m), false) => m.len(),
                (_, true) => directory_size(&path),
                _ => 0,
            };

            rows.push(GameModEntry {
                display: name
                    .rsplit_once('.')
                    .map(|(stem, _)| stem.to_string())
                    .unwrap_or_else(|| name.clone()),
                name,
                expanded,
                size_bytes,
            });
        }

        rows.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
        rows
    }
}

/// 仅当路径存在时返回 `Some`。
#[cfg(not(target_os = "macos"))]
fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

/// 从注册表读取安装位置。
///
/// 同时尝试 `WOW6432Node`（32 位视图）与 64 位视图：不同渠道安装的游戏
/// 可能只写到其中之一。
#[cfg(windows)]
fn registry_install_location() -> Result<Option<PathBuf>> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    const KEYS: [&str; 2] = [
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\StarCraft II",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\StarCraft II",
    ];

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    for key in KEYS {
        let Ok(subkey) = hklm.open_subkey(key) else {
            continue;
        };
        for value_name in ["InstallLocation", "InstallPath"] {
            if let Ok(location) = subkey.get_value::<String, _>(value_name) {
                let trimmed = location.trim();
                if !trimmed.is_empty() {
                    return Ok(Some(PathBuf::from(trimmed)));
                }
            }
        }
    }

    Ok(None)
}

/// 非 Windows 平台暂不支持自动发现。
#[cfg(not(any(windows, target_os = "macos")))]
fn registry_install_location() -> Result<Option<PathBuf>> {
    Ok(None)
}

/// macOS：扫描 Applications 目录里的候选安装根。
#[cfg(target_os = "macos")]
fn registry_install_location() -> Result<Option<PathBuf>> {
    Ok(super::macos::candidate_roots()
        .into_iter()
        .find(|root| super::macos::is_install_root(root)))
}

/// 自动发现成功时标注的来源。
#[cfg(windows)]
fn auto_discovery_source() -> DiscoverySource {
    DiscoverySource::Registry
}

#[cfg(target_os = "macos")]
fn auto_discovery_source() -> DiscoverySource {
    DiscoverySource::Applications
}

#[cfg(not(any(windows, target_os = "macos")))]
fn auto_discovery_source() -> DiscoverySource {
    DiscoverySource::Registry
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_BUILD_INFO: &str = "Branch!STRING:0|Active!DEC:1|Version!STRING:0\n\
us|0|1.0.0.1\n\
cn|1|5.0.16.97579\n";

    /// 造一个「长得像」的安装目录。
    fn fake_install() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        super::super::test_support::write_install_markers(root);
        std::fs::write(root.join(".build.info"), SAMPLE_BUILD_INFO).expect("build info");
        std::fs::create_dir_all(root.join("Support64")).expect("support64");
        std::fs::write(root.join("Support64").join("SC2Switcher_x64.exe"), b"stub")
            .expect("switcher");

        let version_dir = root.join("Versions").join("Base97579");
        std::fs::create_dir_all(&version_dir).expect("versions");
        std::fs::write(version_dir.join("SC2_x64.exe"), b"stub").expect("client");

        dir
    }

    #[test]
    fn rejects_directory_without_marker() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = Installation::from_root(dir.path(), DiscoverySource::Manual)
            .expect_err("缺少安装标记必须被拒绝");
        assert!(matches!(err, Error::InvalidInstallation { .. }));
    }

    #[test]
    fn accepts_valid_looking_install_and_derives_paths() {
        let dir = fake_install();
        let installation =
            Installation::from_root(dir.path(), DiscoverySource::Manual).expect("应通过校验");

        // 关键：版本来自 .build.info，而不是硬编码
        assert_eq!(installation.version.as_deref(), Some("5.0.16.97579"));
        assert_eq!(installation.build, Some(97579));
        assert_eq!(installation.branch.as_deref(), Some("cn"));

        assert!(
            installation
                .custom_campaigns_root
                .ends_with("CustomCampaigns")
        );
        assert!(installation.maps_root.ends_with("Maps"));
        assert_eq!(installation.source, DiscoverySource::Manual);
    }

    #[test]
    fn locates_client_executable_in_matching_version_dir() {
        let dir = fake_install();
        let installation =
            Installation::from_root(dir.path(), DiscoverySource::Manual).expect("应通过校验");

        let client = installation.client_executable().expect("应找到客户端");
        assert!(client.ends_with("Base97579/SC2_x64.exe"));
        // macOS 的假安装没有 Support/SC2Switcher.app，应退回 .app 包
        if cfg!(target_os = "macos") {
            assert_eq!(installation.preferred_launcher(), installation.executable);
        } else {
            assert_eq!(
                installation.preferred_launcher(),
                installation.switcher.as_deref().expect("switcher")
            );
        }
    }

    /// macOS：客户端应在 `Versions/Base<build>/SC2.app/Contents/MacOS/SC2`。
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_client_executable_prefers_app_bundle() {
        let dir = fake_install();
        let installation =
            Installation::from_root(dir.path(), DiscoverySource::Manual).expect("应通过校验");

        let version_dir = installation.version_dir().expect("版本目录");
        let bundle = version_dir.join("SC2.app").join("Contents").join("MacOS");
        std::fs::create_dir_all(&bundle).expect("bundle");
        std::fs::write(bundle.join("SC2"), b"stub").expect("client");

        let client = installation.client_executable().expect("应找到客户端");
        assert!(client.ends_with("SC2.app/Contents/MacOS/SC2"), "{client:?}");
    }

    #[test]
    fn creates_custom_campaigns_dir_on_demand() {
        let dir = fake_install();
        let installation =
            Installation::from_root(dir.path(), DiscoverySource::Manual).expect("应通过校验");

        // 全新安装的游戏没有 Maps/CustomCampaigns，必须能按需创建
        assert!(!installation.custom_campaigns_root.exists());
        let created = installation
            .ensure_custom_campaigns_dir()
            .expect("应能创建目录");
        assert!(created.is_dir());
    }
}
