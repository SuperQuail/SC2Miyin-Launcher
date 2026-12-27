//! 弥音启动器 Tauri 后端。
//!
//! 这一层**只做三件事**：持有配置与状态、把命令转发给 `miyin-core`、
//! 把领域错误转成可以展示的字符串。所有业务规则都在 `miyin-core` 里
//! （见 `AGENTS.md` 的依赖方向约定）。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use miyin_core::library::{DataPaths, Library};
use miyin_core::sc2::{DiscoverySource, Installation};
use miyin_core::update::apply::Staged;
use miyin_core::update::net::NetworkSettings;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};

use commands::{
    campaign, companion, dev, hotkeys, mods, patch, platform_caps, saves, scnexus, settings, ui,
    versions, window,
};
use platform::{install_crash_hook, panic_text};

// 命令层按领域拆到 commands/，平台相关实现拆到 platform.rs —— 这里只留状态与启动。
mod commands;
mod platform;
// 内嵌 7-Zip（导入解压 + 「解压工具」窗口）
mod sevenzip;
// 托管战役自带的原生启动器：独立窗口，顶栏是我们的，下面是它原本的界面
#[cfg(windows)]
mod native_panel;
// 托管依赖 Win32 句柄（SetParent），macOS 无对等机制：该平台改用占位模块，
// 三个面板命令在建窗之前即拒绝（见 native_panel_unsupported.rs）；Windows 实现不参与编译。
#[cfg(not(windows))]
#[path = "native_panel_unsupported.rs"]
mod native_panel;
#[cfg(test)]
mod startup_tests;
// 提权助手（同一 exe 的 --privileged-worker 模式）
mod worker;
// 启动实现：macOS 的 .app 包解析、Rosetta 检查与游戏 / 编辑器 / 战网的拉起；
// 也是 campaign.rs 三个启动入口的跨平台唯一落点
mod launch;
// 缺 WebView2 运行时时的自动补全（原生进度窗 + 下载安装），仅 Windows 存在
#[cfg(windows)]
mod webview2_install;

/// 持久化配置。
#[derive(Debug, Default, Serialize, Deserialize)]
struct Config {
    /// 用户手动指定的游戏根目录。
    game_root: Option<PathBuf>,
    /// 用户指定的数据目录（战役库 / 工具 / 日志 / 临时文件都在这下面）。
    /// 不填时使用默认位置：游戏安装目录同级的 `miyin_launcher_data`。
    data_root: Option<PathBuf>,
}

/// 网络设置的落盘文件名（与既有配置放在同一目录）。
const NETWORK_FILE: &str = "network.json";

/// panic 现场记录的位置（exe 同级）。release 没有控制台，用户报障只能靠它。
pub(crate) const CRASH_LOG: &str = "miyin-crash.log";

pub(crate) struct AppState {
    installation: Mutex<Option<Installation>>,
    /// 启动时算好的合并案（有冲突时才留给界面问）—— 见 library::merge。
    merge_plan: Mutex<Option<miyin_core::library::merge::MergePlan>>,
    config_path: Mutex<Option<PathBuf>>,
    /// 战役库：存放玩家导入的各个版本（与游戏目录解耦）。
    library: Library,
    /// 数据根下的固定布局：临时目录 / 工具 / 日志。
    paths: DataPaths,
    /// 网络设置（代理 / 镜像 / 更新通道），落盘在 `network.json`。
    network: Mutex<NetworkSettings>,
    /// 网络设置文件的位置。
    network_path: PathBuf,
    /// 已下载、等待替换的更新。
    staged: Mutex<Option<Staged>>,
    /// 启动时自动挂载累积的提示（跳过 / 失败），待前端启动后取一次。
    ///
    /// release 没有控制台，只写 `eprintln!` 对用户不可见，会让人误以为自动挂载成功。
    /// 见 [`take_mount_warnings`]。
    mount_warnings: Mutex<Vec<String>>,
    /// 请求中止导出时置为 true（见 `dev_cancel_export`）。
    dev_cancel: std::sync::atomic::AtomicBool,
    /// 战役自带控制面板的进程（同一时间只保留一个）。
    companion: commands::companion::CompanionPanel,
}

/// 后台启动的结果。
///
/// 先 `manage` 上，前台的 `boot_ready` 靠它区分「还在准备」和「准备失败」：
/// 后台线程 panic 时 AppState 不会被 manage，缺少它前端将一直等待。
#[derive(Default)]
struct BootStatus {
    /// Some(文本) = 数据准备失败（bootstrap panic 了）。成功时一直是 None。
    error: Mutex<Option<String>>,
}

thread_local! {
    /// 当前线程 panic 时**不要**弹原生框。
    ///
    /// 后台启动线程的 panic 会被 `catch_unwind` 接住、原因走 `boot_ready` 显示在界面上；
    /// 再从 hook 里弹一个框，只会挡在真正的原因前面。
    pub(crate) static PANIC_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl AppState {
    /// 读取网络设置、准备战役库。
    ///
    /// 安装位置与数据根在 [`run`] 中已确定（依次经配置文件 / 注册表 / 用户手选，
    /// 并完成旧 `data/` 迁移），此处不再自行解析，避免两处逻辑分叉。
    fn bootstrap(installation: Installation, paths: DataPaths, config_path: PathBuf) -> Self {
        let data_root = paths.root.clone();
        // 网络设置与既有配置放同一目录
        let network_path = config_path
            .parent()
            .map(|dir| dir.join(NETWORK_FILE))
            .unwrap_or_else(|| data_root.join(NETWORK_FILE));
        let network: NetworkSettings = std::fs::read_to_string(&network_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();

        let library = Library::new(data_root);

        // **启动时自动挂载模组**：用户不应为了「重装过 / Mods 被删过 / 上次未铺完」
        // 再手动点一次启用。挂载失败不阻断启动，但也不能只写 eprintln：release 没有控制台，
        // 用户会误以为已挂载。提示累积进 [`AppState`]，前端启动后用 [`take_mount_warnings`] 取一次。
        // 游戏运行时同样铺设：被占用的文件会转成一条提示，此处不预判进程状态。
        let mut mount_warnings: Vec<String> = Vec::new();
        {
            let installation = &installation;
            mount_warnings.extend(saves::initialize(
                library.root(),
                installation.documents_root.as_deref(),
            ));
            // 自动挂载读取清单时会将损坏的原件改名为 .corrupt，必须先收集提示。
            if let Some(message) = miyin_core::library::Manifest::health(library.root()) {
                mount_warnings.push(message);
            }
            match miyin_core::library::activation::sync_mods(&library, installation) {
                Ok(warnings) => mount_warnings.extend(warnings),
                Err(error) => mount_warnings.push(format!("模组自动挂载失败：{error}")),
            }
            if let Err(error) = miyin_core::library::mods::sync(library.root(), installation) {
                mount_warnings.push(format!("独立模组同步失败：{error}"));
            }
            // 已启用的版本文件不全（重装过游戏 / 用户手清过目录）：只提示，不自动铺地图
            mount_warnings.extend(miyin_core::library::activation::incomplete_installation(
                &library,
                installation,
            ));
        }

        Self {
            installation: Mutex::new(Some(installation)),
            config_path: Mutex::new(Some(config_path)),
            library,
            paths,
            // 旧 `data/` 的迁移由 core 的 `resolve_data_root` 完成，此处不产生合并案
            merge_plan: Mutex::new(None),
            network: Mutex::new(network),
            network_path,
            staged: Mutex::new(None),
            mount_warnings: Mutex::new(mount_warnings),
            dev_cancel: std::sync::atomic::AtomicBool::new(false),
            companion: commands::companion::CompanionPanel::default(),
        }
    }

    /// 记住用户选择的安装位置。
    fn remember(&self, installation: &Installation) {
        let Ok(path) = self.config_path.lock() else {
            return;
        };
        let Some(path) = path.as_ref() else {
            return;
        };
        // 保留用户选过的数据目录：这里只登记游戏根目录，别把另一个字段抹掉
        let mut config = load_config(path);
        config.game_root = Some(installation.root.clone());
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(&config) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// 读取配置；文件不存在或损坏都回退到默认值。
fn load_config(path: &Path) -> Config {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// 把锁中毒转成可展示的错误。
pub(crate) fn lock_error<T>(_: PoisonError<T>) -> String {
    "内部状态异常，请重启启动器".to_string()
}

/// 把写盘错误翻成给界面看的文本。
///
/// 「文件被占用」走到这里，说明用户在对话框里选了「取消」：错误本身仍带着
/// 文件路径与（启用时）回滚结果，前面补一句说明即可。
pub(crate) fn decision_error(error: miyin_core::Error) -> String {
    match error {
        miyin_core::Error::FileBusy { .. } => format!("已取消本次操作。{error}"),
        other => other.to_string(),
    }
}

/// 库里这个路径的东西，装到游戏目录之后在哪。
///
/// `Ok(None)` = 清单里没有这条记录（没装过）；`Err` = 清单说装了、游戏目录里却没有 ——
/// 调用方**不能**把它当成「没装」静默退回库里那份，得让用户知道为什么打不开。
/// [`Manifest::target_of`] 自己会按当前库根把「记录的相对路径」和这个绝对路径对上
/// （数据根可被迁移，因此清单不依赖绝对路径）。
pub(crate) fn installed_target(
    state: &State<'_, AppState>,
    installation: &Installation,
    library_path: &Path,
) -> Result<Option<PathBuf>, String> {
    miyin_core::library::Manifest::load(state.library.root())
        .target_of(state.library.root(), installation, library_path)
        .map_err(|error| error.to_string())
}

/// 取走启动时自动挂载累积的提示（取一次即清空，避免重复提示）。
///
/// 前端启动后调用一次；非空时告知用户上次模组未完全挂载，避免误以为已生效。
#[tauri::command(async)]
fn take_mount_warnings(state: State<'_, AppState>) -> Vec<String> {
    state
        .mount_warnings
        .lock()
        .map(|mut warnings| std::mem::take(&mut *warnings))
        .unwrap_or_default()
}

/// 取当前安装，未设置时报错。
pub(crate) fn require_installation(state: &State<'_, AppState>) -> Result<Installation, String> {
    state
        .installation
        .lock()
        .map_err(lock_error)?
        .clone()
        .ok_or_else(|| "尚未设置星际争霸 II 安装目录。请到「设置」中选择游戏目录。".to_string())
}

/// 等后端把数据准备好（启动时的数据目录迁移跑在后台线程上，见 [`run`]）。
///
/// 前端在这条命令返回之前只画「正在准备数据」——**在它返回之前，任何碰 [`AppState`]
/// 的命令都会 panic**（状态还没 manage 上），所以它必须排在所有数据命令前面。
#[tauri::command(async)]
fn boot_ready(app: tauri::AppHandle) -> Result<(), String> {
    // 阻塞的是线程池里的线程，不是主线程（同步命令体 + `(async)` = spawn_blocking）
    loop {
        if app.try_state::<AppState>().is_some() {
            return Ok(());
        }
        // 后台线程 panic：AppState 不会就绪，需把原因交给界面，避免无限等待
        if let Some(error) = boot_error(&app) {
            return Err(error);
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// 后台启动失败的原因（还在准备 / 成功时都是 `None`）。
fn boot_error(app: &tauri::AppHandle) -> Option<String> {
    let status = app.try_state::<BootStatus>()?;
    status.error.lock().ok()?.clone()
}

/// 记下后台启动失败的原因，`boot_ready` 会把它交给界面。
fn mark_boot_failed(app: &tauri::AppHandle, text: String) {
    let Some(status) = app.try_state::<BootStatus>() else {
        return;
    };
    let Ok(mut slot) = status.error.lock() else {
        return;
    };
    *slot = Some(text);
}

/// 配置目录：`%APPDATA%\net.miyin.launcher`（即 Tauri 的 `app_config_dir()`）。
///
/// 安装解析发生在 Tauri 启动之前，此时无法使用 `app.path()`，故按同一位置自行拼接。
#[cfg(windows)]
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("net.miyin.launcher"))
}

/// macOS：`~/Library/Application Support/net.miyin.launcher`（同 app_config_dir）。
#[cfg(target_os = "macos")]
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("net.miyin.launcher")
    })
}

/// 其它平台：不做推测，返回 `None`。
#[cfg(not(any(windows, target_os = "macos")))]
fn config_dir() -> Option<PathBuf> {
    None
}

/// 解析安装：`%APPDATA%` 里的配置 → 注册表 → 用户手选。
fn resolve_installation(configured: Option<&Path>) -> Option<Installation> {
    if let Some(installation) = configured
        .and_then(|root| Installation::from_root(root, DiscoverySource::Manual).ok())
        .or_else(|| Installation::discover().ok())
    {
        return Some(installation);
    }

    // 注册表里没有、配置也没记：请用户选一次。没有它数据根无处安放。
    loop {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("选择《星际争霸 II》安装目录")
            .pick_folder()
        else {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("弥音启动器")
                .set_description(concat!(
                    "未指定《星际争霸 II》的安装目录。\n\n",
                    "启动器将战役库放在游戏安装目录的同级目录中；",
                    "未确定游戏位置时无法继续，启动器将退出。",
                ))
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            return None;
        };
        match Installation::from_root(&folder, DiscoverySource::Manual) {
            Ok(installation) => return Some(installation),
            Err(_) => {
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Warning)
                    .set_title("所选目录不是游戏目录")
                    .set_description(format!(
                        concat!(
                            "{} 中未找到 StarCraft II.exe。\n\n",
                            "请选择《星际争霸 II》的安装根目录：",
                            "该目录中应能直接看到 StarCraft II.exe。"
                        ),
                        folder.display()
                    ))
                    .set_buttons(rfd::MessageButtons::Ok)
                    .show();
            }
        }
    }
}

/// 安装 + 数据根。exe 旁边若仍存在旧 `data/`，core 会在此整体迁移。
fn resolve_installation_and_root(executable: &Path) -> Option<(Installation, PathBuf)> {
    let config = config_dir()
        .map(|dir| load_config(&dir.join("config.json")))
        .unwrap_or_default();
    let installation = resolve_installation(config.game_root.as_deref())?;
    let plan = miyin_core::library::resolve_data_root(
        &installation.root,
        executable,
        config.data_root.as_deref(),
    );
    if plan.migrated || plan.legacy.is_some() {
        eprintln!("[miyin] {}", plan.note);
    }
    Some((installation, plan.root))
}

/// 启动应用。
///
/// 顺序按 `docs/design/storage-and-elevation.md` §2（**普通权限启动，不弹 UAC**）：
/// crash hook → 提权助手分流 → 单实例锁 → 安装发现 → 数据根 → 普通 Tauri 启动。
///
/// 有一条和「白屏」有关的窗口参数：`additionalBrowserArgs` 显式带上了
/// `CalculateNativeWinOcclusion`（关掉 Chromium 的原生窗口遮挡计算 —— 窗口被别的窗口盖住 /
/// 最小化 / 被系统判成「不可见」时，Chromium 会停掉渲染，再回来可能是一片白）。
///
/// 自定义浏览器参数会替换 Wry 的默认值。保留默认的三个选项，再追加遮挡计算选项
/// （见 Wry 的 `with_additional_browser_args` 和 Tauri 的 `additional_browser_args`）。
/// 窗口由 `tauri.conf.json` 按普通配置创建（不写 `create: false`、不手动指定 WebView2
/// profile 目录）；数据根不可写也不阻断启动，写操作出错时由界面按需提权。
pub fn run() {
    // 先装现场记录：下面任何一步 panic，用户和我们都拿得到原因（release 没有控制台）
    install_crash_hook();

    // 提权助手：同一个 exe 的 `--privileged-worker` 模式，不加载 Tauri / WebView2。
    // 不是助手模式时立刻返回 false，继续正常启动（助手不碰单实例锁）。
    if worker::run_if_requested() {
        return;
    }

    // 低完整性目录（安全软件保护区、某些沙箱工作区）里的 exe 会被 Windows 以 Low 完整性
    // 启动：无法写 WebView2 profile，窗口必然无法创建。此处先行给出明确原因。
    #[cfg(windows)]
    if platform::is_low_integrity() {
        let text = "启动器正在以低完整性（Low integrity）运行。\n\n".to_string()
            + "通常是因为程序被解压在受限制的目录（安全软件保护的项目目录、某些沙箱工作区等），"
            + "该权限下 WebView2 无法创建缓存。\n\n请将程序解压到普通文件夹（桌面、D:\\Games 等）"
            + "后运行，不要放在受保护的工作目录中。";
        eprintln!("[miyin] {text}");
        platform::fatal_dialog(&text);
        std::process::exit(1);
    }

    // 单实例：命名内核对象，与数据根是否可写无关。已有实例则将其窗口置于前台；
    // 找不到窗口时才提示并退出。
    if !platform::claim_single_instance() {
        if !platform::focus_existing_window() {
            platform::notify_already_running();
        }
        return;
    }

    let executable =
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("miyin-launcher.exe"));

    // 安装位置 + 数据根（exe 旁的旧 data/ 在此迁移）
    let Some((installation, data_root)) = resolve_installation_and_root(&executable) else {
        return;
    };

    // 数据根固定布局：临时只进 temp，工具与日志在根下。
    let paths = DataPaths::new(data_root);
    if let Err(error) = paths.ensure() {
        eprintln!("[miyin] 数据目录创建失败（{error}）：临时文件写入可能失败");
    }
    // 更新脚本会把启动器从 temp/updates/ 里拉起来，而 temp/ 每次启动都会被清空：
    // 进程的当前目录一旦消失，之后 CreateProcess 拉子进程（7-Zip、游戏）就报「找不到指定的文件」。
    if std::env::current_dir()
        .map(|dir| !dir.is_dir())
        .unwrap_or(true)
    {
        let _ = std::env::set_current_dir(&paths.root);
    }
    match paths.sweep_temp() {
        Ok(0) => {}
        Ok(removed) => eprintln!("[miyin] 清理临时目录：{removed} 项"),
        Err(error) => eprintln!("[miyin] 清理临时目录失败：{error}"),
    }
    match paths.remove_legacy_dirs() {
        0 => {}
        removed => eprintln!("[miyin] 清理旧目录：{removed} 项"),
    }
    // SAFETY: 启动早期、尚未启动其它线程；worker 进程从本进程继承环境。
    unsafe {
        std::env::set_var("MIYIN_TEMP", &paths.temp);
    }
    platform::set_log_dir(paths.logs.clone());

    // 内嵌 7-Zip：解到数据根 tools/，导入 7z/rar 无需系统预装。
    sevenzip::prepare_for_startup(&paths);

    // 绿色版没有安装器 —— 机器上可能未安装 WebView2 运行时，缺失时无法创建窗口。
    // 此处先行补全：边下载边显示进度，成功后继续正常启动，取消或失败则退出
    // （原生进度窗与失败指引都在 webview2_install 里，见 AGENTS.md 第 14.9 节）。
    // 运行时已安装时**不做任何操作**，启动逻辑与普通 Tauri 应用一致。
    #[cfg(windows)]
    {
        match platform::webview2_version() {
            Some(version) => eprintln!("[miyin] WebView2 {version}"),
            None => {
                if let Err(reason) = webview2_install::ensure_runtime(&paths.temp) {
                    eprintln!("[miyin] WebView2 自动补全未完成：{reason}");
                    return;
                }
            }
        }
        // 调试开关：这台机器已经装了运行时，用 MIYIN_WEBVIEW2_DEMO=1 强制再走一遍安装界面
        if webview2_install::demo_mode()
            && let Err(reason) = webview2_install::ensure_runtime(&paths.temp)
        {
            eprintln!("[miyin] WebView2 演示流程未完成：{reason}");
            return;
        }
    }

    let started = tauri::Builder::default()
        .setup(move |app| {
            // 托盘：进程存活期间用户可见并可右键退出 —— 窗口未能创建时（WebView2 失败等）
            // 也不会只剩无界面的后台进程。
            if let Err(error) = setup_tray(app.handle()) {
                eprintln!("[miyin] 托盘创建失败：{error}");
            }

            // 窗口由 Tauri 在建 setup 之前按配置创建；此处若为空，说明 WebView2 未能启动
            // （典型：启动器位于受限制 / 低完整性目录）。直接报错退出，避免留下无界面进程。
            // 注意：`webview_windows()` 中可能有「已注册但窗口未真正创建」的条目，
            // 必须检查 HWND 是否真实存在（受限目录下 WebView2 失败即为此状态）。
            // macOS 无 HWND 这一层，窗口列表非空即视为创建成功。
            #[cfg(windows)]
            let window_visible = app
                .webview_windows()
                .values()
                .any(|window| window.hwnd().is_ok());
            #[cfg(not(windows))]
            let window_visible = !app.webview_windows().is_empty();
            if !window_visible {
                #[cfg(windows)]
                let message = "窗口未能创建：WebView2 无法启动。\n\n".to_string()
                    + "常见原因：启动器位于受限制的目录（例如被安全软件保护的项目目录），"
                    + "WebView2 无法创建缓存。请将程序解压到普通文件夹（桌面、Games 目录等）后重试；"
                    + "或确认系统已安装 WebView2 运行时。";
                #[cfg(not(windows))]
                let message = "窗口未能创建，请重启启动器；若反复出现请附上 logs 目录里的日志反馈。".to_string();
                return Err(std::io::Error::other(message).into());
            }

            // 配置留在用户配置目录（app_config_dir），不放进数据根：查看界面始终无需提权
            let config_path = app
                .path()
                .app_config_dir()
                .map(|dir| dir.join("config.json"))
                .unwrap_or_else(|_| PathBuf::from("miyin-config.json"));

            // 让它不像浏览器：关掉 WebView2 自己的浏览器加速键（见 tame_webview）
            #[cfg(windows)]
            for (label, window) in app.webview_windows() {
                if let Err(error) = window.with_webview(|webview| platform::tame_webview(&webview)) {
                    eprintln!("[miyin] 未取得 webview（{label}）：{error}；浏览器快捷键改由页面内拦截兜底");
                }
            }

            // 迁移数据可能跨盘，在后台准备并通过 boot_ready 通知界面。
            app.manage(BootStatus::default());
            app.manage(commands::browser::BrowserState::default());
            app.manage(commands::hotkeys::HotkeyAssets::default());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // 这个线程上的 panic 不弹原生框：原因会走 boot_ready 显示在界面上
                PANIC_QUIET.with(|quiet| quiet.set(true));

                match std::panic::catch_unwind(move || {
                    AppState::bootstrap(installation, paths, config_path)
                }) {
                    Ok(state) => {
                        handle.manage(state);
                    }
                    Err(payload) => {
                        let text = panic_text(&*payload);
                        eprintln!("[miyin] 启动失败：{text}");
                        mark_boot_failed(&handle, text);
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot_ready,
            take_mount_warnings,
            dev::dev_scan,
            settings::merge_status,
            settings::merge_apply,
            dev::dev_export,
            dev::dev_pick_doc,
            dev::dev_pick_export_path,
            dev::list_installed_campaigns,
            dev::dev_history,
            dev::dev_forget_commit,
            dev::dev_commit,
            dev::dev_diff,
            dev::dev_patch_pick_index,
            dev::dev_patch_pick_source,
            dev::dev_patch_list_source_children,
            dev::dev_patch_read_ignore,
            dev::dev_patch_write_ignore,
            dev::dev_patch_pick_inputs,
            dev::dev_patch_initialize,
            dev::dev_patch_load,
            dev::dev_patch_preview,
            dev::dev_patch_export,
            dev::dev_patch_plan_aggregate,
            dev::dev_patch_export_aggregate,
            dev::dev_patch_pick_output_directory,
            dev::dev_patch_scan_output_directory,
            dev::dev_patch_export_to_directory,
            saves::list_saves,
            saves::save_isolation,
            saves::set_save_isolation,
            saves::save_current_saves,
            saves::save_into_profile,
            saves::saves_targets,
            saves::save_group_files,
            saves::move_save_file,
            saves::move_save_to_key,
            saves::scan_saves,
            saves::switch_save_profile,
            saves::assign_save_profile,
            saves::backup_saves,
            saves::restore_saves,
            saves::list_save_backups,
            hotkeys::list_hotkey_profiles,
            hotkeys::read_hotkey_profile,
            hotkeys::update_hotkey_profile,
            hotkeys::restore_hotkey_profile,
            hotkeys::list_campaign_hotkeys,
            hotkeys::list_campaign_units,
            hotkeys::hotkey_defaults,
            hotkeys::hotkey_icons,
            hotkeys::release_hotkey_assets,
            hotkeys::update_campaign_hotkeys,
            campaign::preview_activation,
            campaign::activation_conflicts,
            campaign::deactivate_all_campaigns,
            dev::dev_pick_directory,
            dev::dev_read_file,
            settings::detect_installation,
            settings::set_installation,
            settings::data_root_path,
            settings::pick_data_root,
            settings::set_data_root,
            settings::pick_custom_wallpaper,
            settings::load_custom_wallpaper,
            campaign::library_root,
            campaign::list_slots,
            campaign::export_variant,
            campaign::preview_export_variant,
            campaign::pick_export_path,
            settings::app_version,
            settings::install_miyin_cursor,
            settings::network_settings,
            settings::set_network_settings,
            settings::detected_proxy,
            settings::check_update,
            settings::download_update,
            settings::apply_update,
            ui::open_url,
            ui::latest_sc2_video,
            commands::browser::bilibili_show,
            commands::browser::bilibili_hide,
            commands::browser::bilibili_navigate,
            commands::browser::bilibili_back,
            commands::browser::bilibili_forward,
            commands::browser::bilibili_reload,
            commands::browser::bilibili_refresh_login,
            commands::browser::bilibili_state,
            commands::browser::bilibili_open_mini,
            commands::browser::player_video_show,
            patch::list_patches,
            patch::list_bindings,
            patch::list_available_patches,
            patch::import_patch,
            patch::incremental::inspect_incremental_patch,
            patch::incremental::preview_incremental_patch,
            patch::incremental::apply_incremental_patch,
            patch::incremental::list_incremental_patch_backups,
            patch::incremental::rollback_incremental_patch,
            patch::incremental::delete_incremental_patch_backup,
            patch::auto_bind_patches,
            patch::bind_patch,
            patch::unbind_patch,
            patch::configure_patch,
            patch::update_patch,
            patch::export_patch,
            patch::delete_patch,
            patch::preview_composition,
            campaign::inspect_package,
            campaign::prepare_import,
            campaign::import_package,
            campaign::activate_variant,
            campaign::variant_maps,
            campaign::variant_mods,
            campaign::set_mounted_mods,
            campaign::set_main_map,
            campaign::main_map_choice,
            campaign::open_map_in_editor,
            commands::author_notes::variant_author_notes,
            commands::author_notes::variant_game_commands,
            campaign::variant_doc,
            mods::list_library_mods,
            mods::list_standalone_mods,
            settings::list_tools,
            settings::ensure_tool,
            window::window_minimize,
            window::window_toggle_maximize,
            window::window_close,
            window::window_is_maximized,
            settings::tool_releases,
            settings::install_tool,
            settings::uninstall_tool,
            settings::open_tool_repo,
            mods::pick_mod_source,
            mods::preview_mod,
            mods::import_mod,
            mods::update_mod,
            mods::edit_mod,
            mods::remove_mod,
            mods::export_mod,
            mods::export_mods,
            mods::compare_mods,
            mods::set_mod_enabled,
            mods::list_game_mods,
            campaign::read_doc,
            campaign::update_variant,
            campaign::delete_variant,
            versions::list_variant_versions,
            versions::preview_variant_version,
            versions::manage_variant_version,
            campaign::launch_game,
            companion::companion_open,
            companion::companion_show,
            companion::companion_panel_info,
            companion::companion_panel_action,
            companion::companion_stop,
            companion::companion_running,
            companion::quit_launcher,
            companion::hide_launcher,
            dev::dev_cancel_export,
            campaign::launch_game_with_map,
            settings::resolve_site_url,
            campaign::update_variant_from_package,
            ui::reveal_path,
            campaign::package_groups,
            campaign::pick_package,
            campaign::pick_package_folder,
            settings::pick_game_directory,
            ui::campaign_cover,
            ui::variant_cover,
            worker::request_privileged_worker,
            worker::privileged_op,
            native_panel::native_launcher_open,
            native_panel::native_launcher_spawn,
            native_panel::native_launcher_stop,
            sevenzip::diagnose_sevenzip,
            sevenzip::repair_sevenzip,
            scnexus::list_scnexus_campaigns,
            scnexus::convert_scnexus_campaign,
            platform_caps::get_platform_capabilities,
        ])
        .build(tauri::generate_context!());

    let app = match started {
        Ok(app) => app,
        // 启动失败时不能「窗口消失、进程残留」：弹原生框说明原因后退出。
        Err(error) => {
            #[cfg(windows)]
            let text = format!(
                "弥音启动器启动失败：{error}\n\n常见原因：\n\
                 1. 启动器位于受限制的目录（例如被安全软件保护的项目目录），WebView2 无法创建缓存；\n\
                    请将程序解压到普通文件夹（桌面、Games 目录等）后重试。\n\
                 2. 缺少 WebView2 运行时：正常情况下启动器会自动安装，安装完成后重新启动即可。\n\n\
                 日志：程序同目录下的 {CRASH_LOG}（若存在）"
            );
            #[cfg(not(windows))]
            let text = format!(
                "弥音启动器启动失败：{error}\n\n日志：程序同目录下的 {CRASH_LOG}（若存在）"
            );
            eprintln!("[miyin] {text}");
            platform::fatal_dialog(&text);
            std::process::exit(1);
        }
    };

    // 面板后端运行在独立进程中，窗口只是视图：关闭窗口仅将主界面置于前台。
    // 退出前检查是否仍有面板运行 —— 有则交由界面决定，没有则直接退出。
    app.run(|handle, event| match event {
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } => {
            if let Some(state) = handle.try_state::<AppState>() {
                state.companion.window_closed(handle, &label);
            }
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            let has_panels = handle
                .try_state::<AppState>()
                .is_some_and(|state| !state.companion.snapshot().is_empty());
            if has_panels {
                api.prevent_close();
                request_quit(handle);
            }
        }
        _ => {}
    });
}

/// 退出启动器：仍有面板后端运行时交界面确认，否则直接退出。
fn request_quit(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let running = state.companion.snapshot();
        if !running.is_empty() {
            show_main_window(app);
            let _ = app.emit(commands::companion::QUIT_BLOCKED_EVENT, running);
            return;
        }
        state.companion.stop_all(app);
    }
    app.exit(0);
}

/// 托盘图标与右键菜单（显示主界面 / 退出启动器）。
///
/// 托盘是进程存活的可见标志：窗口被系统或 WebView2 销毁后，用户仍可右键退出，
/// 不会留下只能通过任务管理器结束的后台进程。
fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::with_id(app, "show", "显示主界面", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出启动器", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("miyin-tray")
        .tooltip("弥音启动器")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "quit" => request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 显示主窗口并置于前台（托盘左键 / 菜单「显示主界面」）。
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    } else {
        eprintln!("[miyin] 主窗口不存在");
    }
}
