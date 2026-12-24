//! 查询 GitHub Releases，挑出该装哪个版本。

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::update::Reporter;
use crate::update::mirror;
use crate::update::net::{self, NetworkSettings, retry_direct};
use crate::update::version;

/// 本项目的仓库坐标。
pub const REPO: &str = "SuperQuail/SC2Miyin-Launcher";

/// Releases API（列全部，因为要按版本号自己挑最大，不能信 `latest`）。
fn releases_api(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases?per_page=30")
}

/// 一个可下载的资产。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    pub download_url: String,
    /// GitHub 给的 `sha256:` 摘要；没有就是 `None`。
    #[serde(default)]
    pub sha256: Option<String>,
    /// 仅供后端在 GitHub 网页下载域名不可达时取同一附件。
    #[serde(skip)]
    pub(crate) api_url: Option<String>,
}

/// 一次发行。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    /// 去掉 `v` 前缀的版本号。
    pub version: String,
    pub tag: String,
    pub published_at: String,
    pub html_url: String,
    pub notes: String,
    pub prerelease: bool,
    pub assets: Vec<ReleaseAsset>,
}

/// 更新器面向的平台：决定从 Release 里挑哪个附件。
///
/// 显式传平台而不是全靠 `cfg!`：挑选规则是**纯逻辑**，Windows 上也要能测
/// macOS 的规则（CI 的 macos job 只保证编译，跑不到这些分支）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetPlatform {
    Windows,
    MacOs,
}

impl AssetPlatform {
    /// 当前编译目标的平台。认不出来的（Linux 等）沿用 Windows 语义 ——
    /// 那边只有 CI 在跑测试，不出正式包。
    pub fn host() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Windows
        }
    }

    /// 界面上称呼这个平台的说法。
    pub fn label(self) -> &'static str {
        match self {
            AssetPlatform::Windows => "Windows",
            AssetPlatform::MacOs => "macOS (Apple Silicon)",
        }
    }
}

/// 启动器附件的优先级（数字越小越优先）；`None` = 不是本平台的启动器包。
///
/// - Windows：`*-win64.zip` 优先，退而认任意非 CLI 的 `.zip`（老的命名）
/// - macOS：`*-macos-arm64.zip` 优先，其次 `*-macos-arm64.dmg`
/// - **CLI 附件永不入选**：它是给开发者的独立工具，也以 `.zip` 结尾。
///   以前只按后缀挑，CLI 排在列表前面时被当成更新包下下来，
///   解包后拿 miyin-cli 顶替启动器，用户直接打不开（真事故，a9 踩过）。
fn asset_rank(name: &str, platform: AssetPlatform) -> Option<u8> {
    if name.contains("-cli") {
        return None;
    }
    match platform {
        AssetPlatform::Windows => {
            if name.ends_with("-win64.zip") {
                Some(0)
            } else if name.ends_with(".zip") {
                Some(1)
            } else {
                None
            }
        }
        AssetPlatform::MacOs => {
            if name.ends_with("-macos-arm64.zip") {
                Some(0)
            } else if name.ends_with("-macos-arm64.dmg") {
                Some(1)
            } else {
                None
            }
        }
    }
}

/// 按平台挑启动器附件（zip 优先）。跨平台纯函数，便于在任意平台写单测。
pub fn pick_launcher_asset(
    assets: &[ReleaseAsset],
    platform: AssetPlatform,
) -> Option<&ReleaseAsset> {
    assets
        .iter()
        .filter_map(|asset| asset_rank(&asset.name, platform).map(|rank| (rank, asset)))
        // `min_by_key` 在并列时返回第一个，正好保住「列表顺序」这个稳定的兜底
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, asset)| asset)
}

/// 能**在应用内直接安装**的附件。
///
/// 只有 zip 能自动安装：Windows 解出来换 exe；macOS 用 `ditto` 解出新的 `.app`
/// 再整体换掉旧包。macOS 的 dmg 得先挂载再拷，自动替换走不了这条路，
/// 只留给用户手动下载（所以这里不认 dmg）。
pub fn pick_installable_asset(
    assets: &[ReleaseAsset],
    platform: AssetPlatform,
) -> Option<&ReleaseAsset> {
    match platform {
        AssetPlatform::Windows => pick_launcher_asset(assets, platform),
        AssetPlatform::MacOs => assets
            .iter()
            .find(|asset| asset_rank(&asset.name, platform) == Some(0)),
    }
}

/// 「这个发行版没有本平台的包」的标准文案（日志与命令层共用）。
pub fn missing_asset_message(platform: AssetPlatform) -> String {
    format!("该发行版没有适用于 {} 的包", platform.label())
}

impl ReleaseInfo {
    /// 挑出适合当前平台的包：Windows 优先 `*-win64.zip`，macOS 认
    /// `*-macos-arm64.zip`（其次 dmg）。只用于展示「可下载什么」。
    pub fn platform_asset(&self) -> Option<&ReleaseAsset> {
        pick_launcher_asset(&self.assets, AssetPlatform::host())
    }

    /// 能直接在应用内装的包（macOS 只认 zip，不认 dmg）。
    pub fn installable_asset(&self) -> Option<&ReleaseAsset> {
        pick_installable_asset(&self.assets, AssetPlatform::host())
    }
}

/// 检查结果。
#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheck {
    /// 当前版本。
    pub current: String,
    /// 找到的最新版本；一个都没找到就是 `None`。
    pub latest: Option<ReleaseInfo>,
    /// 有没有更新。
    pub available: bool,
    /// 走的是什么网络路径（直连 / 某个代理），界面要如实显示。
    pub via: Option<String>,
    /// 查不到时的原因，供界面提示。
    pub error: Option<String>,
}

/// GitHub 的 release 载荷（只取我们要的字段）。
#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// 只保留 `sha256:<64 hex>`。
fn parse_digest(digest: Option<&str>) -> Option<String> {
    let hex = digest?.trim().strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// 把 GitHub 的载荷转成我们的模型。
fn to_release(dto: GhRelease) -> ReleaseInfo {
    ReleaseInfo {
        version: dto
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&dto.tag_name)
            .to_string(),
        tag: dto.tag_name,
        published_at: dto.published_at.unwrap_or_default(),
        html_url: dto.html_url,
        notes: dto.body.unwrap_or_default(),
        prerelease: dto.prerelease,
        assets: dto
            .assets
            .into_iter()
            .filter(|asset| !asset.name.is_empty())
            .map(|asset| ReleaseAsset {
                sha256: parse_digest(asset.digest.as_deref()),
                name: asset.name,
                size: asset.size,
                download_url: asset.browser_download_url,
                api_url: asset.url,
            })
            .collect(),
    }
}

/// 从列表里挑出**版本号最大**的那个。
///
/// 不能直接用 `/releases/latest`，也不能取列表第一个 —— GitHub 是按**创建时间**
/// 排序的，补发的旧版本会排在前面（参考实现踩过这个坑）。
/// 认不出预发行段的 tag 会被跳过（`compare` 返回 None 的不参与排序）。
pub fn pick_latest(releases: Vec<ReleaseInfo>, include_prerelease: bool) -> Option<ReleaseInfo> {
    releases
        .into_iter()
        .filter(|release| include_prerelease || !release.prerelease)
        .filter(|release| version::parse(&release.version).is_some())
        .reduce(
            |best, candidate| match version::compare(&candidate.version, &best.version) {
                Some(std::cmp::Ordering::Greater) => candidate,
                _ => best,
            },
        )
}

/// 一次检查失败时的返回（网络问题不算错误，包起来给界面显示就行）。
fn failed(current: &str, via: Option<String>, reason: String) -> UpdateCheck {
    UpdateCheck {
        current: current.to_string(),
        latest: None,
        available: false,
        via,
        error: Some(reason),
    }
}

/// 启动器和可选工具分别查询自己的仓库。日志只显示代理来源，避免记录登录信息。
fn query_releases(
    repo: &str,
    settings: &NetworkSettings,
    reporter: Reporter<'_>,
) -> (std::result::Result<String, String>, Option<String>) {
    let api = releases_api(repo);
    let proxy = net::detect_proxy(settings);
    let mut via = proxy.as_ref().map(|p| p.source.to_owned());
    reporter.say(format!("网络：{}", via.as_deref().unwrap_or("直连")));
    reporter.say(format!("查询 {repo} 的 GitHub Releases…"));

    let read = |proxy: Option<&net::DetectedProxy>| {
        let client = net::build_client(proxy, &user_agent()).map_err(|error| net::HttpFailure {
            message: error.to_string(),
            rate_limited: false,
        })?;
        net::get_text(&client, &api)
    };
    let result = match read(proxy.as_ref()) {
        Err(failure) if retry_direct(settings, proxy.as_ref()) => {
            let reason = if failure.rate_limited {
                "代理被限流"
            } else {
                "代理请求失败"
            };
            reporter.say(format!("{reason}，改用直连重试…"));
            via = Some(format!("直连（{reason}）"));
            read(None)
        }
        other => other,
    };
    (result.map_err(|error| error.message), via)
}

/// 查询可选工具（例如 SC2Diff）自己的发行仓库。
pub fn releases_for(
    repo: &str,
    settings: &NetworkSettings,
    reporter: Reporter<'_>,
) -> std::result::Result<Vec<ReleaseInfo>, String> {
    let body = query_releases(repo, settings, reporter).0?;
    let parsed: Vec<GhRelease> =
        serde_json::from_str(&body).map_err(|error| format!("发行列表解析失败：{error}"))?;
    Ok(parsed
        .into_iter()
        .filter(|release| !release.draft)
        .map(to_release)
        .collect())
}

/// 网络失败时保留诊断信息，不打断启动。
pub fn check(current: &str, settings: &NetworkSettings, reporter: Reporter<'_>) -> UpdateCheck {
    reporter.say(format!("开始检查更新（当前版本 {current}）"));
    let (result, via) = query_releases(REPO, settings, reporter);
    match result {
        Ok(body) => parse_and_pick(current, &body, via, settings, reporter),
        Err(message) => {
            reporter.say(format!("查询失败：{message}"));
            failed(current, via, message)
        }
    }
}

/// 解析响应并挑出版本。
fn parse_and_pick(
    current: &str,
    body: &str,
    via: Option<String>,
    settings: &NetworkSettings,
    reporter: Reporter<'_>,
) -> UpdateCheck {
    let parsed: Vec<GhRelease> = match serde_json::from_str(body) {
        Ok(parsed) => parsed,
        Err(error) => {
            reporter.say(format!("返回内容解析失败：{error}"));
            return failed(current, via, format!("GitHub 返回的内容解析失败：{error}"));
        }
    };

    let total = parsed.len();
    let latest = pick_latest(
        parsed
            .into_iter()
            .filter(|release| !release.draft)
            .map(to_release)
            .collect(),
        settings.receive_prerelease_updates,
    );

    reporter.say(format!(
        "读到 {total} 个发行版本（{}）",
        if settings.receive_prerelease_updates {
            "含预发行"
        } else {
            "不含预发行"
        }
    ));

    let available = latest
        .as_ref()
        .is_some_and(|release| version::is_newer(&release.version, current));

    match &latest {
        Some(release) if available => {
            reporter.say(format!(
                "发现新版本 {}（{}{}）",
                release.version,
                if release.prerelease {
                    "预发行，"
                } else {
                    ""
                },
                release.published_at.get(0..10).unwrap_or("")
            ));
            match release.platform_asset() {
                Some(asset) => reporter.say(format!(
                    "可下载：{}（{}）",
                    asset.name,
                    human_size(asset.size)
                )),
                None => reporter.say(missing_asset_message(AssetPlatform::host())),
            }
        }
        Some(release) => reporter.say(format!(
            "当前已是最新版本（仓库最新为 {}）",
            release.version
        )),
        None => reporter.say("未找到任何可用的发行版本"),
    }

    UpdateCheck {
        current: current.to_string(),
        latest,
        available,
        via,
        error: None,
    }
}

/// 把字节数说成人话。
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

/// 请求用的 User-Agent（GitHub API 要求带）。
pub fn user_agent() -> String {
    format!("SC2Miyin-Launcher/{}", env!("CARGO_PKG_VERSION"))
}

/// GitHub 的两条官方路径使用同一份摘要，只有下载地址也属于该仓库才接受 API 入口。
fn github_urls(asset: &ReleaseAsset) -> Vec<String> {
    let mut urls = vec![asset.download_url.clone()];
    let Some(api) = asset.api_url.as_ref().filter(|_| asset.sha256.is_some()) else {
        return urls;
    };
    let Some((repo, id)) = api
        .strip_prefix("https://api.github.com/repos/")
        .and_then(|tail| tail.split_once("/releases/assets/"))
    else {
        return urls;
    };
    if id.parse::<u64>().is_ok_and(|id| id > 0)
        && asset
            .download_url
            .starts_with(&format!("https://github.com/{repo}/releases/download/"))
    {
        urls.push(api.clone());
    }
    urls
}

/// 第三方镜像必须有来自 GitHub 的摘要可供校验。
pub fn asset_urls(asset: &ReleaseAsset, settings: &NetworkSettings) -> Vec<String> {
    let mut urls = github_urls(asset);
    if settings.use_mirrors && asset.sha256.is_some() && mirror::is_github_url(&asset.download_url)
    {
        urls.extend(
            mirror::build_mirror_urls(&asset.download_url, None)
                .into_iter()
                .skip(1),
        );
    }
    urls
}

/// 下载更新包到指定路径。
pub fn download(
    asset: &ReleaseAsset,
    settings: &NetworkSettings,
    destination: &std::path::Path,
    reporter: Reporter<'_>,
) -> Result<net::DownloadOutcome> {
    reporter.say(format!(
        "开始下载 {}（{}）",
        asset.name,
        human_size(asset.size)
    ));

    let proxy = net::detect_proxy(settings);
    let client = net::build_client(proxy.as_ref(), &user_agent())?;
    let urls = asset_urls(asset, settings);
    let expected = asset.sha256.as_deref();
    if expected.is_some() {
        reporter.say(format!(
            "下载并校验 SHA-256，使用最先通过校验的文件（{} 个地址）",
            urls.len()
        ));
    } else {
        reporter.say("未提供摘要，仅使用 GitHub 原始下载地址");
    }

    let outcome = match net::race_download(&client, &urls, destination, reporter, expected) {
        Err(_) if retry_direct(settings, proxy.as_ref()) => {
            reporter.say("代理下载失败，尝试直连 GitHub…");
            let direct = net::build_client(None, &user_agent())?;
            net::race_download(
                &direct,
                &github_urls(asset),
                destination,
                reporter,
                expected,
            )?
        }
        result => result?,
    };
    reporter.say(format!(
        "下载完成：{}，来自 {}",
        human_size(outcome.bytes),
        short_source(&outcome.url)
    ));

    if expected.is_some() {
        reporter.say("SHA-256 校验通过");
    }

    Ok(outcome)
}

/// 把下载地址说短一点（镜像前缀很长，刷屏）。
fn short_source(url: &str) -> String {
    if url.starts_with("https://api.github.com/") {
        return "GitHub 附件 API".to_string();
    }
    match url.split_once("/https://") {
        Some((prefix, _)) if !prefix.is_empty() => {
            let host = prefix.trim_end_matches('/');
            format!("{host}（镜像）")
        }
        _ => "GitHub 直连".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_actual_source() {
        assert_eq!(short_source("https://github.com/o/r"), "GitHub 直连");
        assert_eq!(
            short_source("https://mirror.example/https://github.com/o/r"),
            "https://mirror.example（镜像）"
        );
    }

    #[test]
    fn updater_and_distribution_links_use_the_same_repository() {
        let ui: serde_json::Value =
            serde_json::from_str(include_str!("../../../../ui/package.json")).unwrap();
        let repository = env!("CARGO_PKG_REPOSITORY");
        assert_eq!(repository, format!("https://github.com/{REPO}"));
        assert_eq!(ui["repository"], repository);
        assert_eq!(ui["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            releases_api(REPO),
            "https://api.github.com/repos/SuperQuail/SC2Miyin-Launcher/releases?per_page=30"
        );
    }

    #[test]
    fn stable_update_notice_ignores_drafts_and_previews() {
        let body = r#"[
            {"tag_name":"v2.1.0","draft":true},
            {"tag_name":"v2.0.2a1","prerelease":true},
            {"tag_name":"v2.0.1","body":"战役库更新","assets":[
                {"name":"miyin-cli-2.0.1-win64.zip"},
                {"name":"SC2Miyin-Launcher-2.0.1-win64.zip","size":1000},
                {"name":"SC2Miyin-Launcher-2.0.1-macos-arm64.zip","size":1000}
            ]},
            {"tag_name":"v2.0.0"}
        ]"#;
        let check = |current| {
            parse_and_pick(
                current,
                body,
                None,
                &NetworkSettings::default(),
                Reporter::silent(),
            )
        };
        let from_20 = check("2.0.0");
        assert!(from_20.available);
        let latest = from_20.latest.unwrap();
        assert_eq!(latest.version, "2.0.1");
        assert_eq!(latest.notes, "战役库更新");
        // 每个平台只认自己的包（macOS 挑 -macos-arm64，见下面的 mac 用例）
        let expected = if cfg!(target_os = "macos") {
            "SC2Miyin-Launcher-2.0.1-macos-arm64.zip"
        } else {
            "SC2Miyin-Launcher-2.0.1-win64.zip"
        };
        assert_eq!(latest.platform_asset().unwrap().name, expected);
        assert!(!check("2.0.1").available);
        assert!(!check("2.1.0").available);
    }

    #[test]
    fn direct_retry_respects_network_mode() {
        let proxy = net::DetectedProxy {
            url: "http://127.0.0.1:9876".into(),
            source: "环境变量",
        };
        let mut settings = NetworkSettings::default();
        assert!(retry_direct(&settings, Some(&proxy)));
        assert!(!retry_direct(&settings, None));
        settings.proxy_mode = net::ProxyMode::Manual;
        assert!(!retry_direct(&settings, Some(&proxy)));
        settings.proxy_mode = net::ProxyMode::Off;
        assert!(!retry_direct(&settings, None));
    }

    fn asset(name: &str, size: u64) -> ReleaseAsset {
        ReleaseAsset {
            name: name.to_string(),
            size,
            download_url: format!("https://example.invalid/{name}"),
            sha256: None,
            api_url: None,
        }
    }

    /// a9 真事故：CLI 附件也以 `-win64.zip` 结尾，排在前面时被当成更新包下下来，
    /// 解包后拿 miyin-cli 顶替启动器 —— 用户直接打不开。
    ///
    /// 用显式平台参数而不是 `cfg!`：这条规则在 Windows 上就能测 macOS 的挑选，
    /// 反之亦然（CI 的 macos job 平时只保证编译）。
    #[test]
    fn the_cli_attachment_is_never_chosen() {
        let mut info = release("0.1.0a10", true);
        info.assets = vec![
            asset("SC2Miyin-Launcher-0.1.0a10-cli-win64.zip", 1),
            asset("SC2Miyin-Launcher-0.1.0a10-win64.zip", 2),
        ];
        assert_eq!(
            pick_launcher_asset(&info.assets, AssetPlatform::Windows)
                .expect("应当挑到主包")
                .name,
            "SC2Miyin-Launcher-0.1.0a10-win64.zip",
            "CLI 排在前面时也不许选它"
        );

        // 只有 CLI 时宁可不更新，也不能拿它顶替启动器
        let only_cli = vec![asset("SC2Miyin-Launcher-0.1.0a10-cli-win64.zip", 1)];
        assert!(
            pick_launcher_asset(&only_cli, AssetPlatform::Windows).is_none(),
            "宁可不更新也不能装 CLI"
        );
        // `miyin-cli-2.0.1-win64.zip` 这种老命名同样含 "-cli"，也不能选
        let plain_cli = vec![asset("miyin-cli-2.0.1-win64.zip", 1)];
        assert!(pick_launcher_asset(&plain_cli, AssetPlatform::Windows).is_none());
        assert!(pick_launcher_asset(&plain_cli, AssetPlatform::MacOs).is_none());
    }

    /// macOS：更新检查应挑到 `*-macos-arm64.zip`，其次 `.dmg`，绝不下 Windows 包。
    #[test]
    fn mac_picks_the_macos_arm64_asset() {
        let assets = vec![
            asset("SC2Miyin-Launcher-0.2.0-win64.zip", 1),
            asset("SC2Miyin-Launcher-0.2.0-macos-arm64.zip", 2),
            asset("SC2Miyin-Launcher-0.2.0-macos-arm64.dmg", 3),
            asset("SC2Miyin-Launcher-0.2.0-cli-macos-arm64.zip", 4),
        ];
        assert_eq!(
            pick_launcher_asset(&assets, AssetPlatform::MacOs)
                .expect("应挑到 macos-arm64 包")
                .name,
            "SC2Miyin-Launcher-0.2.0-macos-arm64.zip",
            "zip 优先于 dmg（应用内下载后直接可用）"
        );
        let mixed_platforms = vec![
            asset("SC2Miyin-Launcher-0.2.0-win64.zip", 1),
            asset("SC2Miyin-Launcher-0.2.0-macos-arm64.zip", 2),
        ];
        assert_eq!(
            pick_launcher_asset(&mixed_platforms, AssetPlatform::Windows)
                .expect("Windows 只认自己的包")
                .name,
            "SC2Miyin-Launcher-0.2.0-win64.zip"
        );

        let dmg_only = vec![asset("SC2Miyin-Launcher-0.2.0-macos-arm64.dmg", 3)];
        assert_eq!(
            pick_launcher_asset(&dmg_only, AssetPlatform::MacOs)
                .expect("dmg 也算本平台的包")
                .name,
            "SC2Miyin-Launcher-0.2.0-macos-arm64.dmg"
        );
        // …但 dmg 装不进应用内更新：得用户手动挂载
        assert!(
            pick_installable_asset(&dmg_only, AssetPlatform::MacOs).is_none(),
            "dmg 不能自动安装"
        );
        assert_eq!(
            pick_installable_asset(&assets, AssetPlatform::MacOs)
                .expect("zip 可以自动安装")
                .name,
            "SC2Miyin-Launcher-0.2.0-macos-arm64.zip"
        );

        // CLI 附件不能顶替启动器
        let cli_only = vec![asset("SC2Miyin-Launcher-0.2.0-cli-macos-arm64.zip", 4)];
        assert!(pick_launcher_asset(&cli_only, AssetPlatform::MacOs).is_none());
        assert!(pick_installable_asset(&cli_only, AssetPlatform::MacOs).is_none());
    }

    /// 「没有本平台的包」的提示要按平台说话，不能一律说 Windows。
    #[test]
    fn missing_asset_message_names_the_platform() {
        assert!(missing_asset_message(AssetPlatform::Windows).contains("Windows"));
        let mac = missing_asset_message(AssetPlatform::MacOs);
        assert!(mac.contains("macOS"), "{mac}");
        assert!(!mac.contains("Windows"), "{mac}");
    }

    fn release(version: &str, prerelease: bool) -> ReleaseInfo {
        ReleaseInfo {
            version: version.to_string(),
            tag: format!("v{version}"),
            published_at: String::new(),
            html_url: String::new(),
            notes: String::new(),
            prerelease,
            assets: Vec::new(),
        }
    }

    #[test]
    fn picks_the_highest_version_not_the_first() {
        // GitHub 按创建时间排序，补发的旧版本会排在前面
        let list = vec![
            release("0.1.0", false),
            release("0.3.0", false),
            release("0.2.0", false),
        ];
        assert_eq!(pick_latest(list, true).unwrap().version, "0.3.0");
    }

    #[test]
    fn prereleases_can_be_filtered_out() {
        let list = vec![release("0.2.0-alpha.1", true), release("0.1.0", false)];
        assert_eq!(pick_latest(list.clone(), false).unwrap().version, "0.1.0");
        assert_eq!(pick_latest(list, true).unwrap().version, "0.2.0-alpha.1");
    }

    #[test]
    fn skips_tags_that_cannot_be_parsed() {
        let list = vec![release("nightly", false), release("0.1.0", false)];
        assert_eq!(pick_latest(list, true).unwrap().version, "0.1.0");
    }

    #[test]
    fn none_when_nothing_usable() {
        assert!(pick_latest(vec![release("nightly", false)], true).is_none());
        assert!(pick_latest(Vec::new(), true).is_none());
    }

    #[test]
    fn prefers_the_win64_asset() {
        let mut info = release("0.2.0", false);
        info.assets = vec![
            asset("source.zip", 1),
            asset("SC2Miyin-Launcher-0.2.0-win64.zip", 2),
        ];
        if cfg!(target_os = "macos") {
            // macOS 上这份清单没有 macos-arm64 附件：宁可不挑，也不能选 Windows 包
            assert!(info.platform_asset().is_none());
            return;
        }
        assert_eq!(
            info.platform_asset().unwrap().name,
            "SC2Miyin-Launcher-0.2.0-win64.zip"
        );
    }

    #[test]
    fn digest_needs_the_sha256_prefix_and_64_hex() {
        let hex = "a".repeat(64);
        assert_eq!(parse_digest(Some(&format!("sha256:{hex}"))), Some(hex));
        assert_eq!(parse_digest(Some("md5:abc")), None);
        assert_eq!(parse_digest(Some("sha256:short")), None);
        assert_eq!(parse_digest(None), None);
    }

    #[test]
    fn asset_api_is_for_the_same_repo_and_verified_content_only() {
        let mut file = asset("test.zip", 1);
        file.download_url = "https://github.com/o/r/releases/download/v1/test.zip".into();
        file.api_url = Some("https://api.github.com/repos/o/r/releases/assets/32".into());
        assert_eq!(github_urls(&file).len(), 1);
        file.sha256 = Some("a".repeat(64));
        assert_eq!(github_urls(&file).len(), 2);
        file.api_url = Some("https://api.github.com/repos/o/other/releases/assets/32".into());
        assert_eq!(github_urls(&file).len(), 1);
        file.api_url = Some("https://example.invalid/repos/o/r/releases/assets/32".into());
        assert_eq!(github_urls(&file).len(), 1);
    }

    #[test]
    fn mirrors_are_only_used_when_enabled() {
        let asset = ReleaseAsset {
            name: "a.zip".to_string(),
            size: 1,
            download_url: "https://github.com/o/r/releases/download/v1/a.zip".to_string(),
            sha256: Some("a".repeat(64)),
            api_url: None,
        };

        let with = NetworkSettings {
            use_mirrors: true,
            ..NetworkSettings::default()
        };
        assert!(asset_urls(&asset, &with).len() > 1);

        let without = NetworkSettings {
            use_mirrors: false,
            ..NetworkSettings::default()
        };
        assert_eq!(asset_urls(&asset, &without).len(), 1);
        let no_digest = ReleaseAsset {
            sha256: None,
            ..asset
        };
        assert_eq!(asset_urls(&no_digest, &with), [no_digest.download_url]);
    }
}
