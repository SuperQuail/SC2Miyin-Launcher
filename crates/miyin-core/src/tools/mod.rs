//! **可选外部工具**的管理：目前是 SC2Diff。
//!
//! SC2Diff 是另一套东西：对 `.SC2Map` / `.SC2Mod`（本质是 MPQ 归档）做**语义 diff**
//! 与 git 形状的版本控制，是「模组只存差异」方案的后端。它不是启动器的必需件 ——
//! 用户不装也能正常用，只是少了 diff 能力。所以：
//!
//! - **可选**：装不装、装哪个版本都由用户定
//! - **默认静默安装**：不去弹浏览器、不去让用户手动解压，点了就装好
//! - **用 Rust 版的 release 附件**（`sc2diff.exe`，单文件无运行时依赖），
//!   不用源码包 —— 用户机器上不该被迫装工具链
//!
//! 安装位置：`<data>/tools/<id>/`；安装包中转在 `<data>/temp/tools/`。

use std::path::{Path, PathBuf};

use serde::Serialize;

pub mod sc2diff;

use crate::error::{Error, Result};
use crate::library::DataPaths;
use crate::safety;
use crate::update::Reporter;
use crate::update::check;
use crate::update::net::NetworkSettings;

/// 一个可选工具的定义。
#[derive(Debug, Clone, Copy)]
pub struct ToolSpec {
    /// 内部标识，同时是目录名。
    pub id: &'static str,
    /// 显示名。
    pub name: &'static str,
    /// GitHub 仓库（`owner/repo`）。
    pub repo: &'static str,
    /// 从 Release 附件里挑哪个文件。
    pub asset: &'static str,
    /// 一句话说明。
    pub about: &'static str,
    /// 装好之后可执行文件叫什么。
    pub binary: &'static str,
}

/// SC2Diff：地图 / 模组的语义 diff 与版本控制。
pub const SC2DIFF: ToolSpec = ToolSpec {
    id: "sc2diff",
    name: "SC2Diff",
    repo: "SuperQuail/SC2Diff",
    asset: "sc2diff.exe",
    about: "对地图和模组做语义 diff 与版本控制，模组「只存差异」靠它",
    binary: "sc2diff.exe",
};

/// 当前管理的工具。
pub const ALL: [ToolSpec; 1] = [SC2DIFF];

/// 一个工具的安装状态。
#[derive(Debug, Clone, Serialize)]
pub struct ToolStatus {
    pub id: String,
    pub name: String,
    pub about: String,
    pub repo: String,
    /// 装没装。
    pub installed: bool,
    /// 当前平台是否支持这个工具（macOS 上的 Windows 专用工具为 false）。
    pub supported: bool,
    /// 不支持时的原因（`supported == false` 时给出）。
    pub unsupported_reason: Option<String>,
    /// 装的是哪个版本（对外写法）。
    pub version: Option<String>,
    /// 可执行文件的位置。
    pub path: Option<String>,
    pub size_bytes: u64,
    /// 自动安装曾失败（启动时不再重试，可在设置中手动安装）。
    pub auto_failed: bool,
    /// 上次自动安装失败的原因。
    pub auto_error: Option<String>,
}

/// Release 里的一个可装版本。
#[derive(Debug, Clone, Serialize)]
pub struct ToolRelease {
    pub version: String,
    pub tag: String,
    pub published_at: String,
    pub prerelease: bool,
    /// 附件的下载地址。
    pub download_url: String,
    pub size: u64,
    /// 是否提供了所需的附件。
    pub has_asset: bool,
    // 仅后端使用。保留 GitHub 返回的 SHA-256 与备用下载地址。
    #[serde(skip)]
    asset: Option<check::ReleaseAsset>,
}

/// 自动安装失败后不再重试的标记。
///
/// 约定（用户设定）：启动时自动检查，未安装则静默安装；**安装失败则提示该部分功能
/// 不可用，之后启动不再尝试** —— 避免每次启动都等待网络并弹出错误提示。
/// 用户想再试，到设置里手动安装一次即可（该路径会清除这个标记）。
fn skip_file(data: &Path, spec: &ToolSpec) -> PathBuf {
    tool_dir(data, spec).join("auto-install-failed.txt")
}

/// 自动安装的结果。
#[derive(Debug, Clone, Serialize)]
pub struct ToolEnsure {
    pub id: String,
    pub name: String,
    /// 当前是否可用。
    pub ready: bool,
    /// 本次操作执行了什么。
    pub action: ToolEnsureAction,
    /// 失败原因。
    pub error: Option<String>,
    /// 界面该怎么跟用户说；没问题时是 `None`，不该打扰用户。
    pub message: Option<String>,
}

/// `ensure` 本次操作执行了什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolEnsureAction {
    /// 本来就装好了，未做任何操作。
    AlreadyInstalled,
    /// 自动安装曾失败，按约定不再重试。
    Skipped,
    /// 本次安装成功。
    Installed,
    /// 本次未安装成功 —— 已记录，之后不再自动重试。
    Failed,
}

/// 启动时调用：未安装则**静默安装**；曾失败则不再尝试。
///
/// 这个函数**不会**因为网络问题让启动器起不来 —— 失败也是一种正常结果，
/// 包成 `ToolEnsure` 返回给界面去提示。
pub fn ensure(paths: &DataPaths, spec: &ToolSpec, settings: &NetworkSettings) -> ToolEnsure {
    let base =
        |action: ToolEnsureAction, ready: bool, error: Option<String>, message: Option<String>| {
            ToolEnsure {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                ready,
                action,
                error,
                message,
            }
        };

    // 已经装好了
    if executable(&paths.root, spec).is_some() {
        #[cfg(target_os = "macos")]
        if let Some(reason) = platform_unsupported(spec) {
            return base(
                ToolEnsureAction::Skipped,
                false,
                None,
                Some(reason.to_string()),
            );
        }
        return base(ToolEnsureAction::AlreadyInstalled, true, None, None);
    }

    // 平台不支持的工具不做网络请求，直接跳过
    #[cfg(target_os = "macos")]
    if let Some(reason) = platform_unsupported(spec) {
        return base(
            ToolEnsureAction::Skipped,
            false,
            None,
            Some(reason.to_string()),
        );
    }

    // 自动安装曾失败 —— 不再重试，也不再重复提示
    if skip_file(&paths.root, spec).is_file() {
        return base(ToolEnsureAction::Skipped, false, None, None);
    }

    let reporter = Reporter::silent();
    let list = match releases(spec, settings, reporter) {
        Ok(list) => list,
        Err(error) => {
            let _ = mark_failed(&paths.root, spec, &error);
            return base(
                ToolEnsureAction::Failed,
                false,
                Some(error.clone()),
                Some(format!(
                    "{} 安装失败，模组差异相关的功能暂时不可用（不再自动重试，可在「设置 → 可选工具」中手动重装）：{error}",
                    spec.name
                )),
            );
        }
    };

    let Some(picked) = list.iter().find(|release| release.has_asset) else {
        let reason = format!("{} 暂无可下载版本", spec.name);
        let _ = mark_failed(&paths.root, spec, &reason);
        return base(
            ToolEnsureAction::Failed,
            false,
            Some(reason.clone()),
            Some(format!("{reason}；之后不再自动重试")),
        );
    };

    match install(paths, spec, picked, settings, reporter) {
        Ok(_) => base(ToolEnsureAction::Installed, true, None, None),
        Err(error) => {
            let text = error.to_string();
            let _ = mark_failed(&paths.root, spec, &text);
            base(
                ToolEnsureAction::Failed,
                false,
                Some(text.clone()),
                Some(format!(
                    "{} 安装失败，模组差异相关的功能暂时不可用（不再自动重试，可在「设置 → 可选工具」中手动重装）：{text}",
                    spec.name
                )),
            )
        }
    }
}

/// 记下「自动装失败过」，顺便写下原因方便排查。
fn mark_failed(data: &Path, spec: &ToolSpec, reason: &str) -> Result<()> {
    let dir = tool_dir(data, spec);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        skip_file(data, spec),
        format!(
            "{reason}
"
        ),
    )?;
    Ok(())
}

/// 手动安装时清除「不再重试」标记 —— 用户明确要求安装，就应真正安装。
pub fn clear_skip(data: &Path, spec: &ToolSpec) -> Result<()> {
    let path = skip_file(data, spec);
    if path.is_file() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// 工具的安装目录。
fn tool_dir(data: &Path, spec: &ToolSpec) -> PathBuf {
    data.join("tools").join(spec.id)
}

/// 版本记录下来放哪。
fn version_file(data: &Path, spec: &ToolSpec) -> PathBuf {
    tool_dir(data, spec).join("version.txt")
}

/// 可执行文件的路径 —— **只有真实存在才算安装完成**。
///
/// 只看 version.txt 是不够的：用户可能手删了 exe，那样界面会显示"已安装"却跑不起来。
pub fn executable(data: &Path, spec: &ToolSpec) -> Option<PathBuf> {
    let path = tool_dir(data, spec).join(spec.binary);
    path.is_file().then_some(path)
}

/// 装了什么。
pub fn status(data: &Path, spec: &ToolSpec) -> ToolStatus {
    let path = executable(data, spec);
    #[cfg(target_os = "macos")]
    let unsupported = platform_unsupported(spec);
    #[cfg(not(target_os = "macos"))]
    let unsupported: Option<&'static str> = None;
    let version = std::fs::read_to_string(version_file(data, spec))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());

    ToolStatus {
        id: spec.id.to_string(),
        name: spec.name.to_string(),
        about: spec.about.to_string(),
        repo: spec.repo.to_string(),
        supported: unsupported.is_none(),
        unsupported_reason: unsupported.map(|reason| reason.to_string()),
        installed: path.is_some() && unsupported.is_none(),
        // 文件不存在时不再报告版本号，避免用户误以为仍可用
        version: if path.is_some() { version } else { None },
        size_bytes: path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|meta| meta.len())
            .unwrap_or(0),
        path: path.as_ref().map(|path| path.display().to_string()),
        // 只有**没装成**的时候才提这件事；装好了就不该再提旧账
        auto_failed: path.is_none() && skip_file(data, spec).is_file(),
        auto_error: if path.is_none() {
            std::fs::read_to_string(skip_file(data, spec))
                .ok()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
        } else {
            None
        },
    }
}

/// 平台支持情况：macOS 只能用自家二进制，Windows 专用工具（`.exe`）不可用。
/// 其余平台一律支持。
#[cfg(target_os = "macos")]
fn platform_unsupported(spec: &ToolSpec) -> Option<&'static str> {
    (spec.asset.ends_with(".exe") || spec.binary.ends_with(".exe"))
        .then_some("该工具只提供 Windows 版本，macOS 上不可用")
}

/// 查这个工具有哪些版本可装。
///
/// 预发行同样接受 —— SC2Diff **仅**发布预发行版，过滤掉将无版本可装。
pub fn releases(
    spec: &ToolSpec,
    settings: &NetworkSettings,
    reporter: Reporter<'_>,
) -> std::result::Result<Vec<ToolRelease>, String> {
    reporter.say(format!("查询 {} 的发行版本…", spec.name));

    let list = check::releases_for(spec.repo, settings, reporter)?;

    let mut rows: Vec<ToolRelease> = list
        .into_iter()
        .map(|release| {
            let asset = release.assets.iter().find(|asset| asset.name == spec.asset);

            ToolRelease {
                version: release.version,
                tag: release.tag,
                published_at: release.published_at,
                prerelease: release.prerelease,
                download_url: asset
                    .map(|asset| asset.download_url.clone())
                    .unwrap_or_default(),
                size: asset.map(|asset| asset.size).unwrap_or(0),
                has_asset: asset.is_some(),
                asset: asset.cloned(),
            }
        })
        .collect();

    // 新的在前 —— 挑版本时第一个就是最新
    rows.sort_by(|left, right| right.published_at.cmp(&left.published_at));
    reporter.say(format!("读到 {} 个版本", rows.len()));
    Ok(rows)
}

/// 下载并安装指定版本。
///
/// 先下到临时文件再整体改名 —— 中途失败不会留下半个 exe，
/// 也不会把已经装好的那个覆盖坏。
pub fn install(
    paths: &DataPaths,
    spec: &ToolSpec,
    release: &ToolRelease,
    settings: &NetworkSettings,
    reporter: Reporter<'_>,
) -> Result<ToolStatus> {
    let Some(asset) = release.asset.as_ref() else {
        return Err(Error::PackageRejected(format!(
            "此版本（{}）中没有 {}，请更换版本后重试",
            release.tag, spec.asset
        )));
    };

    let dir = tool_dir(&paths.root, spec);
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(&paths.tool_downloads)?;

    let staging = safety::ensure_within(
        &paths.tool_downloads,
        &paths.tool_downloads.join(format!("{}.download", spec.id)),
    )?;
    let outcome = match check::download(asset, settings, &staging, reporter) {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = std::fs::remove_file(&staging);
            return Err(error);
        }
    };

    // 下下来的必须真是个 Windows 可执行文件 —— 有的镜像会把错误页当附件返回
    if !looks_like_pe(&staging) {
        let _ = std::fs::remove_file(&staging);
        return Err(Error::PackageRejected(
            "下载到的不是可执行文件，可能被镜像或代理拦截".to_string(),
        ));
    }

    reporter.say(format!("下载完成（{}）", check::human_size(outcome.bytes)));

    let target = safety::ensure_within(&dir, &dir.join(spec.binary))?;
    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    if let Err(error) = std::fs::rename(&staging, &target) {
        let _ = std::fs::remove_file(&staging);
        return Err(error.into());
    }
    std::fs::write(version_file(&paths.root, spec), &release.version)?;

    // 安装成功，清除「曾失败」标记
    let _ = clear_skip(&paths.root, spec);

    reporter.say(format!("{} {} 已装好", spec.name, release.version));
    Ok(status(&paths.root, spec))
}

/// 是不是一个 PE 文件（`MZ` 开头）。
fn looks_like_pe(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    bytes.len() > 2 && &bytes[..2] == b"MZ"
}

/// 卸载：删除整个工具目录。
pub fn uninstall(data: &Path, spec: &ToolSpec) -> Result<()> {
    let dir = tool_dir(data, spec);
    if dir.exists() {
        safety::ensure_within(&data.join("tools"), &dir)?;
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 平台支持状态如实上报：Windows 专用工具在 macOS 上标 `supported = false`，
    /// 其余平台一律 `supported = true`（临时目录里什么都没有，不影响判定）。
    #[test]
    fn status_reports_platform_support_for_windows_only_tools() {
        let data = tempfile::tempdir().expect("tempdir");
        let status = status(data.path(), &SC2DIFF);

        if cfg!(target_os = "macos") {
            assert!(!status.supported, "sc2diff.exe 在 macOS 上必须标记为不支持");
            assert!(!status.installed);
            assert!(
                status
                    .unsupported_reason
                    .as_deref()
                    .is_some_and(|reason| reason.contains("Windows")),
                "原因要说明是 Windows 专用：{:?}",
                status.unsupported_reason
            );
        } else {
            assert!(
                status.supported,
                "非 macOS 平台不受影响：{:?}",
                status.unsupported_reason
            );
            assert!(status.unsupported_reason.is_none());
            assert!(!status.installed, "没装过就是没装过");
        }
    }
}
