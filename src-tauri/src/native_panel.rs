//! 把战役自带的原生启动器托管进我们自己的窗口：窗口外壳（顶栏与窗口按钮）由
//! native.html 渲染，顶栏以下整块让给它的原生窗口。
//!
//! 做法与 sevenzip.rs 的「解压工具」一致：SetParent 收进宿主窗口，再用 SetWindowRgn
//! 把 WebView2 裁到只剩顶栏（DirectComposition 会盖住普通子窗口）。区别是这里的宿主
//! 是一个独立窗口，不是主界面。
//!
//! TODO: 与 sevenzip.rs 的覆盖层逻辑合并成一个 overlay 模块 —— 现在为了先验证效果
//! 复制了一份，方案定下来之后再抽。

// WebviewUrl / WebviewWindowBuilder 只有 Windows 的托管窗口在用；
// 非 Windows 上面板命令在建窗前就被拒绝，这里不 import。
use crate::AppState;
#[cfg(windows)]
#[cfg(not(windows))]
#[cfg(windows)]
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
#[cfg(not(windows))]
use tauri::{AppHandle, State};

/// 打开托管窗口：外壳是我们的，内容是它原本的 exe。
#[tauri::command(async)]
pub(crate) fn native_launcher_open(
    app: AppHandle,
    state: State<'_, AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (&app, &state, &campaign_id, &variant_id);
        Err(native_panel_unsupported())
    }
    #[cfg(windows)]
    {
        let (exe, title, root, extension) =
            crate::native_panel_win::launcher_of(&state, &campaign_id, &variant_id)?;
        let game = crate::require_installation(&state).ok().map(|it| it.root);
        let envs = crate::native_panel_win::prepare_launch(&root, &extension, game.as_deref());
        crate::native_panel_win::open_native_panel(app, exe, title, envs)
    }
}

/// 独立进程：只启动它自己的程序，不托管。
#[tauri::command(async)]
pub(crate) fn native_launcher_spawn(
    state: State<'_, AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (&state, &campaign_id, &variant_id);
        Err(native_panel_unsupported())
    }
    #[cfg(windows)]
    {
        let (exe, _title, root, extension) =
            crate::native_panel_win::launcher_of(&state, &campaign_id, &variant_id)?;
        let game = crate::require_installation(&state).ok().map(|it| it.root);
        let envs = crate::native_panel_win::prepare_launch(&root, &extension, game.as_deref());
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
        if let Ok(mut slot) = crate::native_panel_win::STANDALONE.lock() {
            *slot = Some(child.id());
        }
        Ok(())
    }
}

/// 结束启动器子进程：托管与独立进程两条路一起收。
#[tauri::command(async)]
pub(crate) fn native_launcher_stop(app: AppHandle) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = &app;
        Err(native_panel_unsupported())
    }
    #[cfg(windows)]
    {
        if let Some(pid) = STANDALONE.lock().ok().and_then(|slot| *slot) {
            crate::native_panel_win::kill_tree(pid);
            if let Ok(mut slot) = crate::native_panel_win::STANDALONE.lock() {
                *slot = None;
            }
        }
        crate::native_panel_win::close_native_panel(app)
    }
}

/// 非 Windows 的面板命令统一拒绝文案：托管面板窗口依赖 Win32 句柄
/// （SetParent），macOS 没有对等机制，第一阶段直接不支持。
#[cfg(not(windows))]
fn native_panel_unsupported() -> String {
    "控制面板窗口只支持 Windows：macOS 版请直接打开战役自带的启动器".into()
}

#[cfg(all(test, not(windows)))]
mod mac_tests {
    use super::native_panel_unsupported;

    #[test]
    fn native_panel_commands_are_rejected_with_a_clear_message_on_macos() {
        let message = native_panel_unsupported();
        assert!(message.contains("只支持 Windows"), "{message}");
        assert!(message.contains("macOS"), "{message}");
    }
}
