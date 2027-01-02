//! 启动器内嵌浏览器：哔哩哔哩页与带弹幕的小窗播放。
//!
//! - 「哔哩哔哩页」在主窗口里挂一个子 WebView，按前端传入的区域定位；
//!   子 WebView 使用应用默认的 WebView 数据目录，B 站登录 Cookie 随程序持久保存。
//! - 打开目标页前先用首页预热 Cookie（拿到 buvid 等），命中 B 站 412 风控时
//!   自动回首页刷新 Cookie 后重试，超过次数再通过界面提示条让用户登录 / 刷新 / 换搜索页。
//! - 登录状态由注入到 B 站页面里的 `fetch('/x/web-interface/nav')` 读取，
//!   通过 `document.title` 的专用前缀送回后端，不向远程页面开放任何 Tauri IPC 权限。
//! - 「小窗播放」是一个独立的无边框窗口，加载本地 `player.html`（内嵌 B 站弹幕播放器），
//!   置顶和窗口化全屏由播放器页面通过窗口 API 控制。

use std::sync::Mutex;

use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Rect, State, WebviewUrl,
    WebviewWindowBuilder,
};

pub(crate) const BROWSER_LABEL: &str = "miyin-bilibili";
pub(crate) const PLAYER_LABEL: &str = "bilibili-player";
pub(crate) const PLAYER_WEB_LABEL: &str = "miyin-player-web";
const MAIN_WINDOW: &str = "main";
const HOME_URL: &str = "https://www.bilibili.com/";
const LOGIN_PREFIX: &str = "MIYIN_NAV:";
const RISK_PREFIX: &str = "MIYIN_RISK:";
const STATE_EVENT: &str = "bilibili://state";
const LOGIN_EVENT: &str = "bilibili://login";
const PLAYER_LOAD_EVENT: &str = "player://load";
const MAX_RISK_RETRIES: u8 = 2;

#[cfg(target_os = "windows")]
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
#[cfg(target_os = "macos")]
const BROWSER_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// 补齐常见浏览器环境标记，降低 WebView 被风控误判的概率。
const STEALTH_SCRIPT: &str = r#"
Object.defineProperty(navigator, "webdriver", { get: function () { return false; } });
if (!window.chrome) {
  window.chrome = {
    runtime: {},
    app: { isInstalled: false },
    csi: function () {},
    loadTimes: function () {}
  };
}
"#;

/// 读取 B 站登录信息；结果编码进页面标题由 Rust 侧解析。
const PROBE_SCRIPT: &str = r#"
(function () {
  fetch("https://api.bilibili.com/x/web-interface/nav", { credentials: "include" })
    .then(function (response) { return response.json(); })
    .then(function (json) {
      var data = (json && json.data) || {};
      document.title = "MIYIN_NAV:" + encodeURIComponent(JSON.stringify({
        isLogin: !!data.isLogin,
        uname: data.uname || "",
        mid: data.mid || 0,
        face: (data.face || "").replace(/^http:/, "https:"),
        error: null
      }));
    })
    .catch(function (error) {
      document.title = "MIYIN_NAV:" + encodeURIComponent(JSON.stringify({
        isLogin: false, uname: "", mid: 0, face: "", error: String(error)
      }));
    });
})();
"#;

/// 小窗播放：完整视频页加载后自动进入「网页全屏」，只留播放器铺满小窗。
const PLAYER_VIEW_SCRIPT: &str = r#"
(function () {
  function ensureStyle() {
    if (document.getElementById("miyin-player-style")) return;
    var style = document.createElement("style");
    style.id = "miyin-player-style";
    style.textContent = "html,body{background:#000!important;} .bili-header,.international-header,.mini-header{display:none!important;}";
    (document.head || document.documentElement).appendChild(style);
  }
  function enterWebFull() {
    var button = document.querySelector(".bpx-player-ctrl-web");
    if (!button) return false;
    if (!document.body || !document.body.classList.contains("webscreen-fix")) {
      try { button.click(); } catch (error) {}
    }
    return true;
  }
  var tries = 0;
  function tick() {
    ensureStyle();
    if (enterWebFull() || tries++ > 50) return;
    window.setTimeout(tick, 300);
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", tick);
  else tick();
  window.addEventListener("resize", function () {
    window.setTimeout(function () { ensureStyle(); enterWebFull(); }, 300);
  });
  window.setInterval(function () { ensureStyle(); enterWebFull(); }, 1500);
})();
"#;

/// 页面渲染后检查是否落在 B 站 412 风控页；命中时用标题通道通知后端。
const RISK_SCRIPT: &str = r#"
(function () {
  window.setTimeout(function () {
    var text = document.body ? document.body.innerText : "";
    if (/错误号\s*[:：]?\s*412|bilibili security control policy/i.test(text)) {
      document.title = "MIYIN_RISK:" + location.href;
    }
  }, 600);
})();
"#;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BrowserSnapshot {
    url: String,
    title: String,
    loading: bool,
    /// 登录信息原始编码（`encodeURIComponent(JSON)`），前端解码展示。
    login: Option<String>,
    /// 自动重试后仍被 B 站 412 风控拦截。
    risk: bool,
}

#[derive(Default)]
pub(crate) struct BrowserState {
    snapshot: Mutex<BrowserSnapshot>,
    /// 首页预热完成后要导航到的目标地址。
    pending: Mutex<Option<String>>,
    /// 子 WebView 是否已完成过至少一次页面加载（Cookie 已预热）。
    warmed: Mutex<bool>,
    /// 412 风控自动重试次数。
    risk_retries: Mutex<u8>,
    /// 下一次导航是否由内部预热 / 风控恢复发起（不重置重试次数）。
    internal_nav: Mutex<bool>,
    /// 小窗子 WebView 是否正在创建（避免连续 resize 时并发创建报重名）。
    player_creating: Mutex<bool>,
}

#[derive(Clone, Serialize)]
struct PlayerPayload {
    url: String,
    title: String,
}

fn validate_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("地址不能为空".to_string());
    }
    let parsed = tauri::Url::parse(trimmed).map_err(|error| format!("无效的网址：{error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("只允许打开 http(s) 链接".to_string());
    }
    Ok(parsed.to_string())
}

fn browser_args(app: &AppHandle) -> Option<String> {
    app.config()
        .app
        .windows
        .iter()
        .find_map(|window| window.additional_browser_args.clone())
}

/// 把前端传来的逻辑坐标换算成物理像素。
///
/// 子 WebView 直接使用物理坐标设置位置与大小：WebView2 子窗口的 DPI 与主窗口不一致时，
/// 按逻辑坐标交给底层换算会得到缩小或偏移的可视区。
fn physical_bounds(
    scale_factor: f64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let position = PhysicalPosition::new((x * scale).round() as i32, (y * scale).round() as i32);
    let size = PhysicalSize::new(
        (width.max(1.0) * scale).round().max(1.0) as u32,
        (height.max(1.0) * scale).round().max(1.0) as u32,
    );
    (position, size)
}

fn bounds_rect(scale_factor: f64, x: f64, y: f64, width: f64, height: f64) -> Rect {
    let (position, size) = physical_bounds(scale_factor, x, y, width, height);
    Rect {
        position: position.into(),
        size: size.into(),
    }
}

fn update_snapshot(app: &AppHandle, change: impl FnOnce(&mut BrowserSnapshot)) {
    let snapshot = {
        let Some(state) = app.try_state::<BrowserState>() else {
            return;
        };
        let Ok(mut current) = state.snapshot.lock() else {
            return;
        };
        change(&mut current);
        current.clone()
    };
    let _ = app.emit_to(MAIN_WINDOW, STATE_EVENT, snapshot);
}

fn set_pending(app: &AppHandle, target: Option<String>) {
    if let Some(state) = app.try_state::<BrowserState>()
        && let Ok(mut pending) = state.pending.lock()
    {
        *pending = target;
    }
}

fn take_pending(app: &AppHandle) -> Option<String> {
    app.try_state::<BrowserState>().and_then(|state| {
        state
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.take())
    })
}

fn is_warmed(app: &AppHandle) -> bool {
    app.try_state::<BrowserState>()
        .and_then(|state| state.warmed.lock().ok().map(|warmed| *warmed))
        .unwrap_or(false)
}

fn mark_warmed(app: &AppHandle) {
    if let Some(state) = app.try_state::<BrowserState>()
        && let Ok(mut warmed) = state.warmed.lock()
    {
        *warmed = true;
    }
}

fn reset_risk(app: &AppHandle) {
    if let Some(state) = app.try_state::<BrowserState>()
        && let Ok(mut retries) = state.risk_retries.lock()
    {
        *retries = 0;
    }
    update_snapshot(app, |snapshot| snapshot.risk = false);
}

fn set_internal_nav(app: &AppHandle, value: bool) {
    if let Some(state) = app.try_state::<BrowserState>()
        && let Ok(mut internal) = state.internal_nav.lock()
    {
        *internal = value;
    }
}

fn take_internal_nav(app: &AppHandle) -> bool {
    app.try_state::<BrowserState>()
        .and_then(|state| {
            state
                .internal_nav
                .lock()
                .ok()
                .map(|mut internal| std::mem::take(&mut *internal))
        })
        .unwrap_or(false)
}

fn navigate_to(app: &AppHandle, webview: &tauri::Webview, target: &str) -> Result<(), String> {
    let parsed = tauri::Url::parse(target).map_err(|error| format!("无效的网址：{error}"))?;
    webview
        .navigate(parsed)
        .map_err(|error| format!("打开页面失败：{error}"))?;
    update_snapshot(app, |snapshot| {
        snapshot.url = target.to_string();
        snapshot.loading = true;
        snapshot.risk = false;
    });
    Ok(())
}

/// 命中 412：回首页刷新 Cookie 后重试，超过次数则把拦截状态交给界面。
fn handle_risk(app: &AppHandle, webview: &tauri::Webview) {
    let retries = {
        let Some(state) = app.try_state::<BrowserState>() else {
            return;
        };
        let Ok(mut retries) = state.risk_retries.lock() else {
            return;
        };
        *retries = retries.saturating_add(1);
        *retries
    };
    if retries <= MAX_RISK_RETRIES {
        let target = app
            .try_state::<BrowserState>()
            .and_then(|state| {
                state
                    .snapshot
                    .lock()
                    .ok()
                    .map(|snapshot| snapshot.url.clone())
            })
            .unwrap_or_default();
        set_pending(
            app,
            if target.is_empty() || target == HOME_URL {
                None
            } else {
                Some(target)
            },
        );
        if let Ok(home) = tauri::Url::parse(HOME_URL) {
            set_internal_nav(app, true);
            let _ = webview.navigate(home);
        }
    } else {
        update_snapshot(app, |snapshot| {
            snapshot.risk = true;
            snapshot.loading = false;
            snapshot.title = "受 B 站风控拦截".to_string();
        });
    }
}

fn create_browser_webview(
    app: &AppHandle,
    requested: Option<&str>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let window = app
        .get_window(MAIN_WINDOW)
        .ok_or_else(|| "找不到主窗口，无法打开内嵌浏览器".to_string())?;
    let initial_url =
        tauri::Url::parse(HOME_URL).map_err(|error| format!("无效的网址：{error}"))?;

    let app_nav = app.clone();
    let app_load = app.clone();
    let app_title = app.clone();
    let app_new = app.clone();
    let mut builder = WebviewBuilder::new(BROWSER_LABEL, WebviewUrl::External(initial_url))
        .user_agent(BROWSER_UA)
        .initialization_script(STEALTH_SCRIPT)
        .on_navigation(move |url| {
            let allowed = matches!(url.scheme(), "http" | "https");
            if allowed {
                let internal = take_internal_nav(&app_nav);
                if !internal {
                    reset_risk(&app_nav);
                }
                let target = url.to_string();
                update_snapshot(&app_nav, |snapshot| {
                    snapshot.url = target;
                    snapshot.loading = true;
                });
            }
            allowed
        })
        .on_new_window(move |url, _| {
            // target=_blank / window.open 的链接改为在当前内嵌 WebView 内跳转
            if matches!(url.scheme(), "http" | "https")
                && let Some(webview) = app_new.get_webview(BROWSER_LABEL)
            {
                let target = url.to_string();
                let _ = navigate_to(&app_new, &webview, &target);
            }
            NewWindowResponse::Deny
        })
        .on_page_load(move |webview, payload| {
            let url = payload.url().to_string();
            match payload.event() {
                PageLoadEvent::Started => update_snapshot(&app_load, |snapshot| {
                    snapshot.url = url;
                    snapshot.loading = true;
                }),
                PageLoadEvent::Finished => {
                    update_snapshot(&app_load, |snapshot| {
                        snapshot.url = url.clone();
                        snapshot.loading = false;
                    });
                    mark_warmed(&app_load);
                    if let Some(target) = take_pending(&app_load)
                        && target != url
                    {
                        set_internal_nav(&app_load, true);
                        if let Err(error) = navigate_to(&app_load, &webview, &target) {
                            update_snapshot(&app_load, |snapshot| snapshot.title = error);
                        }
                    }
                    let _ = webview.eval(PROBE_SCRIPT);
                    let _ = webview.eval(RISK_SCRIPT);
                }
            }
        })
        .on_document_title_changed(move |webview, title| {
            if let Some(raw) = title.strip_prefix(LOGIN_PREFIX) {
                let raw = raw.to_string();
                if let Some(state) = app_title.try_state::<BrowserState>()
                    && let Ok(mut snapshot) = state.snapshot.lock()
                {
                    snapshot.login = Some(raw.clone());
                }
                let _ = app_title.emit_to(MAIN_WINDOW, LOGIN_EVENT, raw);
            } else if title.starts_with(RISK_PREFIX) {
                handle_risk(&app_title, &webview);
            } else {
                update_snapshot(&app_title, |snapshot| snapshot.title = title);
            }
        });
    if let Some(args) = browser_args(app) {
        builder = builder.additional_browser_args(&args);
    }

    let target = requested.map(str::to_string);
    set_pending(
        app,
        target
            .as_ref()
            .filter(|value| value.as_str() != HOME_URL)
            .cloned(),
    );
    update_snapshot(app, |snapshot| {
        snapshot.url = target.unwrap_or_else(|| HOME_URL.to_string());
        snapshot.loading = true;
        snapshot.risk = false;
    });

    let (position, size) =
        physical_bounds(window.scale_factor().unwrap_or(1.0), x, y, width, height);
    window
        .add_child(builder, position, size)
        .map_err(|error| format!("创建内嵌浏览器失败：{error}"))?;
    Ok(())
}

/// 显示内嵌浏览器并同步到给定区域。传 `url` 时同时导航过去。
#[tauri::command(async)]
pub(crate) fn bilibili_show(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    url: Option<String>,
) -> Result<(), String> {
    let requested = match url.as_deref() {
        Some(raw) => Some(validate_url(raw)?),
        None => None,
    };

    if let Some(webview) = app.get_webview(BROWSER_LABEL) {
        let scale = webview.window().scale_factor().unwrap_or(1.0);
        webview
            .set_bounds(bounds_rect(scale, x, y, width, height))
            .map_err(|error| format!("调整内嵌浏览器区域失败：{error}"))?;
        webview
            .show()
            .map_err(|error| format!("显示内嵌浏览器失败：{error}"))?;
        if let Some(target) = requested {
            reset_risk(&app);
            if is_warmed(&app) {
                set_pending(&app, None);
                let current = webview.url().ok().map(|value| value.to_string());
                if current.as_deref() != Some(target.as_str()) {
                    navigate_to(&app, &webview, &target)?;
                }
            } else {
                set_pending(
                    &app,
                    if target == HOME_URL {
                        None
                    } else {
                        Some(target.clone())
                    },
                );
                update_snapshot(&app, |snapshot| {
                    snapshot.url = target;
                    snapshot.loading = true;
                });
            }
        }
        return Ok(());
    }

    create_browser_webview(&app, requested.as_deref(), x, y, width, height)
}

/// 离开哔哩哔哩页时隐藏子 WebView（保留页面与登录态，不销毁）。
#[tauri::command(async)]
pub(crate) fn bilibili_hide(app: AppHandle) -> Result<(), String> {
    if let Some(webview) = app.get_webview(BROWSER_LABEL) {
        webview
            .hide()
            .map_err(|error| format!("隐藏内嵌浏览器失败：{error}"))?;
    }
    Ok(())
}

/// 在内嵌浏览器里打开一个地址。
#[tauri::command(async)]
pub(crate) fn bilibili_navigate(app: AppHandle, url: String) -> Result<(), String> {
    let target = validate_url(&url)?;
    let webview = app
        .get_webview(BROWSER_LABEL)
        .ok_or_else(|| "内置浏览器尚未打开，请先进入哔哩哔哩页面".to_string())?;
    reset_risk(&app);
    if is_warmed(&app) {
        set_pending(&app, None);
        navigate_to(&app, &webview, &target)
    } else {
        set_pending(
            &app,
            if target == HOME_URL {
                None
            } else {
                Some(target.clone())
            },
        );
        update_snapshot(&app, |snapshot| {
            snapshot.url = target;
            snapshot.loading = true;
        });
        Ok(())
    }
}

fn eval_browser(app: &AppHandle, script: &str) -> Result<(), String> {
    let webview = app
        .get_webview(BROWSER_LABEL)
        .ok_or_else(|| "内置浏览器尚未打开，请先进入哔哩哔哩页面".to_string())?;
    webview.eval(script).map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub(crate) fn bilibili_back(app: AppHandle) -> Result<(), String> {
    eval_browser(&app, "window.history.back()")
}

#[tauri::command(async)]
pub(crate) fn bilibili_forward(app: AppHandle) -> Result<(), String> {
    eval_browser(&app, "window.history.forward()")
}

#[tauri::command(async)]
pub(crate) fn bilibili_reload(app: AppHandle) -> Result<(), String> {
    reset_risk(&app);
    set_pending(&app, None);
    eval_browser(
        &app,
        "try { sessionStorage.removeItem('miyin_risk_retry'); } catch (e) {} window.location.reload()",
    )
}

/// 主动刷新一次登录状态（页面加载完成时会自动探一次，前端也会定时调用）。
#[tauri::command(async)]
pub(crate) fn bilibili_refresh_login(app: AppHandle) -> Result<bool, String> {
    let Some(webview) = app.get_webview(BROWSER_LABEL) else {
        return Ok(false);
    };
    webview
        .eval(PROBE_SCRIPT)
        .map_err(|error| error.to_string())?;
    Ok(true)
}

#[tauri::command(async)]
pub(crate) fn bilibili_state(state: State<'_, BrowserState>) -> Result<BrowserSnapshot, String> {
    state
        .snapshot
        .lock()
        .map(|snapshot| snapshot.clone())
        .map_err(|error| error.to_string())
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn create_player_video_webview(
    app: &AppHandle,
    target: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let window = app
        .get_window(PLAYER_LABEL)
        .ok_or_else(|| "小窗尚未打开".to_string())?;
    let initial = tauri::Url::parse(target).map_err(|error| format!("无效的网址：{error}"))?;
    let app_new = app.clone();
    let mut builder = WebviewBuilder::new(PLAYER_WEB_LABEL, WebviewUrl::External(initial))
        .user_agent(BROWSER_UA)
        .initialization_script(PLAYER_VIEW_SCRIPT)
        .on_navigation(|url| matches!(url.scheme(), "http" | "https"))
        .on_new_window(move |url, _| {
            if matches!(url.scheme(), "http" | "https")
                && let Some(webview) = app_new.get_webview(PLAYER_WEB_LABEL)
            {
                let _ = webview.navigate(url);
            }
            NewWindowResponse::Deny
        })
        .on_page_load(move |webview, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                let _ = webview.eval(PLAYER_VIEW_SCRIPT);
            }
        });
    if let Some(args) = browser_args(app) {
        builder = builder.additional_browser_args(&args);
    }
    let (position, size) =
        physical_bounds(window.scale_factor().unwrap_or(1.0), x, y, width, height);
    window
        .add_child(builder, position, size)
        .map_err(|error| format!("创建小窗视频画面失败：{error}"))?;
    Ok(())
}

/// 小窗开始播放前暂停内嵌浏览器里的视频，避免两处同时出声。
fn pause_browser_playback(app: &AppHandle) {
    if let Some(webview) = app.get_webview(BROWSER_LABEL) {
        let _ = webview.eval(
            "document.querySelectorAll('video').forEach(function (video) { if (!video.paused) video.pause(); });",
        );
    }
}

/// 小窗里的完整视频页：按小窗传给它的矩形显示子 WebView，传新地址时切换视频。
#[tauri::command(async)]
pub(crate) fn player_video_show(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    url: String,
) -> Result<(), String> {
    let target = validate_url(&url)?;
    pause_browser_playback(&app);
    if let Some(webview) = app.get_webview(PLAYER_WEB_LABEL) {
        let scale = webview.window().scale_factor().unwrap_or(1.0);
        webview
            .set_bounds(bounds_rect(scale, x, y, width, height))
            .map_err(|error| format!("调整小窗视频区域失败：{error}"))?;
        webview
            .show()
            .map_err(|error| format!("显示小窗视频失败：{error}"))?;
        let current = webview.url().ok().map(|value| value.to_string());
        if current.as_deref() != Some(target.as_str()) {
            let parsed =
                tauri::Url::parse(&target).map_err(|error| format!("无效的网址：{error}"))?;
            webview
                .navigate(parsed)
                .map_err(|error| format!("打开视频页失败：{error}"))?;
        }
        return Ok(());
    }
    let Some(state) = app.try_state::<BrowserState>() else {
        return create_player_video_webview(&app, &target, x, y, width, height);
    };
    let Ok(mut creating) = state.player_creating.lock() else {
        return create_player_video_webview(&app, &target, x, y, width, height);
    };
    if *creating {
        return Ok(());
    }
    *creating = true;
    drop(creating);
    let result = create_player_video_webview(&app, &target, x, y, width, height);
    if let Some(state) = app.try_state::<BrowserState>()
        && let Ok(mut creating) = state.player_creating.lock()
    {
        *creating = false;
    }
    result
}

/// 打开（或唤起）带弹幕的小窗播放器。
#[tauri::command(async)]
pub(crate) fn bilibili_open_mini(
    app: AppHandle,
    url: String,
    title: Option<String>,
) -> Result<(), String> {
    let target = validate_url(&url)?;
    let title = title.unwrap_or_default();
    pause_browser_playback(&app);

    if let Some(window) = app.get_webview_window(PLAYER_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit_to(
            PLAYER_LABEL,
            PLAYER_LOAD_EVENT,
            PlayerPayload { url: target, title },
        );
        return Ok(());
    }

    let query = format!(
        "url={}&title={}",
        percent_encode(&target),
        percent_encode(&title)
    );
    let target_url = WebviewUrl::App(format!("player.html?{query}").into());
    let mut builder = WebviewWindowBuilder::new(&app, PLAYER_LABEL, target_url)
        .title("弹幕小窗 · 哔哩哔哩")
        .inner_size(720.0, 450.0)
        .min_inner_size(640.0, 400.0)
        .decorations(false)
        .always_on_top(true)
        .resizable(true)
        .user_agent(BROWSER_UA)
        .on_new_window(|_, _| NewWindowResponse::Deny);
    if let Some(args) = browser_args(&app) {
        builder = builder.additional_browser_args(&args);
    }
    let window = builder
        .build()
        .map_err(|error| format!("无法创建小窗播放窗口：{error}"))?;
    window
        .show()
        .map_err(|error| format!("小窗播放窗口显示失败：{error}"))?;
    let _ = window.set_focus();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_urls_are_accepted() {
        assert_eq!(
            validate_url(" https://www.bilibili.com/video/BV1xx411c7mD/ ").unwrap(),
            "https://www.bilibili.com/video/BV1xx411c7mD/"
        );
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_url("   ").is_err());
    }

    #[test]
    fn child_webview_bounds_use_physical_pixels() {
        let (position, size) = physical_bounds(1.5, 172.0, 96.0, 863.0, 440.0);
        assert_eq!((position.x, position.y), (258, 144));
        assert_eq!((size.width, size.height), (1295, 660));

        let (position, size) = physical_bounds(1.25, 10.4, 20.6, 0.0, -5.0);
        assert_eq!((position.x, position.y), (13, 26));
        assert_eq!((size.width, size.height), (1, 1));

        let (position, size) = physical_bounds(0.0, 10.0, 20.0, 30.0, 40.0);
        assert_eq!((position.x, position.y), (10, 20));
        assert_eq!((size.width, size.height), (30, 40));
    }

    #[test]
    fn query_parts_are_percent_encoded() {
        assert_eq!(
            percent_encode("https://www.bilibili.com/video/BV1xx?a=1&b=中文"),
            "https%3A%2F%2Fwww.bilibili.com%2Fvideo%2FBV1xx%3Fa%3D1%26b%3D%E4%B8%AD%E6%96%87"
        );
    }
}
