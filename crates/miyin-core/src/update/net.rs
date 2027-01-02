//! 网络层：代理自动选择 + 镜像竞速下载。

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::update::Reporter;

/// 连接超时。**不设总超时** —— 国内下几十 MB 的包，总超时会把正常下载掐断。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// 单次读取的块大小。
const CHUNK: usize = 64 * 1024;

/// 代理模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    /// **自动**：环境变量 -> Windows 系统代理 -> 直连。
    #[default]
    Auto,
    /// 强制直连，不读任何系统设置。
    Off,
    /// 手动指定（用 [`NetworkSettings::proxy_url`]）。
    Manual,
}

/// 网络相关设置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkSettings {
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    /// `Manual` 模式下用的代理地址，如 `http://127.0.0.1:7897`。
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// 是否允许走 GitHub 镜像加速。
    #[serde(default = "default_true")]
    pub use_mirrors: bool,
    /// 接收预发行更新，默认关闭。旧键不设别名，避免继承旧版默认开启的值。
    #[serde(default)]
    pub receive_prerelease_updates: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            proxy_mode: ProxyMode::Auto,
            proxy_url: None,
            use_mirrors: true,
            receive_prerelease_updates: false,
        }
    }
}

/// 自动探测到的代理地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedProxy {
    pub url: String,
    /// 从哪来的，界面要如实告诉用户。
    pub source: &'static str,
}

/// 按设置挑一个代理；返回 `None` 表示直连。
///
/// 自动模式的顺序：**环境变量 -> Windows 系统代理 -> 直连**。
/// 环境变量优先是因为它更明确（用户或 CI 特意设的）。
pub fn detect_proxy(settings: &NetworkSettings) -> Option<DetectedProxy> {
    match settings.proxy_mode {
        ProxyMode::Off => None,
        ProxyMode::Manual => settings
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(|url| DetectedProxy {
                url: normalize_proxy(url),
                source: "手动设置",
            }),
        ProxyMode::Auto => from_environment().or_else(system_proxy),
    }
}

/// 只有自动选择的代理失败时才改用直连。手动设置始终使用指定线路。
pub(crate) fn retry_direct(settings: &NetworkSettings, proxy: Option<&DetectedProxy>) -> bool {
    settings.proxy_mode == ProxyMode::Auto && proxy.is_some()
}

/// 环境变量里的代理。
fn from_environment() -> Option<DetectedProxy> {
    // 大小写都认：Windows 上两种写法都常见
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(DetectedProxy {
                    url: normalize_proxy(trimmed),
                    source: "环境变量",
                });
            }
        }
    }
    None
}

/// 把 `host:port` 补成 `http://host:port`。
fn normalize_proxy(raw: &str) -> String {
    if raw.contains("://") {
        raw.trim_end_matches('/').to_string()
    } else {
        format!("http://{}", raw.trim_end_matches('/'))
    }
}

/// 读 Windows 系统代理（`Internet Settings`）。
#[cfg(windows)]
fn system_proxy() -> Option<DetectedProxy> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;

    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }

    let server: String = key.get_value("ProxyServer").ok()?;
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 可能是 "http=host:port;https=host:port" 这种分协议写法，取 https 那一段
    let picked = trimmed
        .split(';')
        .find_map(|part| part.trim().strip_prefix("https="))
        .or_else(|| {
            trimmed
                .split(';')
                .find_map(|part| part.trim().strip_prefix("http="))
        })
        .unwrap_or(trimmed);

    Some(DetectedProxy {
        url: normalize_proxy(picked),
        source: "Windows 系统代理",
    })
}

#[cfg(not(windows))]
fn system_proxy() -> Option<DetectedProxy> {
    None
}

/// 按代理设置建一个 HTTP 客户端。
pub fn build_client(
    proxy: Option<&DetectedProxy>,
    user_agent: &str,
) -> Result<reqwest::blocking::Client> {
    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(user_agent)
        // 跟随 GitHub 的资产跳转（会跳到 objects.githubusercontent.com）
        .redirect(reqwest::redirect::Policy::limited(10))
        // **必须显式关掉** reqwest 的环境变量代理探测：代理只由我们统一决定。
        // 否则 `proxy = None`（"直连"/"关掉代理"/"代理被限流后改直连"）会被
        // `HTTPS_PROXY` 悄悄拉回代理上，那几条路径就全是假的。
        .no_proxy();

    if let Some(found) = proxy {
        builder = builder.proxy(
            reqwest::Proxy::all(&found.url)
                .map_err(|error| Error::Parse(format!("代理地址无法解析：{error}")))?,
        );
    }

    builder
        .build()
        .map_err(|error| Error::Parse(format!("HTTP 客户端创建失败：{error}")))
}

/// 竞速下载的结果。
#[derive(Debug, Clone, Serialize)]
pub struct DownloadOutcome {
    /// 最终用的那个 URL（镜像还是直连）。
    pub url: String,
    pub bytes: u64,
}

/// **并发竞速**下载：所有候选同时开跑，第一个成功的胜出，其余立刻放弃。
///
/// 失败信息会一并返回，方便界面告诉用户"直连超时、镜像 403"之类。
pub fn race_download(
    client: &reqwest::blocking::Client,
    urls: &[String],
    destination: &Path,
    reporter: Reporter<'_>,
    expected: Option<&str>,
) -> Result<DownloadOutcome> {
    if urls.is_empty() {
        return Err(Error::PackageRejected("没有可用的下载地址".to_string()));
    }

    // 第一个拿到完整内容的线程把它置为 true，其余在读取循环里看到就放弃
    let finished = AtomicBool::new(false);
    // 进度只报**跑得最快的那条**：几个镜像同时报会让界面来回跳。
    let progress = RaceProgress::new(reporter, urls.len());
    let mut failures: Vec<String> = Vec::new();

    let results: Vec<std::result::Result<DownloadOutcome, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = urls
            .iter()
            .enumerate()
            .map(|(index, url)| {
                let finished = &finished;
                let progress = &progress;
                scope.spawn(move || {
                    download_one(
                        client,
                        url,
                        destination,
                        index,
                        finished,
                        progress,
                        expected,
                    )
                })
            })
            .collect();

        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });

    for result in results {
        match result {
            Ok(outcome) => return Ok(outcome),
            Err(message) => failures.push(message),
        }
    }

    Err(Error::PackageRejected(format!(
        "所有下载地址均失败：{}",
        failures.join("；")
    )))
}

/// 竞速时的进度汇总：**只报跑得最快那条**的字节数。
///
/// 每个候选各自记录写到哪儿，界面拿到的是「最靠前的那个」——
/// 单调递增，不会在几个镜像之间来回跳。徽标的数值也因此始终是"当前最快"，
/// 而不是"最后一次收到谁的消息"。
struct RaceProgress<'a> {
    reporter: Reporter<'a>,
    /// 每个候选当前写到多少字节；下标 = 候选序号。
    bytes: Vec<AtomicU64>,
    /// 每个候选的总字节数（0 = 还不知道）。
    totals: Vec<AtomicU64>,
    /// 已经报出去的最大字节数。
    reported: AtomicU64,
}

impl<'a> RaceProgress<'a> {
    fn new(reporter: Reporter<'a>, racers: usize) -> Self {
        Self {
            reporter,
            bytes: (0..racers).map(|_| AtomicU64::new(0)).collect(),
            totals: (0..racers).map(|_| AtomicU64::new(0)).collect(),
            reported: AtomicU64::new(0),
        }
    }

    /// 某个候选又写了 `written` 字节；只有最靠前的那条推进时才报给界面。
    fn advance(&self, index: usize, written: u64, total: Option<u64>) {
        if let Some(slot) = self.bytes.get(index) {
            slot.store(written, Ordering::Relaxed);
        }
        if let (Some(slot), Some(total)) = (self.totals.get(index), total) {
            slot.store(total, Ordering::Relaxed);
        }

        let mut peak = 0u64;
        let mut leader = 0usize;
        for (position, slot) in self.bytes.iter().enumerate() {
            let value = slot.load(Ordering::Relaxed);
            if value > peak {
                peak = value;
                leader = position;
            }
        }

        // CAS 保证同一个进度只会被报一次（两个候选同时追上来时不会报两遍）
        let mut previous = self.reported.load(Ordering::Relaxed);
        while peak > previous {
            match self.reported.compare_exchange_weak(
                previous,
                peak,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    let total = match self.totals[leader].load(Ordering::Relaxed) {
                        0 => None,
                        value => Some(value),
                    };
                    self.reporter.tell_progress(peak, total);
                    return;
                }
                Err(actual) => previous = actual,
            }
        }
    }
}

/// 单个候选的下载。
fn download_one(
    client: &reqwest::blocking::Client,
    url: &str,
    destination: &Path,
    index: usize,
    finished: &AtomicBool,
    progress: &RaceProgress<'_>,
    expected: Option<&str>,
) -> std::result::Result<DownloadOutcome, String> {
    let part = part_path(destination, index);

    let result = (|| -> std::result::Result<DownloadOutcome, String> {
        let mut response = client
            .get(url)
            .header(reqwest::header::ACCEPT, "application/octet-stream")
            .send()
            .map_err(|error| format!("{url} -> 请求失败: {error}"))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!("{url} -> HTTP {status}"));
        }
        let total = response.content_length();

        let mut file = std::fs::File::create(&part)
            .map_err(|error| format!("{url} -> 创建文件失败: {error}"))?;
        let mut buffer = vec![0u8; CHUNK];
        let mut written: u64 = 0;

        loop {
            // 别人已经下完了，别浪费带宽
            if finished.load(Ordering::Relaxed) {
                return Err(format!("{url} -> 已被其他地址先完成"));
            }

            let read = response
                .read(&mut buffer)
                .map_err(|error| format!("{url} -> 读取失败: {error}"))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|error| format!("{url} -> 写入失败: {error}"))?;
            written += read as u64;
            progress.advance(index, written, total);
        }

        file.flush()
            .map_err(|error| format!("{url} -> 写入磁盘失败: {error}"))?;
        drop(file);

        if written == 0 {
            return Err(format!("{url} -> 下载到 0 字节"));
        }
        // 有些镜像用 HTTP 200 返回错误页。先验真，避免错误页抢先结束其它下载。
        verify_candidate(&part, expected).map_err(|error| format!("{url} -> {error}"))?;
        // 声明自己赢了；如果别人抢先，我们就退场
        if finished.swap(true, Ordering::SeqCst) {
            return Err(format!("{url} -> 已被其他地址先完成"));
        }

        crate::platform::replace_file(&part, destination)
            .map_err(|error| format!("{url} -> 改名失败: {error}"))?;

        Ok(DownloadOutcome {
            url: url.to_string(),
            bytes: written,
        })
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn verify_candidate(path: &Path, expected: Option<&str>) -> Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    if !sha256_file(path)?.eq_ignore_ascii_case(expected) {
        return Err(Error::PackageRejected("SHA-256 校验失败".to_string()));
    }
    Ok(())
}

/// 算文件的 SHA-256。
fn sha256_file(path: &std::path::Path) -> Result<String> {
    use sha2::{Digest, Sha256};

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 128 * 1024];
    loop {
        let read = std::io::Read::read(&mut file, &mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// 每个候选写自己的临时文件，避免互相踩。
fn part_path(destination: &Path, index: usize) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".part{index}"));
    destination.with_file_name(name)
}

/// HTTP 失败的原因。
#[derive(Debug, Clone)]
pub struct HttpFailure {
    pub message: String,
    /// 403 / 429：多半是**额度或限流**，换条线路（比如直连）往往就好了。
    pub rate_limited: bool,
}

impl std::fmt::Display for HttpFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

/// 简单 GET，用于查询 API（不竞速：镜像基本不代理 `api.github.com`）。
pub fn get_text(
    client: &reqwest::blocking::Client,
    url: &str,
) -> std::result::Result<String, HttpFailure> {
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|error| HttpFailure {
            message: format!("请求失败：{error}"),
            rate_limited: false,
        })?;

    let status = response.status();
    if !status.is_success() {
        // 把 GitHub 给的原话带出来 —— 它会明说是不是限流、限的是哪个 IP，
        // 笼统来一句"失败了"根本没法排查。
        let remaining = response
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("-")
            .to_string();
        let body = response.text().unwrap_or_default();
        let reason = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("message")
                    .and_then(|message| message.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| body.chars().take(200).collect());

        let rate_limited = status == reqwest::StatusCode::FORBIDDEN
            || status == reqwest::StatusCode::TOO_MANY_REQUESTS;

        return Err(HttpFailure {
            message: if rate_limited {
                format!("HTTP {status} {reason}（剩余额度 {remaining}）")
            } else {
                format!("HTTP {status} {reason}")
            },
            rate_limited,
        });
    }

    response.text().map_err(|error| HttpFailure {
        message: format!("读取响应失败：{error}"),
        rate_limited: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_prerelease_setting_does_not_opt_in() {
        for json in [
            r#"{"include_prerelease":true,"proxy_mode":"off","use_mirrors":false}"#,
            r#"{"include_prerelease":true,"settings_version":1,"proxy_mode":"off","use_mirrors":false}"#,
        ] {
            let settings: NetworkSettings = serde_json::from_str(json).expect("旧配置");
            assert!(!settings.receive_prerelease_updates);
            assert_eq!(settings.proxy_mode, ProxyMode::Off);
            assert!(!settings.use_mirrors);
        }
        assert!(!NetworkSettings::default().receive_prerelease_updates);
    }

    #[test]
    fn explicit_prerelease_opt_in_survives_reload() {
        let settings: NetworkSettings =
            serde_json::from_str(r#"{"receive_prerelease_updates":true}"#).expect("设置请求");
        let saved = serde_json::to_value(settings).expect("保存设置");
        assert_eq!(saved["receive_prerelease_updates"], true);
        assert!(saved.get("include_prerelease").is_none());
        let reloaded: NetworkSettings = serde_json::from_value(saved).expect("重新读取设置");
        assert!(reloaded.receive_prerelease_updates);
    }

    #[test]
    fn normalizes_proxy_addresses() {
        assert_eq!(normalize_proxy("127.0.0.1:7897"), "http://127.0.0.1:7897");
        assert_eq!(
            normalize_proxy("http://127.0.0.1:7897/"),
            "http://127.0.0.1:7897"
        );
        assert_eq!(
            normalize_proxy("socks5://127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
    }

    #[test]
    fn manual_mode_uses_the_given_url() {
        let settings = NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_url: Some("127.0.0.1:7897".to_string()),
            ..NetworkSettings::default()
        };
        let found = detect_proxy(&settings).expect("应当探测到");
        assert_eq!(found.url, "http://127.0.0.1:7897");
        assert_eq!(found.source, "手动设置");
    }

    #[test]
    fn off_mode_never_returns_a_proxy() {
        let settings = NetworkSettings {
            proxy_mode: ProxyMode::Off,
            proxy_url: Some("http://127.0.0.1:7897".to_string()),
            ..NetworkSettings::default()
        };
        assert!(detect_proxy(&settings).is_none());
    }

    #[test]
    fn empty_manual_url_falls_back_to_direct() {
        let settings = NetworkSettings {
            proxy_mode: ProxyMode::Manual,
            proxy_url: Some("   ".to_string()),
            ..NetworkSettings::default()
        };
        assert!(detect_proxy(&settings).is_none());
    }

    /// 进度只跟跑得最快的那条走，落后的追上来也不该再报（否则界面会抖）。
    #[test]
    fn progress_follows_the_fastest_racer_only() {
        let seen = std::sync::Mutex::new(Vec::new());
        let record = |done: u64, total: Option<u64>| {
            seen.lock().expect("锁").push((done, total));
        };
        let reporter = Reporter {
            log: None,
            progress: Some(&record),
        };
        let progress = RaceProgress::new(reporter, 2);

        progress.advance(0, 100, Some(1000));
        progress.advance(1, 300, Some(1000));
        // 落后的那条往前挪一点：不是最快，不该再报
        progress.advance(0, 200, Some(1000));
        // 最快那条继续往前：报
        progress.advance(1, 400, None);

        let seen = seen.lock().expect("锁").clone();
        assert_eq!(
            seen,
            vec![(100, Some(1000)), (300, Some(1000)), (400, Some(1000))]
        );
    }

    #[test]
    fn bad_mirror_response_does_not_qualify_as_a_download() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("candidate");
        let digest = Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        std::fs::write(&file, "<html>unavailable</html>").unwrap();
        assert!(verify_candidate(&file, digest).is_err());
        std::fs::write(&file, "abc").unwrap();
        verify_candidate(&file, digest).unwrap();
    }

    #[test]
    fn part_paths_do_not_collide() {
        let dest = Path::new("C:/tmp/update.zip");
        assert_ne!(part_path(dest, 0), part_path(dest, 1));
        assert!(
            part_path(dest, 0)
                .to_string_lossy()
                .ends_with("update.zip.part0")
        );
    }
}
