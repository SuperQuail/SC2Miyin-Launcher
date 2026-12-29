//! 把战役自带的原生启动器托管进我们自己的窗口：窗口外壳（顶栏与窗口按钮）由
//! native.html 渲染，顶栏以下整块让给它的原生窗口。
//!
//! 做法与 sevenzip.rs 的「解压工具」一致：SetParent 收进宿主窗口，再用 SetWindowRgn
//! 把 WebView2 裁到只剩顶栏（DirectComposition 会盖住普通子窗口）。区别是这里的宿主
//! 是一个独立窗口，不是主界面。
//!
//! TODO: 与 sevenzip.rs 的覆盖层逻辑合并成一个 overlay 模块 —— 现在为了先验证效果
//! 复制了一份，方案定下来之后再抽。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;

/// 顶栏高度（与 UI 的 --header-height 一致）。
const TOPBAR_HEIGHT: f64 = 48.0;
const LABEL: &str = "native-panel";

/// 当前托管的子窗口句柄（0 = 没有）。
static CHILD: AtomicIsize = AtomicIsize::new(0);
static CHILD_PID: Mutex<Option<u32>> = Mutex::new(None);

/// 独立进程启动器的 pid（不托管时记下来，好让「结束」找得到它）。
static STANDALONE: Mutex<Option<u32>> = Mutex::new(None);

/// 从索引里找出这个版本声明的 exe 式启动器（路径已按版本目录解析过）。
fn launcher_of(
    state: &AppState,
    campaign_id: &str,
    variant_id: &str,
) -> Result<
    (
        PathBuf,
        String,
        PathBuf,
        miyin_core::companion::CompanionExtension,
    ),
    String,
> {
    let index = state.library.index();
    let slot = index
        .slots
        .get(campaign_id)
        .ok_or_else(|| "未找到此战役".to_string())?;
    let variant = slot
        .variants
        .iter()
        .find(|variant| variant.id == variant_id)
        .ok_or_else(|| "未找到此版本".to_string())?;
    if slot.active.as_deref() != Some(variant_id) {
        return Err("请先启用该版本后再打开自定义启动器".to_string());
    }
    let root = state.library.slot_dir(campaign_id).join(variant_id);
    // 版本目录里的 metadata.json 只有指针（version / manifest），exe 与 title 是**导入时**
    // 从 package.json 回填进索引的 —— 两处都要看，缺一个就会「按钮在、点了说没有」。
    let mut extension = miyin_core::companion::read_extension(&root)
        .map_err(|error| error.to_string())?
        .or_else(|| variant.companion.clone())
        .ok_or_else(|| "该版本没有自带自定义启动器".to_string())?;
    if let Some(indexed) = &variant.companion {
        if extension.exe.is_none() {
            extension.exe = indexed.exe.clone();
        }
        if extension.title.is_none() {
            extension.title = indexed.title.clone();
        }
        if extension.launch.is_none() {
            extension.launch = indexed.launch.clone();
        }
    }
    let relative = extension
        .exe
        .as_deref()
        .ok_or_else(|| "该版本没有自带 exe 式自定义启动器".to_string())?;
    let path = miyin_core::safety::ensure_within(&root, &root.join(relative))
        .map_err(|error| format!("启动器路径无效：{error}"))?;
    if !path.is_file() {
        return Err(format!("未找到启动器：{}", path.display()));
    }
    let title = extension
        .title
        .clone()
        .unwrap_or_else(|| variant.name.clone());
    if let Some(installation) = state
        .installation
        .lock()
        .map_err(crate::lock_error)?
        .as_ref()
    {
        miyin_core::library::activation::switch_saves(
            &state.library,
            installation,
            campaign_id,
            Some(variant_id),
        )
        .map_err(|e| e.to_string())?;
        miyin_core::library::activation::prepare_variant_hotkeys(
            &state.library,
            installation,
            campaign_id,
            Some(variant_id),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok((path, title, root, extension))
}

/// 打开托管窗口：外壳是我们的，内容是它原本的 exe。
#[tauri::command(async)]
pub(crate) fn native_launcher_open(
    app: AppHandle,
    state: State<'_, AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    let (exe, title, root, extension) = launcher_of(&state, &campaign_id, &variant_id)?;
    let game = crate::require_installation(&state).ok().map(|it| it.root);
    let envs = prepare_launch(&root, &extension, game.as_deref());
    open_native_panel(app, exe, title, envs)
}

/// 独立进程：只启动它自己的程序，不托管。
#[tauri::command(async)]
pub(crate) fn native_launcher_spawn(
    state: State<'_, AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    let (exe, _title, root, extension) = launcher_of(&state, &campaign_id, &variant_id)?;
    let game = crate::require_installation(&state).ok().map(|it| it.root);
    let envs = prepare_launch(&root, &extension, game.as_deref());
    let mut command = Command::new(&exe);
    command.current_dir(exe.parent().unwrap_or(Path::new(".")));
    for (key, value) in &envs {
        command.env(key, value);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    miyin_core::platform::hide_console(&mut command);
    let child = command
        .spawn()
        .map_err(|error| format!("启动自定义启动器失败：{error}"))?;
    if let Ok(mut slot) = STANDALONE.lock() {
        *slot = Some(child.id());
    }
    Ok(())
}

/// 结束启动器子进程：托管与独立进程两条路一起收。
#[tauri::command(async)]
pub(crate) fn native_launcher_stop(app: AppHandle) -> Result<(), String> {
    if let Some(pid) = STANDALONE.lock().ok().and_then(|slot| *slot) {
        kill_tree(pid);
        if let Ok(mut slot) = STANDALONE.lock() {
            *slot = None;
        }
    }
    close_native_panel(app)
}

/// 打开托管窗口：外壳是我们的，内容是它原本的 exe。
fn open_native_panel(
    app: AppHandle,
    exe: PathBuf,
    title: String,
    envs: Vec<(String, String)>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_focus();
        return Ok(());
    }

    eprintln!("[miyin] 托管窗口：开始创建 {title}");
    let target = WebviewUrl::App("native.html".into());
    let mut builder = WebviewWindowBuilder::new(&app, LABEL, target)
        .title(title)
        .inner_size(1280.0, 860.0)
        .min_inner_size(720.0, 480.0)
        .decorations(false);
    // 第二个 webview 必须与主窗口用同一套 additionalBrowserArgs，否则 WebView2 起不来
    if let Some(args) = app
        .config()
        .app
        .windows
        .iter()
        .find_map(|window| window.additional_browser_args.clone())
    {
        builder = builder.additional_browser_args(&args);
    }
    let window = builder
        .build()
        .map_err(|error| format!("托管窗口创建失败：{error}"))?;
    // 与 companion 窗口一致：build 之后必须显式显示，否则句柄一直拿不到
    window
        .show()
        .map_err(|error| format!("托管窗口显示失败：{error}"))?;
    let _ = window.set_focus();

    // 窗口是异步建出来的：句柄要等一会儿，立刻取会报 the underlying handle is not available
    std::thread::spawn(move || {
        let Some(host) = wait_handle(&window) else {
            eprintln!("[miyin] 托管窗口：未取得窗口句柄");
            let _ = app.emit_to(LABEL, "native://failed", "托管窗口未能创建".to_string());
            return;
        };
        eprintln!("[miyin] 托管窗口：句柄 {host:x}");
        let top = (TOPBAR_HEIGHT * window.scale_factor().unwrap_or(1.0)).round() as i32;
        embed(app, host, top, exe, envs);
    });
    Ok(())
}

/// 关闭托管窗口：先结束子进程再关窗口，顺序反了会留下没有界面的进程。
fn close_native_panel(app: AppHandle) -> Result<(), String> {
    kill_child();
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
    Ok(())
}

/// 等窗口真正建出来再拿句柄（Tauri 的窗口创建是异步的）。
fn wait_handle(window: &tauri::WebviewWindow) -> Option<isize> {
    for _ in 0..200 {
        if let Ok(handle) = window.hwnd() {
            return Some(handle.0 as isize);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

/// 启动前按清单准备好环境变量与配置文件，返回要注入给子进程的环境变量。
///
/// **机制是通用的**：包在清单里声明 env / config，值里用 {sc2} 表示识别到的游戏安装目录。
/// 启动器自己怎么找游戏（ini 键名、注册表、命令行）不进入我们的代码 —— 作者自己写。
fn prepare_launch(
    root: &Path,
    extension: &miyin_core::companion::CompanionExtension,
    game: Option<&Path>,
) -> Vec<(String, String)> {
    let Ok(manifest) = miyin_core::companion::load_manifest(root, extension) else {
        return Vec::new();
    };
    let sc2 = game.map(|path| path.to_string_lossy().into_owned());
    let render = |value: &str| match &sc2 {
        Some(root) => value.replace("{sc2}", root),
        None => value.to_string(),
    };

    let mut envs = Vec::new();
    if let Some(env) = &manifest.launcher.env {
        for (key, value) in env {
            if value.contains("{sc2}") && sc2.is_none() {
                continue;
            }
            envs.push((key.clone(), render(value)));
        }
    }
    for config in &manifest.launcher.config {
        let set: Vec<(String, String)> = config
            .set
            .iter()
            .filter(|(_, value)| !(value.contains("{sc2}") && sc2.is_none()))
            .map(|(key, value)| (key.clone(), render(value)))
            .collect();
        if set.is_empty() {
            continue;
        }
        let path = root.join(&config.file);
        match miyin_core::safety::ensure_within(root, &path) {
            Ok(path) => write_ini_keys(&path, &set),
            Err(error) => eprintln!("[miyin] 清单中的配置文件路径无效：{error}"),
        }
    }
    envs
}

/// 把声明的键写进 INI 风格的文件：只改这几行，其它行原样保留；文件不在就新建。
fn write_ini_keys(path: &Path, set: &[(String, String)]) {
    let existing = match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes.clone()) {
            Ok(text) => text,
            Err(_) => {
                // 不认识的编码（可能是 UTF-16）：先备份再重写，不吞用户配置
                let _ = std::fs::write(path.with_extension("bak"), &bytes);
                String::new()
            }
        },
        Err(_) => String::new(),
    };
    let mut lines: Vec<String> = Vec::new();
    let mut used = vec![false; set.len()];
    for line in existing.lines() {
        let mut replaced = false;
        for (index, (key, value)) in set.iter().enumerate() {
            if line.trim_start().starts_with(&format!("{key}=")) {
                lines.push(format!("{key}={value}"));
                used[index] = true;
                replaced = true;
                break;
            }
        }
        if !replaced {
            lines.push(line.to_string());
        }
    }
    for (index, (key, value)) in set.iter().enumerate() {
        if !used[index] {
            lines.push(format!("{key}={value}"));
        }
    }
    let body = format!("{}\r\n", lines.join("\r\n"));
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// 杀掉整个进程树（它可能自己又拉起了游戏）。
fn kill_tree(pid: u32) {
    let mut command = Command::new("taskkill");
    command.args(["/PID", &pid.to_string(), "/T", "/F"]);
    miyin_core::platform::hide_console(&mut command);
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn kill_child() {
    if let Some(pid) = CHILD_PID.lock().ok().and_then(|slot| *slot) {
        kill_tree(pid);
    }
    CHILD.store(0, Ordering::Relaxed);
    if let Ok(mut slot) = CHILD_PID.lock() {
        *slot = None;
    }
}

/// 后台线程：起它 → 找到它的窗口 → 收进宿主 → 跟随尺寸，直到任一方消失。
fn embed(app: AppHandle, host: isize, top: i32, exe: PathBuf, envs: Vec<(String, String)>) {
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut command = Command::new(&exe);
    command.current_dir(&dir);
    for (key, value) in &envs {
        command.env(key, value);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = app.emit_to(LABEL, "native://failed", error.to_string());
            return;
        }
    };
    if let Ok(mut slot) = CHILD_PID.lock() {
        *slot = Some(child.id());
    }
    eprintln!("[miyin] 托管窗口：子进程 pid={}", child.id());

    let Some(window) = wait_for_window(child.id(), 60) else {
        eprintln!("[miyin] 托管窗口：未找到对应窗口");
        let _ = child.kill();
        return;
    };
    // 它是按自己的尺寸/位置建的，先藏起来 —— 否则会在屏幕中间闪一下再被收进我们的窗口。
    hide_window(window);
    eprintln!("[miyin] 托管窗口：找到子窗口 {window:x}");
    // 外壳的 webview 刚建出来，等它出现再裁
    for _ in 0..20 {
        if find_child_class(host, "WRY_WEBVIEW").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    embed_window(host, window);
    place_overlay(host, window, top);
    clip_webview(host, top);
    CHILD.store(window, Ordering::Relaxed);

    let mut width = client_width(host);
    loop {
        if !is_window(host) || !is_window(window) {
            break;
        }
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        // 改了窗口大小，裁剪区要跟着重设 —— 否则顶栏右侧会留下一块没画上的空白
        let current = client_width(host);
        if current != width {
            width = current;
            clip_webview(host, top);
        }
        place_overlay(host, window, top);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }

    restore_webview(host);
    kill_child();
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
}

// ---- 以下与 sevenzip.rs 同源（见文件头的 TODO） ----

fn wait_for_window(pid: u32, tries: usize) -> Option<isize> {
    for _ in 0..tries {
        if let Some(hwnd) = first_top_window(pid) {
            return Some(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    None
}

#[cfg(windows)]
fn first_top_window(pid: u32) -> Option<isize> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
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
            if owner == search.pid && IsWindowVisible(hwnd).as_bool() {
                search.found = Some(hwnd.0 as isize);
                return BOOL(0);
            }
            BOOL(1)
        }
    }
    let mut search = Search { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

#[cfg(not(windows))]
fn first_top_window(_pid: u32) -> Option<isize> {
    None
}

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
            if String::from_utf16_lossy(&buffer[..len.max(0) as usize]) == search.class {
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

#[cfg(windows)]
fn clip_webview(host: isize, top: i32) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    let Some(webview) = find_child_class(host, "WRY_WEBVIEW") else {
        return;
    };
    let mut rect = RECT::default();
    unsafe {
        if GetClientRect(HWND(host as *mut _), &mut rect).is_err() {
            return;
        }
        let region = CreateRectRgn(0, 0, rect.right - rect.left, top);
        if region.is_invalid() {
            return;
        }
        let _ = SetWindowRgn(HWND(webview as *mut _), Some(region), true);
    }
}

#[cfg(not(windows))]
fn clip_webview(_host: isize, _top: i32) {}

#[cfg(windows)]
fn restore_webview(host: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::SetWindowRgn;
    if let Some(webview) = find_child_class(host, "WRY_WEBVIEW") {
        unsafe {
            let _ = SetWindowRgn(HWND(webview as *mut _), None, true);
        }
    }
}

#[cfg(not(windows))]
fn restore_webview(_host: isize) {}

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
        SetWindowLongW(
            child,
            GWL_STYLE,
            cleaned | WS_CHILD.0 as i32 | WS_VISIBLE.0 as i32,
        );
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
        let _ = SetWindowPos(
            child,
            Some(HWND_TOP),
            0,
            top,
            rect.right - rect.left,
            (rect.bottom - rect.top - top).max(0),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
fn place_overlay(_host: isize, _child: isize, _top: i32) {}

#[cfg(windows)]
fn hide_window(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
    }
}

#[cfg(not(windows))]
fn hide_window(_hwnd: isize) {}

#[cfg(windows)]
fn client_width(host: isize) -> i32 {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let mut rect = RECT::default();
    unsafe {
        if GetClientRect(HWND(host as *mut _), &mut rect).is_err() {
            return 0;
        }
    }
    rect.right - rect.left
}

#[cfg(not(windows))]
fn client_width(_host: isize) -> i32 {
    0
}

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

    /// 只改声明的键，其余行（模式 / 速度 / 语言）原样保留。
    #[test]
    fn writes_declared_keys_and_keeps_the_rest() {
        let dir = tempfile::tempdir().expect("临时目录");
        let ini = dir.path().join("launcher.ini");
        std::fs::write(
            &ini,
            "DisplayMode=1\r\nGameRoot=Z:\\old\\place\r\nGameSpeed=2\r\n",
        )
        .expect("旧配置");

        write_ini_keys(
            &ini,
            &[("GameRoot".to_string(), "D:\\Game\\SC2".to_string())],
        );

        let text = std::fs::read_to_string(&ini).expect("写回");
        assert!(text.contains("GameRoot=D:\\Game\\SC2"));
        assert!(!text.contains("Z:\\old"));
        assert!(text.contains("DisplayMode=1"));
        assert!(text.contains("GameSpeed=2"));
    }

    /// 文件不存在：新建，只带声明的键。
    #[test]
    fn creates_the_config_when_missing() {
        let dir = tempfile::tempdir().expect("临时目录");
        let ini = dir.path().join("launcher.ini");
        write_ini_keys(
            &ini,
            &[("GameRoot".to_string(), "D:\\Game\\SC2".to_string())],
        );
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap().trim(),
            "GameRoot=D:\\Game\\SC2"
        );
    }

    /// {sc2} 换成游戏目录；没有安装目录时，带 {sc2} 的项整条跳过。
    #[test]
    fn contract_renders_the_game_root_placeholder() {
        let dir = tempfile::tempdir().expect("临时目录");
        let manifest = serde_json::json!({
            "content": {"root": "."},
            "launcher": {
                "dir": ".",
                "exe": "a.exe",
                "env": {"SC2PATH": "{sc2}", "MIYIN_TEST": "1"},
                "config": [{"file": "launcher.ini", "set": {"GameRoot": "{sc2}"}}]
            }
        });
        std::fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
        let extension = miyin_core::companion::CompanionExtension {
            version: 1,
            manifest: None,
            error: None,
            exe: None,
            title: None,
            launch: None,
            panel: None,
        };

        let envs = prepare_launch(dir.path(), &extension, Some(Path::new("D:\\Game\\SC2")));
        assert!(envs.contains(&("SC2PATH".to_string(), "D:\\Game\\SC2".to_string())));
        assert!(envs.contains(&("MIYIN_TEST".to_string(), "1".to_string())));
        let ini = std::fs::read_to_string(dir.path().join("launcher.ini")).unwrap();
        assert!(ini.contains("GameRoot=D:\\Game\\SC2"));

        let none = prepare_launch(dir.path(), &extension, None);
        assert_eq!(none, vec![("MIYIN_TEST".to_string(), "1".to_string())]);
    }
}
