//! 内嵌 7-Zip（LGPL-2.1+）：导入压缩包时不再依赖用户机器上装没装 7-Zip，
//! 「工具」里的解压界面也直接用 7-Zip 自己的窗口（嵌入到启动器窗口里）。
//!
//! 资产放在 src-tauri/assets/7zip/，构建时 include_bytes! 进 exe；运行时先解到
//! `<数据根>/tools/7zip-<版本>/`，写不进去再依次退到 %LOCALAPPDATA% 与 %TEMP% 下的同名目录，
//! 并通过 MIYIN_7Z 告诉 core 用哪个 7z.exe。
//!
//! **每次启动都验一遍**（文件在 + `7z i` 跑得起来），不只看 .ready：被杀毒软件
//! 隔离掉的副本会在下一次启动时自动重新解出来。三个候选都失败才报错，报错里带上每个
//! 候选的失败原因与日志路径。**不找系统装的 7-Zip** —— 内嵌的这份必须自己保证可用，
//! 否则「程序坏了」会被伪装成「用户没装 7-Zip」（AGENTS 14.8）。
//!
//! 许可：7-Zip 是 LGPL-2.1+，随包附带 License.txt。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use miyin_core::library::DataPaths;

const VERSION: &str = "2605";
/// `7z i` 正常几十毫秒就结束；等这么久还没退出就算跑不起来。
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// 启动时定下的数据路径（7-Zip 解到 `<数据根>/tools`）。
static PATHS: OnceLock<DataPaths> = OnceLock::new();
/// 解压工具日志：`<数据根>/logs/sevenzip.log`。
static LOG: OnceLock<PathBuf> = OnceLock::new();

/// 解压工具窗口的调试日志（release 没控制台，出问题只能靠它）。
fn log_line(text: &str) {
    let fallback = std::env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join("net.miyin.launcher")
            .join("sevenzip-tool.log")
    });
    // 数据根写不进去时日志也落不下来：再兜底写一份到 %LOCALAPPDATA%，至少留得下原因。
    for path in LOG.get().cloned().into_iter().chain(fallback) {
        if append_line(&path, text) {
            return;
        }
    }
}

/// 往 `path` 末尾追加一行；目录 / 文件写不了就返回 false，由调用方换下一个位置。
fn append_line(path: &Path, text: &str) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return false;
    };
    use std::io::Write;
    writeln!(file, "{text}").is_ok()
}

struct Asset {
    name: &'static str,
    bytes: &'static [u8],
}

const ASSETS: &[Asset] = &[
    Asset {
        name: "7z.exe",
        bytes: include_bytes!("../assets/7zip/7z.exe"),
    },
    Asset {
        name: "7z.dll",
        bytes: include_bytes!("../assets/7zip/7z.dll"),
    },
    Asset {
        name: "7zFM.exe",
        bytes: include_bytes!("../assets/7zip/7zFM.exe"),
    },
    Asset {
        name: "7zG.exe",
        bytes: include_bytes!("../assets/7zip/7zG.exe"),
    },
    Asset {
        name: "License.txt",
        bytes: include_bytes!("../assets/7zip/License.txt"),
    },
    Asset {
        name: "readme.txt",
        bytes: include_bytes!("../assets/7zip/readme.txt"),
    },
    Asset {
        name: "Lang/zh-cn.txt",
        bytes: include_bytes!("../assets/7zip/Lang/zh-cn.txt"),
    },
];

#[derive(Clone)]
pub(crate) struct SevenZip {
    pub console: PathBuf,
    pub gui: PathBuf,
}

/// 首次调用时把内嵌的 7-Zip 解出来；之后复用。
pub(crate) fn ensure() -> Result<SevenZip, String> {
    static CACHE: OnceLock<Result<SevenZip, String>> = OnceLock::new();
    CACHE.get_or_init(prepare).clone()
}

/// 解压工具的候选目录：**都是我们自己的位置**，按「可写概率」从高到低。
///
/// 数据根（游戏目录同级）常因权限或只读盘写不进去，所以一层层往下退到用户目录与临时目录；
/// 不找系统装的 7-Zip，理由见模块注释。
fn candidates(paths: &DataPaths) -> Vec<PathBuf> {
    let suffix = format!("7zip-{VERSION}");
    let mut list = vec![paths.tools.join(&suffix)];
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        list.push(
            PathBuf::from(base)
                .join("net.miyin.launcher")
                .join("tools")
                .join(&suffix),
        );
    }
    list.push(
        std::env::temp_dir()
            .join("net.miyin.launcher")
            .join("tools")
            .join(&suffix),
    );
    list
}

/// 依次试候选目录，返回第一个就绪的 `(目录, 7z.exe)`；全失败时带回每个目录的原因。
///
/// 解压与自检由调用方注入：这样「第一个目录不可写就选第二个」可以脱离磁盘测。
fn pick(
    candidates: &[PathBuf],
    mut attempt: impl FnMut(&Path) -> Result<PathBuf, String>,
) -> Result<(PathBuf, PathBuf), Vec<String>> {
    let mut errors = Vec::new();
    for dir in candidates {
        match attempt(dir) {
            Ok(console) => return Ok((dir.clone(), console)),
            Err(error) => errors.push(format!("{}：{error}", dir.display())),
        }
    }
    Err(errors)
}

fn prepare() -> Result<SevenZip, String> {
    let Some(paths) = PATHS.get() else {
        return Err("启动流程没有给出数据根，无法解出内置 7-Zip".to_string());
    };
    match pick(&candidates(paths), attempt_into) {
        Ok((dir, console)) => {
            // SAFETY: 启动早期调用（起线程 / Tauri 之前），没有并发读环境变量。
            unsafe {
                std::env::set_var("MIYIN_7Z", &console);
            }
            log_line(&format!("内嵌 7-Zip 就绪：{}", console.display()));
            Ok(SevenZip {
                console,
                gui: dir.join("7zFM.exe"),
            })
        }
        Err(errors) => {
            for error in &errors {
                log_line(&format!("内嵌 7-Zip 候选不可用：{error}"));
            }
            let message = failure_message(&errors);
            log_line(&message);
            Err(message)
        }
    }
}

/// 全失败时给用户的那句话：试过哪些目录、日志在哪、下一步能做什么。
fn failure_message(errors: &[String]) -> String {
    let log = LOG
        .get()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "数据根下的 logs/sevenzip.log".to_string());
    format!(
        "已尝试的目录：{}。日志：{log}。可把启动器放到普通文件夹（桌面等用户目录）运行，\
         并在杀毒软件中把启动器与日志目录加入白名单，然后重新启动启动器",
        errors.join("；")
    )
}

/// 解出 + 自检；同一目录失败就整体删掉重来一次，仍失败才把原因交给调用方换下一个候选。
///
/// 杀毒软件可能在文件写完的瞬间把它清掉或锁住，所以第二步连 .ready 与半套文件一起
/// 删干净 —— 半个副本留下来，下一次启动会误以为它是好的。
fn attempt_into(dir: &Path) -> Result<PathBuf, String> {
    match extract_into(dir).and_then(|console| probe(&console)) {
        Ok(console) => Ok(console),
        Err(first) => {
            // 只摘掉就绪标记、不删目录：缺文件的副本会被整体重写，而完好的老副本
            // 不会因为一次误判（杀软扫描导致 5 秒超时）被我们连根删掉。
            let _ = std::fs::remove_file(dir.join(".ready"));
            extract_into(dir)
                .and_then(|console| probe(&console))
                .map_err(|second| format!("{first}；重解一次仍失败：{second}"))
        }
    }
}

/// 解出来的这份真能跑吗：7z.dll 在、`7z i` 能退出（超时算失败）。
///
/// 文件在 ≠ 能用：被杀软隔离时可能只剩一个启动就被拦下的壳。
fn probe(console: &Path) -> Result<PathBuf, String> {
    if !console.with_file_name("7z.dll").is_file() {
        return Err("7z.dll 不在解压目录里".to_string());
    }
    let mut command = Command::new(console);
    command
        .arg("i")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    miyin_core::platform::hide_console(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("7z.exe 起不来：{error}"))?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(console.to_path_buf()),
            Ok(Some(status)) => return Err(format!("7z i 退出码 {status}")),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("7z i 超时".to_string());
            }
            Err(error) => return Err(format!("等待 7z.exe 失败：{error}")),
        }
    }
}

/// 把内嵌的 7-Zip 解到 `dir`；写不进去（只读 / 权限不足）时返回原因，由调用方换下一个候选。
fn extract_into(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
    let marker = dir.join(".ready");
    let missing = !marker.is_file();

    for asset in ASSETS {
        let path = dir.join(asset.name);
        if path.is_file() && !missing {
            continue;
        }
        // 资源里有 Lang/zh-cn.txt 这种带子目录的：std::fs::write 不会替我们建目录，
        // 少了这一步最后一个资源永远写不进去，整个解压都算失败。
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败：{e}"))?;
        }
        std::fs::write(&path, asset.bytes).map_err(|e| format!("写 {} 失败：{e}", asset.name))?;
    }
    let _ = std::fs::write(&marker, VERSION.as_bytes());

    let console = dir.join("7z.exe");
    if !console.is_file() || !dir.join("7zFM.exe").is_file() {
        return Err("内嵌 7-Zip 解压失败".to_string());
    }
    Ok(console)
}

/// 启动入口里调用：失败只记日志，不拦启动（拿不到 7-Zip 时导入才会报错）。
pub(crate) fn prepare_for_startup(paths: &DataPaths) {
    let _ = PATHS.set(paths.clone());
    let _ = LOG.set(paths.logs.join("sevenzip.log"));
    match ensure() {
        Ok(zip) => eprintln!("[miyin] 内嵌 7-Zip：{}", zip.console.display()),
        Err(error) => eprintln!("[miyin] 内嵌 7-Zip 不可用：{error}"),
    }
}

/// 顶栏高度（与 UI 的 --header-height 一致）：7-Zip 只占它下面的区域。
const TOPBAR_HEIGHT: f64 = 48.0;

/// 当前嵌进主窗口的 7-Zip 子窗口（子窗口句柄, 顶栏像素高度）。None = 没开。
static TOOL_CHILD: std::sync::Mutex<Option<(isize, i32)>> = std::sync::Mutex::new(None);

/// 打开「解压工具」：把 7-Zip 文件管理器窗口嵌进主窗口**顶栏下方**的区域。
///
/// 顶栏（我们的标题栏 / 导航）继续由 WebView2 渲染；WebView2 用窗口区域裁到只剩顶栏，
/// 这样 7-Zip 的 DirectComposition 不会把顶栏盖掉。关闭时恢复整块 webview。
#[tauri::command(async)]
pub(crate) fn open_sevenzip(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;

    log_line("open_sevenzip: start");
    ensure().map_err(|error| {
        log_line(&format!("open_sevenzip: ensure failed: {error}"));
        error
    })?;

    let Some(main) = app.get_webview_window("main") else {
        return Err("主窗口尚未就绪".to_string());
    };
    let host = main
        .hwnd()
        .map_err(|error| {
            log_line(&format!("open_sevenzip: no main hwnd: {error}"));
            format!("拿不到主窗口句柄：{error}")
        })?
        .0 as isize;
    let top = (TOPBAR_HEIGHT * main.scale_factor().unwrap_or(1.0)).round() as i32;

    // 已经开着：重新铺一下并保持顶栏裁剪
    if let Ok(mut slot) = TOOL_CHILD.lock() {
        if let Some((child, top)) = *slot {
            if is_window(child) {
                place_overlay(host, child, top);
                clip_webview(host, top);
                return Ok(());
            }
            *slot = None;
        }
    }

    let gui = ensure()?.gui;
    let app_handle = app.clone();
    std::thread::spawn(move || embed_gui(app_handle, host, top, gui));
    Ok(())
}

/// 关闭 7-Zip（顶栏「退出 7-Zip」按钮用）：只发 WM_CLOSE，收尾交给监控线程。
#[tauri::command(async)]
pub(crate) fn close_sevenzip() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

        if let Ok(slot) = TOOL_CHILD.lock() {
            if let Some((child, _)) = *slot {
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(child as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    Ok(())
}

/// 后台线程：拉起 7zFM，SetParent 到顶栏下方，并跟随窗口尺寸。
fn embed_gui(app: tauri::AppHandle, host: isize, top: i32, gui: PathBuf) {
    use tauri::Emitter;

    let mut child = match Command::new(&gui)
        .current_dir(gui.parent().unwrap_or(Path::new(".")))
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            log_line(&format!("embed: spawn failed: {error}"));
            return;
        }
    };
    log_line(&format!("embed: spawned pid={}", child.id()));

    let pid = child.id();
    let gui_hwnd = match wait_for_window(pid, 50) {
        Some(hwnd) => hwnd,
        None => {
            log_line("embed: 7-Zip window not found");
            let _ = child.kill();
            return;
        }
    };

    if !embed_window(host, gui_hwnd) {
        log_line("embed: SetParent failed");
    } else {
        log_line("embed: SetParent ok");
        place_overlay(host, gui_hwnd, top);
        clip_webview(host, top);
        if let Ok(mut slot) = TOOL_CHILD.lock() {
            *slot = Some((gui_hwnd, top));
        }
        let _ = app.emit("sevenzip://open", true);
    }

    loop {
        if !is_window(host) {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => break,
        }
        place_overlay(host, gui_hwnd, top);
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    restore_webview(host);
    if let Ok(mut slot) = TOOL_CHILD.lock() {
        *slot = None;
    }
    let _ = app.emit("sevenzip://open", false);
    log_line("embed: closed");
}

/// 找宿主窗口里某个类名的子窗口（WebView2 宿主叫 WRY_WEBVIEW）。
#[cfg(windows)]
fn find_child_class(host: isize, class: &str) -> Option<isize> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW};
    use windows::core::BOOL;

    struct Search<'a> {
        class: &'a str,
        found: Option<isize>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            let mut buffer = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut buffer);
            let name = String::from_utf16_lossy(&buffer[..len.max(0) as usize]);
            if name == search.class {
                search.found = Some(hwnd.0 as isize);
                return BOOL(0);
            }
            BOOL(1)
        }
    }

    let mut search = Search { class, found: None };
    unsafe {
        let _ = EnumChildWindows(
            Some(HWND(host as *mut _)),
            Some(callback),
            LPARAM(&mut search as *mut _ as isize),
        );
    }
    search.found
}

#[cfg(not(windows))]
fn find_child_class(_host: isize, _class: &str) -> Option<isize> {
    None
}

/// 把 webview 裁到只剩顶栏：WebView2 的 DirectComposition 会盖住 7-Zip，
/// 裁掉顶栏以下的部分之后，7-Zip 只在下方区域显示，顶栏仍由我们的页面渲染。
#[cfg(windows)]
fn clip_webview(host: isize, top: i32) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    let Some(webview) = find_child_class(host, "WRY_WEBVIEW") else {
        log_line("embed: WRY_WEBVIEW not found");
        return;
    };
    let mut rect = RECT::default();
    unsafe {
        if GetClientRect(HWND(host as *mut _), &mut rect).is_err() {
            return;
        }
        let width = rect.right - rect.left;
        let region = CreateRectRgn(0, 0, width, top);
        if region.is_invalid() {
            log_line("embed: CreateRectRgn failed");
            return;
        }
        // 区域交给系统，成功后 windows 自己负责释放。
        let _ = SetWindowRgn(HWND(webview as *mut _), Some(region), true);
        log_line("embed: webview clipped to topbar");
    }
}

#[cfg(not(windows))]
fn clip_webview(_host: isize, _top: i32) {}

/// 恢复 webview 的整块区域。
#[cfg(windows)]
fn restore_webview(host: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::SetWindowRgn;

    if let Some(webview) = find_child_class(host, "WRY_WEBVIEW") {
        unsafe {
            let _ = SetWindowRgn(HWND(webview as *mut _), None, true);
        }
        log_line("embed: webview region restored");
    }
}

#[cfg(not(windows))]
fn restore_webview(_host: isize) {}

/// 等 7zFM 的主窗口（类名 7-Zip::FM）出现，最多约 5 秒。
fn wait_for_window(pid: u32, tries: usize) -> Option<isize> {
    for _ in 0..tries {
        if let Some(hwnd) = find_window(pid) {
            return Some(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    None
}

#[cfg(windows)]
fn find_window(_pid: u32) -> Option<isize> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId,
    };
    use windows::core::BOOL;

    struct Search {
        pid: u32,
        found: Option<isize>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            let mut owner = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner != search.pid {
                return BOOL(1);
            }
            let mut class = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut class);
            let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if name == "7-Zip::FM" {
                search.found = Some(hwnd.0 as isize);
                return BOOL(0);
            }
            BOOL(1)
        }
    }

    let mut search = Search {
        pid: _pid,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

#[cfg(not(windows))]
fn find_window(_pid: u32) -> Option<isize> {
    None
}

#[cfg(windows)]
fn embed_window(host: isize, child: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongW, HWND_TOP, SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SetParent, SetWindowLongW, SetWindowPos, ShowWindow, WS_CAPTION, WS_CHILD,
        WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
    };

    let host = HWND(host as *mut _);
    let child = HWND(child as *mut _);
    unsafe {
        let style = GetWindowLongW(child, GWL_STYLE);
        let cleaned = style
            & !(WS_POPUP.0 as i32
                | WS_CAPTION.0 as i32
                | WS_THICKFRAME.0 as i32
                | WS_MINIMIZEBOX.0 as i32
                | WS_MAXIMIZEBOX.0 as i32
                | WS_SYSMENU.0 as i32);
        let new_style = cleaned | WS_CHILD.0 as i32 | WS_VISIBLE.0 as i32;
        SetWindowLongW(child, GWL_STYLE, new_style);
        if SetParent(child, Some(host)).is_err() {
            return false;
        }
        let _ = SetWindowPos(
            child,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
        );
        let _ = ShowWindow(child, SW_SHOW);
        true
    }
}

#[cfg(not(windows))]
fn embed_window(_host: isize, _child: isize) -> bool {
    false
}

/// 把 7-Zip 子窗口铺到顶栏下方，并保持在最上层子窗口位置。
#[cfg(windows)]
fn place_overlay(host: isize, child: isize, top: i32) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
    };

    let host = HWND(host as *mut _);
    let child = HWND(child as *mut _);
    let mut rect = RECT::default();
    unsafe {
        if GetClientRect(host, &mut rect).is_err() {
            return;
        }
        let width = rect.right - rect.left;
        let height = (rect.bottom - rect.top - top).max(0);
        let _ = SetWindowPos(
            child,
            Some(HWND_TOP),
            0,
            top,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
fn place_overlay(_host: isize, _child: isize, _top: i32) {}

#[cfg(windows)]
fn is_window(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    unsafe { IsWindow(Some(HWND(hwnd as *mut _))).as_bool() }
}

#[cfg(not(windows))]
fn is_window(_hwnd: isize) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_creates_the_subdirectory_nested_assets_need() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = dir.path().join(format!("7zip-{VERSION}"));
        let console = extract_into(&target).expect("内嵌资产应当整个解开");
        assert!(console.is_file());
        assert!(
            target.join("Lang").join("zh-cn.txt").is_file(),
            "Lang 子目录要先建出来，否则最后一个资源写不进去"
        );
    }

    /// 端到端：解出来的这份真的能跑。资产是 Windows 可执行文件，只在 Windows 上有意义。
    #[cfg(windows)]
    #[test]
    fn the_extracted_copy_actually_runs() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = dir.path().join(format!("7zip-{VERSION}"));
        attempt_into(&target).expect("解出来并能跑起来");
    }

    #[test]
    fn an_unwritable_candidate_falls_through_to_the_next_one() {
        let list = vec![
            PathBuf::from("data/tools/7zip-2605"),
            PathBuf::from("temp/tools/7zip-2605"),
        ];
        let (dir, console) = pick(&list, |dir| {
            if dir.starts_with("data") {
                Err("建目录失败：拒绝访问".to_string())
            } else {
                Ok(dir.join("7z.exe"))
            }
        })
        .expect("第一个不可写就该用第二个");
        assert_eq!(dir, list[1]);
        assert!(console.ends_with("7z.exe"));
    }

    #[test]
    fn every_candidate_reason_is_kept_for_the_log() {
        let list = vec![PathBuf::from("a"), PathBuf::from("b")];
        let errors = pick(&list, |dir| Err(format!("{} 写不进去", dir.display())))
            .expect_err("全失败要报出来");
        assert_eq!(errors.len(), 2);
        assert!(
            errors[0].starts_with("a："),
            "要带上是哪个目录：{}",
            errors[0]
        );
        assert!(errors[1].starts_with("b："));
    }
}
