//! 设置与维护：安装目录 / 网络 / 工具 / 更新检查与安装 / 数据合并。
//!
//! 命令名与参数名是 IPC 契约（前端 `ui/src/api/`），不要改。

use miyin_core::sc2::{DiscoverySource, Installation};
use miyin_core::tools::{self, ToolRelease, ToolStatus};
use miyin_core::update::Reporter;
use miyin_core::update::apply::Staged;
use miyin_core::update::check::UpdateCheck;
use miyin_core::update::net::NetworkSettings;
use tauri::{Emitter, State};

use crate::platform::open_in_browser;
use crate::{AppState, lock_error};

/// 下载进度事件（发给前端画进度条）。
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct ProgressPayload {
    done: u64,
    total: Option<u64>,
    /// 百分比；总长度未知时是 `None`。
    percent: Option<f64>,
}

/// 检测本机的星际争霸 II 安装。
///
/// 命令层的两条约定：
///
/// 1. **一律 `#[tauri::command(async)]`**。Tauri 2 中同步命令在**主线程**执行，
///    而这里的操作耗时数秒至数分钟（读取整个压缩包、拷贝数 GB 的战役、等待用户选文件）——
///    同步写法会占满主线程，窗口收不到消息泵，表现为**「未响应」**。
///    加上 `(async)` 后 Tauri 会将其交给线程池，界面仍可响应。
/// 2. 耗时更长的操作（下载、检查更新）另用 `async fn` + `spawn_blocking`，
///    避免长时间占用异步 worker。
///
#[tauri::command(async)]
pub(crate) fn detect_installation(
    state: State<'_, AppState>,
) -> Result<Option<Installation>, String> {
    let existing = state.installation.lock().map_err(lock_error)?.clone();
    if existing.is_some() {
        return Ok(existing);
    }

    match Installation::discover() {
        Ok(installation) => {
            *state.installation.lock().map_err(lock_error)? = Some(installation.clone());
            Ok(Some(installation))
        }
        Err(miyin_core::Error::InstallationNotFound) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// 手动指定游戏目录，校验通过后记住它。
#[tauri::command(async)]
pub(crate) fn set_installation(
    path: String,
    state: State<'_, AppState>,
) -> Result<Installation, String> {
    let installation = Installation::from_root(&path, DiscoverySource::Manual)
        .map_err(|error| error.to_string())?;

    state.remember(&installation);
    *state.installation.lock().map_err(lock_error)? = Some(installation.clone());
    Ok(installation)
}

/// 当前数据目录（战役库、工具、日志、临时文件都在这下面）。
#[tauri::command(async)]
pub(crate) fn data_root_path(state: State<'_, AppState>) -> String {
    state.paths.root.display().to_string()
}

/// 选一个数据目录；取消返回 null。
#[tauri::command(async)]
pub(crate) fn pick_data_root() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("选择数据目录（战役库、工具与日志均存放于此）")
        .pick_folder()
        .map(|path| path.to_string_lossy().into_owned())
}

/// 自定义壁纸最大读取大小。
const MAX_WALLPAPER_BYTES: u64 = 32 * 1024 * 1024;

fn wallpaper_mime(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn encode_image_data_url(mime: &str, bytes: &[u8]) -> String {
    use base64::Engine as _;
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// 选择本地图片作为自定义壁纸，复制到数据目录并返回 data URL；取消时返回空字符串。
#[tauri::command(async)]
pub(crate) fn pick_custom_wallpaper(state: State<'_, AppState>) -> Result<String, String> {
    let Some(selected) = rfd::FileDialog::new()
        .set_title("选择壁纸图片")
        .add_filter("图片文件", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
        .pick_file()
    else {
        return Ok(String::new());
    };

    let ext = selected
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let Some(mime) = wallpaper_mime(&ext) else {
        return Err("请选择图片文件（png / jpg / webp / bmp / gif）".into());
    };
    let size = std::fs::metadata(&selected)
        .map_err(|error| format!("读取图片信息失败：{error}"))?
        .len();
    if size == 0 {
        return Err("图片文件为空".into());
    }
    if size > MAX_WALLPAPER_BYTES {
        return Err("图片大小不能超过 32 MB".into());
    }
    let bytes = std::fs::read(&selected).map_err(|error| format!("读取图片失败：{error}"))?;

    let directory = state.paths.root.join("backgrounds");
    std::fs::create_dir_all(&directory).map_err(|error| format!("创建壁纸目录失败：{error}"))?;
    let target = directory.join(format!("custom.{ext}"));
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("custom.") && path != target {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    std::fs::write(&target, &bytes).map_err(|error| format!("保存壁纸失败：{error}"))?;
    Ok(encode_image_data_url(mime, &bytes))
}

/// 读取数据目录中已保存的自定义壁纸 data URL；未保存时返回空字符串。
#[tauri::command(async)]
pub(crate) fn load_custom_wallpaper(state: State<'_, AppState>) -> Result<String, String> {
    let directory = state.paths.root.join("backgrounds");
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(format!("读取壁纸目录失败：{error}")),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(ext) = name.strip_prefix("custom.") else {
            continue;
        };
        let Some(mime) = wallpaper_mime(&ext.to_ascii_lowercase()) else {
            continue;
        };
        let path = entry.path();
        let Ok(size) = std::fs::metadata(&path).map(|meta| meta.len()) else {
            continue;
        };
        if size == 0 || size > MAX_WALLPAPER_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        return Ok(encode_image_data_url(mime, &bytes));
    }
    Ok(String::new())
}

/// 记住用户选的数据目录；**重启后生效**（库在启动时打开，运行中不搬家）。
#[tauri::command(async)]
pub(crate) fn set_data_root(path: Option<String>) -> Result<(), String> {
    let dir = crate::config_dir().ok_or_else(|| {
        if cfg!(windows) {
            "未找到配置目录（%APPDATA%）".to_string()
        } else {
            "未找到配置目录（~/Library/Application Support）".to_string()
        }
    })?;
    std::fs::create_dir_all(&dir).map_err(|error| format!("无法创建配置目录：{error}"))?;
    let file = dir.join("config.json");
    let mut config = crate::load_config(&file);

    match path
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        Some(value) => {
            let root = std::path::PathBuf::from(&value);
            if !root.is_absolute() {
                return Err("数据目录必须是绝对路径".into());
            }
            std::fs::create_dir_all(&root)
                .map_err(|error| format!("无法创建数据目录（{}）：{error}", root.display()))?;
            config.data_root = Some(root);
        }
        None => config.data_root = None,
    }

    let text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
    std::fs::write(&file, text).map_err(|error| format!("写入配置失败：{error}"))
}

/// 可选工具的清单与安装状态。
#[tauri::command(async)]
pub(crate) fn list_tools(state: State<'_, AppState>) -> Result<Vec<ToolStatus>, String> {
    let data = state.library.root();
    Ok(tools::ALL
        .iter()
        .map(|spec| tools::status(data, spec))
        .collect())
}

/// 找一个工具定义。
fn find_tool(id: &str) -> Result<tools::ToolSpec, String> {
    tools::ALL
        .iter()
        .copied()
        .find(|spec| spec.id == id)
        .ok_or_else(|| format!("未知工具：{id}"))
}

/// 启动时调：**未安装则静默安装**。
///
/// 失败不等于出错 —— 以 `ToolEnsure` 返回，界面按 `message` 提示即可，
/// 且之后不再自动重试（用户可在设置中手动安装）。
#[tauri::command(async)]
pub(crate) fn ensure_tool(
    id: String,
    state: State<'_, AppState>,
) -> Result<tools::ToolEnsure, String> {
    let spec = find_tool(&id)?;
    let settings = state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)?;

    Ok(tools::ensure(&state.paths, &spec, &settings))
}

/// 某个工具有哪些版本可装。
#[tauri::command(async)]
pub(crate) fn tool_releases(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<ToolRelease>, String> {
    let spec = find_tool(&id)?;
    let settings = state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)?;

    tools::releases(&spec, &settings, miyin_core::update::Reporter::silent())
}

/// 装一个工具。version 传 null 表示装最新的。
///
/// **静默安装**：不打开浏览器、不需要用户解压，触发后即下载并安装就位。
#[tauri::command(async)]
pub(crate) fn install_tool(
    id: String,
    version: Option<String>,
    state: State<'_, AppState>,
) -> Result<ToolStatus, String> {
    let spec = find_tool(&id)?;
    let settings = state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)?;

    let reporter = miyin_core::update::Reporter::silent();
    let list = tools::releases(&spec, &settings, reporter)?;

    let picked = match &version {
        Some(wanted) => list
            .iter()
            .find(|release| &release.version == wanted || &release.tag == wanted)
            .ok_or_else(|| format!("未找到版本 {wanted}"))?,
        None => list
            .iter()
            .find(|release| release.has_asset)
            .ok_or_else(|| format!("{} 暂无可下载版本", spec.name))?,
    };

    tools::install(&state.paths, &spec, picked, &settings, reporter)
        .map_err(|error| error.to_string())
}

/// 卸载一个工具。
#[tauri::command(async)]
pub(crate) fn uninstall_tool(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let spec = find_tool(&id)?;
    tools::uninstall(state.library.root(), &spec).map_err(|error| error.to_string())
}

/// 在系统浏览器里打开工具的仓库。
#[tauri::command(async)]
pub(crate) fn open_tool_repo(id: String) -> Result<(), String> {
    let spec = find_tool(&id)?;
    let url = format!("https://github.com/{}", spec.repo);
    open_in_browser(&url).map_err(|error| format!("无法打开浏览器：{error}"))
}

/// 当前程序版本。
#[tauri::command(async)]
pub(crate) fn app_version() -> String {
    miyin_core::update::current_version().to_string()
}

/// 把内置的弥音鼠标指针安装到当前用户并立即启用。
///
/// 只写当前用户目录与 `HKCU`，不需要管理员权限；返回一句可直接展示的结果说明。
#[tauri::command(async)]
pub(crate) fn install_miyin_cursor() -> Result<String, String> {
    let installed = miyin_core::cursor::install().map_err(|error| error.to_string())?;
    Ok(format!(
        "已安装并启用「{}」鼠标指针（{} 项光标）：{}",
        installed.scheme_name,
        installed.count,
        installed.directory.display()
    ))
}

/// 当前生效的网络设置。
#[tauri::command(async)]
pub(crate) fn network_settings(state: State<'_, AppState>) -> Result<NetworkSettings, String> {
    state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)
}

/// 改网络设置并落盘。
#[tauri::command(async)]
pub(crate) fn set_network_settings(
    settings: NetworkSettings,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut guard) = state.network.lock() {
        *guard = settings.clone();
    }
    if let Some(parent) = state.network_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|error| error.to_string())?;
    std::fs::write(&state.network_path, text).map_err(|error| error.to_string())
}

/// 当前自动探测到的代理（界面要如实告诉用户走的是哪条路）。
#[tauri::command(async)]
pub(crate) fn detected_proxy(
    state: State<'_, AppState>,
) -> Option<miyin_core::update::net::DetectedProxy> {
    state
        .network
        .lock()
        .ok()
        .and_then(|guard| miyin_core::update::net::detect_proxy(&guard))
}

/// 检查更新。**网络失败不算错误**：结果包含在返回值里，界面照常显示「检查失败」。
///
/// 过程会通过 `update://log` 事件实时发给界面，渲染成内嵌终端。
///
/// ⚠️ **必须是 `async fn`**：Tauri 2 中同步命令在**主线程**执行，
/// 而这里包含数秒的网络等待 —— 同步写法会让整个窗口卡住。
/// 写成 async 后 Tauri 会将其交给运行时线程；再用 `spawn_blocking`
/// 把阻塞 IO 移出异步线程池，避免占用 worker。
#[tauri::command(async)]
pub(crate) async fn check_update(
    window: tauri::Window,
    state: State<'_, AppState>,
) -> Result<UpdateCheck, String> {
    let settings = state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)?;

    tauri::async_runtime::spawn_blocking(move || {
        let emit = |message: &str| {
            let _ = window.emit("update://log", message.to_string());
        };
        miyin_core::update::check::check(
            &miyin_core::update::current_version(),
            &settings,
            Reporter::with_log(&emit),
        )
    })
    .await
    .map_err(|error| format!("检查任务异常：{error}"))
}

/// 「该发行版没有可自动安装的包」时返回给用户的说明。
///
/// 区分两种情况：本平台确实没有包 / 只有无法在应用内安装的包（macOS 的 dmg）——
/// 后者不能只说「没有包」，否则用户会以为版本发布有误。
fn missing_asset_hint(release: &miyin_core::update::check::ReleaseInfo) -> String {
    match release.platform_asset() {
        Some(asset) => format!(
            "该发行版只提供 {}，不能应用内安装；请用「打开发行页面」手动下载",
            asset.name
        ),
        None => miyin_core::update::check::missing_asset_message(
            miyin_core::update::check::AssetPlatform::host(),
        ),
    }
}

/// 下载更新包（会持续发 ``update://progress`` 事件）。
///
/// 下载耗时可达数十秒，**必须 async** —— 同步命令在主线程执行，
/// 下载期间整个窗口得不到消息泵，表现为「未响应」。
#[tauri::command(async)]
pub(crate) async fn download_update(
    version: String,
    window: tauri::Window,
    state: State<'_, AppState>,
) -> Result<Staged, String> {
    if !cfg!(any(windows, target_os = "macos")) {
        let _ = (version, window, &state);
        return Err("自动更新只支持 Windows 与 macOS；其它平台请到发行页面手动下载。".to_string());
    }
    let settings = state
        .network
        .lock()
        .map(|guard| guard.clone())
        .map_err(lock_error)?;
    let data_dir = state.paths.root.clone();

    let staged = tauri::async_runtime::spawn_blocking(move || -> Result<Staged, String> {
        // 用最新一次检查的结果拿资产；这里再查一次，避免界面把过期的 URL 传回来
        let quiet = |_: &str| {};
        let found = miyin_core::update::check::check(
            &miyin_core::update::current_version(),
            &settings,
            Reporter::with_log(&quiet),
        );
        let release = found
            .latest
            .filter(|release| release.version == version)
            .ok_or_else(|| format!("未找到版本 {version}，请重新检查更新。"))?;
        // 只接受可自动安装的包（macOS 的 dmg 需手动挂载，不计入）
        let asset = release
            .installable_asset()
            .ok_or_else(|| missing_asset_hint(&release))?
            .clone();

        // 日志与进度都实时发给界面：日志渲染成内嵌终端，进度画进度条
        let emit = |message: &str| {
            let _ = window.emit("update://log", message.to_string());
        };
        let progress = |done: u64, total: Option<u64>| {
            let _ = window.emit(
                "update://progress",
                ProgressPayload {
                    done,
                    total,
                    percent: total
                        .filter(|total| *total > 0)
                        .map(|total| ((done as f64 / total as f64) * 100.0).min(100.0)),
                },
            );
        };

        miyin_core::update::stage(
            &asset,
            &settings,
            &data_dir,
            &version,
            Reporter {
                log: Some(&emit),
                progress: Some(&progress),
            },
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("下载任务异常：{error}"))??;

    if let Ok(mut guard) = state.staged.lock() {
        *guard = Some(staged.clone());
    }

    Ok(staged)
}

/// 换上新版本并退出程序（替换脚本会等我们让出 exe 的锁）。
#[tauri::command(async)]
pub(crate) fn apply_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let staged = state
        .staged
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .ok_or_else(|| "尚未下载更新".to_string())?;

    let current = std::env::current_exe().map_err(|error| error.to_string())?;
    let data_dir = state.paths.root.clone();

    let emit = |message: &str| {
        let _ = app.emit("update://log", message.to_string());
    };

    miyin_core::update::apply(&staged, &current, &data_dir, Reporter::with_log(&emit))
        .map_err(|error| error.to_string())?;

    // 给脚本留出启动时间，然后释放 exe
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        app.exit(0);
    });

    Ok(())
}

/// 弹出目录选择框，返回用户选中的游戏目录。
#[tauri::command(async)]
pub(crate) fn pick_game_directory() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("选择星际争霸 II 安装目录")
        .pick_folder()
        .map(|path| path.to_string_lossy().into_owned())
}

/// 启动时发现的数据合并案（没有冲突就已并完，这时返回 null）。
#[tauri::command(async)]
pub(crate) fn merge_status(
    state: State<'_, AppState>,
) -> Option<miyin_core::library::merge::MergePlan> {
    state.merge_plan.lock().ok().and_then(|plan| plan.clone())
}

/// 应用合并。`choices` 的 key 是 `"<slot>/<variant>"`，值是 `target` / `local` / `both`。
#[tauri::command(async)]
pub(crate) fn merge_apply(
    choices: std::collections::HashMap<String, String>,
    state: State<'_, AppState>,
) -> Result<miyin_core::library::merge::MergeReport, String> {
    use miyin_core::library::merge::MergeChoice;

    let plan = state
        .merge_plan
        .lock()
        .map_err(lock_error)?
        .clone()
        .ok_or("没有待处理的合并")?;

    let parsed: std::collections::BTreeMap<String, MergeChoice> = choices
        .into_iter()
        .map(|(key, value)| {
            let choice = match value.as_str() {
                "local" => MergeChoice::Local,
                "both" => MergeChoice::Both,
                _ => MergeChoice::Target,
            };
            (key, choice)
        })
        .collect();

    let report = miyin_core::library::merge::apply(&plan.target, &plan, &parsed)
        .map_err(|error| error.to_string())?;
    if let Ok(mut held) = state.merge_plan.lock() {
        *held = None;
    }
    Ok(report)
}

#[tauri::command(async)]
pub(crate) fn resolve_site_url(https: String, http: String) -> String {
    if miyin_core::net::https_usable(&https) {
        https
    } else {
        http
    }
}
