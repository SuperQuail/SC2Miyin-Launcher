//! 平台相关实现：单实例锁、外部浏览器、资源管理器、WebView2 调教、崩溃现场记录。
//!
//! 这里只放和具体操作系统打交道的东西，业务规则都在 `miyin-core` / `commands` 里。

use std::path::{Path, PathBuf};

use crate::{CRASH_LOG, PANIC_QUIET};

/// 交互式处置：文件无法删除时弹原生对话框，询问用户「继续」还是「取消」。
///
/// 一次操作只问一次：选「继续」后，后续同样被占用的文件一并跳过，
/// 并在操作结果的提示里逐条列出。
pub(crate) struct AskOnBusy;

impl miyin_core::library::BusyDecision for AskOnBusy {
    fn on_busy(&mut self, path: &Path, reason: &str) -> bool {
        confirm_continue_after_delete(path, reason)
    }
}

/// 询问用户：是跳过无法删除的文件并继续，还是取消本次操作。
fn confirm_continue_after_delete(path: &Path, reason: &str) -> bool {
    matches!(
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("文件被占用")
            .set_description(format!(
                "无法删除或替换文件「{}」。\n原因：{}\n\n选择「是」：跳过该文件，继续处理其余文件。\
                 跳过的文件仍保留在安装记录中；关闭占用该文件的程序后，可再次执行本操作。\n\
                 选择「否」：取消本次操作。",
                path.display(),
                reason
            ))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show(),
        rfd::MessageDialogResult::Yes
    )
}

/// 当前进程的完整性级别（Windows RID）：0x1000 = Low、0x2000 = Medium、0x3000 = High。
///
/// 解压在**低完整性目录**里的 exe 会被 Windows 以低完整性启动；低完整性进程写不了
/// `%LOCALAPPDATA%` 里的 WebView2 profile，浏览器进程必崩。启动前用它给一句人话，
/// 比让用户看到“窗口没建出来”好排查。
#[cfg(windows)]
pub(crate) fn process_integrity_level() -> Option<u32> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // SAFETY: 只查询当前进程令牌；缓冲区按 GetTokenInformation 返回的长度分配，
    // SID 指针来自该缓冲区，生命周期覆盖随后的取值。
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return None;
        }

        let mut size = 0u32;
        let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut size);
        if size == 0 {
            let _ = CloseHandle(token);
            return None;
        }

        let mut buffer = vec![0u8; size as usize];
        let ok = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr() as *mut _),
            size,
            &mut size,
        )
        .is_ok();
        let level = if ok {
            let label = &*(buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL);
            let sid = label.Label.Sid;
            let count = *GetSidSubAuthorityCount(sid);
            Some(*GetSidSubAuthority(sid, u32::from(count - 1)))
        } else {
            None
        };
        let _ = CloseHandle(token);
        level
    }
}

/// 进程是否以低于 Medium 的完整性运行（典型：exe 放在低完整性目录）。
#[cfg(windows)]
pub(crate) fn is_low_integrity() -> bool {
    process_integrity_level().is_some_and(|rid| rid < 0x2000)
}

/// 单实例：拿一个 `Local\net.miyin.launcher.single` 命名内核对象。
///
/// 返回 true = 拿到锁，可以继续启动；false = 已经有启动器在跑。
/// 句柄**故意不关**（Windows 句柄不随变量销毁而关闭，进程退出时系统回收）——
/// 提前 CloseHandle 就等于把锁放了。
#[cfg(windows)]
pub(crate) fn claim_single_instance() -> bool {
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, SetLastError, WIN32_ERROR,
    };
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW};
    use windows::core::w;

    // SAFETY: 对象名是静态 NUL 结尾字符串；拿到的句柄不释放（见上），
    // 「已有实例」分支用完立刻关掉。
    unsafe {
        SetLastError(WIN32_ERROR(0));
        if let Ok(handle) = CreateMutexW(None, true, w!("Local\\net.miyin.launcher.single")) {
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return false;
            }
            // 句柄不再关闭：关掉就等于释放锁。Windows 句柄不随变量销毁而关闭，
            // 进程退出时由系统统一回收。
            return true;
        }

        // CreateMutexW 用不了（极老系统 / 受限沙箱）时退回事件对象
        SetLastError(WIN32_ERROR(0));
        match CreateEventW(None, false, false, w!("Local\\net.miyin.launcher.single")) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    return false;
                }
                // 同上：锁要跟着进程活
                true
            }
            Err(error) => {
                // 连内核对象都建不出来：宁可放过（否则用户永远打不开），只记一笔
                eprintln!("[miyin] 单实例锁拿不到：{error}");
                true
            }
        }
    }
}

/// 非 Windows：不做单实例限制。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub(crate) fn claim_single_instance() -> bool {
    true
}

/// macOS：flock 单实例锁。
///
/// 锁文件放在启动器自己的 `Application Support` 目录里；`flock` 是 BSD 文件锁，
/// 进程退出（或崩溃）时由内核自动释放，不会留下「锁死了」的残骸。
/// 成功后**故意不关文件句柄**（`mem::forget`）——提前关掉就等于把锁放了，
/// 与 Windows 侧「句柄不关」是同一个约定。
#[cfg(target_os = "macos")]
pub(crate) fn claim_single_instance() -> bool {
    use std::fs::OpenOptions;
    use std::os::unix::io::AsRawFd;

    unsafe extern "C" {
        /// BSD `flock(2)`：对打开的文件加锁。返回 0 = 成功，-1 = 失败（errno）。
        fn flock(fd: i32, operation: i32) -> i32;
    }
    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;

    let Some(dir) = app_support_dir() else {
        eprintln!("[miyin] 解析不出 Application Support 目录：跳过单实例检查");
        return true;
    };
    let _ = std::fs::create_dir_all(&dir);
    let Ok(file) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("single-instance.lock"))
    else {
        eprintln!("[miyin] 单实例锁文件打不开：放行启动");
        return true;
    };
    // SAFETY: fd 来自上面的文件句柄，在调用期间存活；flock 只对该 fd 加非阻塞排它锁。
    if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
        // 锁要跟着进程活：句柄一关锁就没了（见函数头注释）。
        std::mem::forget(file);
        true
    } else {
        false
    }
}

/// macOS 启动器自己的 `Application Support` 目录（与 app_config_dir 同一位置）。
#[cfg(target_os = "macos")]
fn app_support_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("net.miyin.launcher")
    })
}

/// 把已有启动器的窗口拎到前台。找不到窗口返回 false。
#[cfg(windows)]
pub(crate) fn focus_existing_window() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    use windows::core::w;

    // SAFETY: 窗口标题是静态 NUL 结尾字符串；拿到的 HWND 只用来显示 / 置前。
    unsafe {
        let Ok(window) = FindWindowW(None, w!("弥音启动器")) else {
            return false;
        };
        let _ = ShowWindow(window, SW_RESTORE);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        true
    }
}

/// 非 Windows：没有窗口可找。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub(crate) fn focus_existing_window() -> bool {
    false
}

/// macOS：让 AppleScript 把启动器重新激活到前台。
///
/// 第二个实例是刚被拉起的进程，自己也在前台队列里；这里对已有实例发 `activate`
/// 事件，让它回到前面。拿不到 osascript（几乎不可能）就算失败，由调用方兜底提示。
#[cfg(target_os = "macos")]
pub(crate) fn focus_existing_window() -> bool {
    std::process::Command::new("osascript")
        .args([
            "-e",
            "tell application id \"net.miyin.launcher\" to activate",
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// 已有实例、又找不到它的窗口：说清楚再退出。
#[cfg(windows)]
pub(crate) fn notify_already_running() {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("弥音启动器")
        .set_description("启动器已在运行。\n\n若未看到其窗口，请在任务栏中查找。")
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// macOS 版文案：没有任务栏，提示去 Dock。
#[cfg(target_os = "macos")]
pub(crate) fn notify_already_running() {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("弥音启动器")
        .set_description("启动器已在运行。\n\n若未看到其窗口，请在 Dock 中查找。")
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// 其它平台沿用原文案。
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn notify_already_running() {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("弥音启动器")
        .set_description("启动器已在运行。\n\n若未看到其窗口，请在任务栏中查找。")
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// 用系统默认浏览器打开链接。
#[cfg(windows)]
pub(crate) fn open_in_browser(url: &str) -> std::io::Result<()> {
    // 不能直接 `start url`：cmd 会把 & 当分隔符。用 rundll32 更稳
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
pub(crate) fn open_in_browser(url: &str) -> std::io::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(url)
        .spawn()
        .map(|_| ())
}

/// Windows：打开这个目录，或者**在它的文件夹里选中它**。
///
/// **不走 explorer 命令行** —— 那条路我赌错了两次（`/select,` 的参数解析、以及给 arg 手工加引号
/// 会把引号字符本身传进去，于是 explorer 拿到无效参数、**静默回退到「文档」**）。
/// 现在走 Shell API：目录用 `ShellExecuteW("open")`，文件用 `SHOpenFolderAndSelectItems`。
/// 失败会**明确报错**，不会再悄悄打开一个不相干的地方。
#[cfg(windows)]
pub(crate) fn reveal_in_file_manager(target: &Path) -> Result<(), String> {
    use windows::Win32::UI::Shell::{ILCreateFromPathW, SHOpenFolderAndSelectItems, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let buffer = wide(target.as_os_str());

    if target.is_dir() {
        // 目录：等价于在资源管理器里双击它
        // SAFETY: buffer 以 NUL 结尾、在调用期间存活；其余参数传 null 表示用默认值。
        let result = unsafe {
            ShellExecuteW(
                None,
                windows::core::w!("open"),
                PCWSTR(buffer.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // 约定：返回值 > 32 才算成功
        return if result.0 as isize > 32 {
            Ok(())
        } else {
            Err(format!("无法打开目录：{}", target.display()))
        };
    }

    // 文件：在它所在的文件夹里选中它
    // SAFETY: pidl 由系统分配，用完立刻 CoTaskMemFree；SHOpenFolderAndSelectItems 期间 buffer 存活。
    unsafe {
        let pidl = ILCreateFromPathW(PCWSTR(buffer.as_ptr()));
        if pidl.is_null() {
            return Err(format!("无法定位文件：{}", target.display()));
        }
        let outcome = SHOpenFolderAndSelectItems(pidl, None, 0);
        windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const _));
        outcome.map_err(|error| format!("无法在资源管理器中选中该文件：{error}"))
    }
}

/// 其它平台暂不支持。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub(crate) fn reveal_in_file_manager(_target: &Path) -> Result<(), String> {
    Err("当前平台不支持打开资源管理器".to_string())
}

/// macOS：用访达显示。
///
/// 文件用 `open -R`（在父目录里选中它）；目录直接 `open`（打开它本身）。
/// `open` 失败会返回非零退出码，映射成明确的错误。
#[cfg(target_os = "macos")]
pub(crate) fn reveal_in_file_manager(target: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new("open");
    if target.is_dir() {
        command.arg(target);
    } else {
        command.arg("-R").arg(target);
    }
    let status = command
        .status()
        .map_err(|error| format!("无法启动访达：{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("访达未能显示：{}", target.display()))
    }
}

/// 让 webview 不像浏览器：关掉 WebView2 自带的**浏览器加速键**（Ctrl+F/P/U/R、F5、缩放…）。
///
/// **不碰右键菜单** —— 那是页面自己拦的（两个入口都有 `onContextMenu`，AGENTS §18.2），
/// 在这里再关一遍是重复的一层。
///
/// 为什么不用 Tauri 的接口：Tauri 2.11 没有把 wry 的 `with_browser_accelerator_keys` /
/// `with_default_context_menus` 暴露出来（wry 0.55 内部有）；这里顺着 `with_webview`
/// 拿到 `ICoreWebView2Controller`，自己去关 —— 这是**唯一**能把浏览器快捷键彻底摘掉的地方，
/// 页面里的 keydown 拦截只盖得住一部分（窗口级组合键拦不住）。
///
/// 关掉 ≠ 快捷键没了：要用的快捷键改走原生菜单 accelerators，或页面自己的 keydown
/// （AGENTS §18.2）。失败也不影响功能：页面那层还兜着（`ui/src/api/webview.ts`）。
#[cfg(windows)]
pub(crate) fn tame_webview(webview: &tauri::webview::PlatformWebview) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
    use windows::core::Interface;

    // SAFETY: 回调运行在 WebView2 自己的 UI 线程上，controller 在回调期间有效。
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        let Ok(settings) = core.Settings() else {
            return;
        };
        match settings.cast::<ICoreWebView2Settings3>() {
            Ok(settings3) => {
                if let Err(error) = settings3.SetAreBrowserAcceleratorKeysEnabled(false) {
                    eprintln!("[miyin] 关 WebView2 浏览器加速键失败：{error}");
                }
            }
            Err(error) => eprintln!("[miyin] WebView2 太旧，拿不到 Settings3：{error}"),
        }
    }
}

/// 崩溃日志落点：数据根的 `logs/`；启动早期还没定下来时用 exe 同级。
static LOG_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 启动时告诉崩溃钩子日志目录（`<数据根>/logs`）。
pub(crate) fn set_log_dir(dir: PathBuf) {
    let _ = LOG_DIR.set(dir);
}

fn crash_log_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = LOG_DIR.get() {
        paths.push(dir.join(CRASH_LOG));
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(CRASH_LOG));
    }
    paths
}

/// 往数据根 `logs/`（不可写时退到 exe 同级）的 `miyin-crash.log` 追加一段现场。
/// 写不进去就算了 —— 这里**绝不能**再出事。
fn append_crash_log(text: &str) {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or(0);

    for path in crash_log_paths() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        else {
            continue;
        };
        use std::io::Write;
        let _ = writeln!(file, "==== {at}\n{text}");
        return;
    }
}

/// 启动失败时弹的原生框。
///
/// release 是 `windows_subsystem = "windows"`（没有控制台），Tauri 起不来时
/// 只写 stderr 等于没写；用户看到的会是「双击没反应」或「窗口一闪就没、进程还在」。
/// 只用在最后一道出口，弹完调用方就退出。
#[cfg(windows)]
pub(crate) fn fatal_dialog(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;

    let text = HSTRING::from(text);
    let caption = HSTRING::from("弥音启动器");
    // SAFETY: 纯 Win32 调用，窗口句柄为空；失败也不影响调用方的退出流程。
    unsafe {
        let _ = MessageBoxW(None, &text, &caption, MB_OK | MB_ICONERROR);
    }
}

/// panic 的载荷一般是 &str 或 String，别的类型就只能含糊一点了。
pub(crate) fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "（panic 没有文本信息）".to_string()
    }
}

/// 非 Windows 的 fatal_dialog：release 也可能没有控制台，rfd 弹一个原生框。
#[cfg(not(windows))]
pub(crate) fn fatal_dialog(text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("弥音启动器")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// 装 panic 现场记录：写进数据根 `logs/`（不可写时 exe 同级），再弹一个原生框。
///
/// 为什么要它：release 版是 `windows_subsystem = "windows"`（main.rs:2），没有控制台，
/// stderr 是黑洞。用户报「白屏 / 双击没反应」时，这个文件是唯一能拿到现场的东西。
///
/// 规矩：hook 里只做加法、失败一律忽略 —— 在这里再 panic 就是递归，会直接把进程带走。
pub(crate) fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let location = info
            .location()
            .map(|spot| format!("{}:{}:{}", spot.file(), spot.line(), spot.column()))
            .unwrap_or_else(|| "位置未知".to_string());
        let message = panic_text(info.payload());
        let text = format!("[线程 {name}] {location}\n{message}");

        eprintln!("[miyin] panic：{text}");
        append_crash_log(&text);

        // 后台启动线程的 panic 有更合适的出口（boot_ready -> 界面上那页失败说明）
        if PANIC_QUIET.try_with(std::cell::Cell::get).unwrap_or(false) {
            return;
        }
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("弥音启动器发生错误")
            .set_description(format!(
                "启动器遇到未处理的错误。详细信息已写入数据目录 logs 下的 {CRASH_LOG}\
                 （数据目录不可写时写入程序目录）；\n\
                 反馈问题时请附上该文件。\n\n{text}"
            ))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }));
}

/// 绿色版不带安装器：这台机器上可能压根没有 WebView2 运行时。
///
/// 缺它时 Tauri 要到**建窗口**那一步才会失败（tauri-runtime-wry 2.11.4 src/lib.rs:4757
/// 会先弹一个英文框），随后整个进程 panic —— 用户看到的是「闪一下就没」。
/// 所以进 Tauri 之前先问一句：缺了交给 [`crate::webview2_install`] 自己补上。
///
/// 探测优先用 Tauri 的官方接口（`tauri::webview_version`，走 WebView2 自己的加载器）；
/// 它读不到时再查注册表 —— 运行时装了但 API 探测拿不到版本（少数精简 / 多用户配置的系统）时，
/// 不该把人赶去重装一遍。
#[cfg(windows)]
pub(crate) fn webview2_version() -> Option<String> {
    tauri::webview_version().ok().or_else(registry_version)
}

/// 注册表兜底：WebView2 运行时在 EdgeUpdate 客户端里登记着固定的产品 GUID。
#[cfg(windows)]
fn registry_version() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    // 机器级装在 WOW6432Node 下（安装器是 32 位）；用户级装在 HKCU
    for (root, prefix) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\"),
        (HKEY_CURRENT_USER, r"SOFTWARE\"),
    ] {
        let Ok(key) = RegKey::predef(root).open_subkey(format!("{prefix}{CLIENT}")) else {
            continue;
        };
        let Ok(version) = key.get_value::<String, _>("pv") else {
            continue;
        };
        let version = version.trim();
        if !version.is_empty() && version != "0.0.0.0" {
            return Some(version.to_string());
        }
    }
    None
}

/// 找到暴雪战网客户端（`Battle.net.exe`）。
///
/// 星际争霸 II 必须**从战网登录后**才能玩；直接拉游戏本体只会停在未登录状态。
/// 所以「开始游戏」改成启动战网 —— 战网可以装在任意盘（本机就在 `F:\`），
/// 先读它注册的 `battlenet://` 协议（安装器一定会写），再退回卸载项，最后试默认位置。
#[cfg(windows)]
pub(crate) fn battle_net_executable() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    // 1) battlenet:// 协议：`HKCR\battlenet\shell\open\command` 的默认值形如
    //    "F:\Program Files\Battle.net\Battle.net.exe" --uri="%1"
    let from_protocol = RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(r"battlenet\shell\open\command")
        .ok()
        .and_then(|key| key.get_value::<String, _>("").ok())
        .and_then(|command| executable_from_spec(&command));
    if let Some(path) = from_protocol.filter(|path| path.is_file()) {
        return Some(path);
    }

    // 2) 卸载项：机器级（32 位视图 + 原生视图）与用户级
    const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall\Battle.net";
    for (root, prefix) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\"),
        (HKEY_CURRENT_USER, r"SOFTWARE\"),
    ] {
        let Ok(key) = RegKey::predef(root).open_subkey(format!("{prefix}{UNINSTALL}")) else {
            continue;
        };
        let candidates = [
            key.get_value::<String, _>("DisplayIcon")
                .ok()
                .and_then(|icon| executable_from_spec(&icon)),
            key.get_value::<String, _>("InstallLocation")
                .ok()
                .map(|dir| PathBuf::from(dir).join("Battle.net.exe")),
        ];
        for candidate in candidates.into_iter().flatten() {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 3) 战网安装器的默认位置
    ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|base| {
            PathBuf::from(base)
                .join("Battle.net")
                .join("Battle.net.exe")
        })
        .find(|candidate| candidate.is_file())
}

/// 非 Windows：没有战网客户端可找。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub(crate) fn battle_net_executable() -> Option<std::path::PathBuf> {
    None
}

/// macOS：找战网客户端（`Battle.net.app`）。
///
/// 战网装在 `/Applications` 或 `~/Applications` 下；星际争霸 II 同样必须
/// 从战网登录后才能玩，返回 `.app` 包路径交给 launch 流程用 `open` 拉起。
#[cfg(target_os = "macos")]
pub(crate) fn battle_net_executable() -> Option<std::path::PathBuf> {
    let bases = [
        PathBuf::from("/Applications"),
        // HOME 缺失（极少见）时退回 /Applications，别让候选列表整体丢失。
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Applications"))
            .unwrap_or_else(|| PathBuf::from("/Applications")),
    ];
    bases
        .into_iter()
        .map(|base| base.join("Battle.net.app"))
        .find(|candidate| candidate.is_dir())
}

/// 从注册表里的「可执行文件 + 参数」写法中取出可执行文件路径。
///
/// 见过两种：`"...\Battle.net.exe" --uri="%1"`（带引号，后面跟参数）
/// 与 `...\Battle.net.exe,0`（`DisplayIcon` 用逗号跟图标序号）。
#[cfg(windows)]
fn executable_from_spec(spec: &str) -> Option<std::path::PathBuf> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let path = if let Some(rest) = spec.strip_prefix('"') {
        &rest[..rest.find('"')?]
    } else {
        // 没引号时可能带 `",0"`（DisplayIcon 的图标序号）或 ` --uri=...`；
        // 路径本身也可能有空格（`Program Files`），所以以 `.exe` 为界截断。
        let end = spec.to_ascii_lowercase().find(".exe")? + ".exe".len();
        &spec[..end]
    };
    let path = path.trim();
    (!path.is_empty()).then_some(std::path::PathBuf::from(path))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// 注册表里的两种写法都要能取出 exe 路径（战网装在哪不受我们控制）。
    #[test]
    fn launcher_specs_from_the_registry_are_parsed() {
        let command = r#""F:\Program Files\Battle.net\Battle.net.exe" --uri="%1""#;
        assert_eq!(
            executable_from_spec(command),
            Some(std::path::PathBuf::from(
                r"F:\Program Files\Battle.net\Battle.net.exe"
            ))
        );

        let icon = r"F:\Program Files\Battle.net\Battle.net.exe,0";
        assert_eq!(
            executable_from_spec(icon),
            Some(std::path::PathBuf::from(
                r"F:\Program Files\Battle.net\Battle.net.exe"
            ))
        );

        let bare = r"C:\Battle.net\Battle.net.exe --uri=x";
        assert_eq!(
            executable_from_spec(bare),
            Some(std::path::PathBuf::from(r"C:\Battle.net\Battle.net.exe"))
        );

        assert_eq!(executable_from_spec("   "), None);
    }
}
