//! 原生启动器托管面板在非 Windows 平台上的占位实现。
//!
//! 托管依赖 Win32 句柄（`SetParent` / `SetWindowRgn`），macOS 无对等机制，
//! 因此 `native_panel.rs` 的 Windows 实现只在 Windows 参与编译；此处提供同名模块，
//! 让三个 Tauri 命令在**建窗之前**即返回明确的拒绝文案。
//! 前端按平台能力隐藏对应入口（`canHostNativeLauncher`），正常不会走到这里 ——
//! 保留它是为了让直接调用命令时也有明确结果，而不是一扇空窗口。

/// 统一拒绝文案。
fn native_panel_unsupported() -> String {
    "控制面板窗口只支持 Windows：macOS 版请直接打开战役自带的启动器".into()
}

/// 打开托管窗口：外壳是我们的，内容是它原本的 exe。
#[tauri::command(async)]
pub(crate) fn native_launcher_open(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    let _ = (&app, &state, &campaign_id, &variant_id);
    Err(native_panel_unsupported())
}

/// 独立进程：只启动它自己的程序，不托管。
#[tauri::command(async)]
pub(crate) fn native_launcher_spawn(
    state: tauri::State<'_, crate::AppState>,
    campaign_id: String,
    variant_id: String,
) -> Result<(), String> {
    let _ = (&state, &campaign_id, &variant_id);
    Err(native_panel_unsupported())
}

/// 结束启动器子进程：托管与独立进程两条路一起收。
#[tauri::command(async)]
pub(crate) fn native_launcher_stop(app: tauri::AppHandle) -> Result<(), String> {
    let _ = &app;
    Err(native_panel_unsupported())
}

#[cfg(test)]
mod tests {
    use super::native_panel_unsupported;

    #[test]
    fn native_panel_commands_are_rejected_with_a_clear_message() {
        let message = native_panel_unsupported();
        assert!(message.contains("只支持 Windows"), "{message}");
        assert!(message.contains("macOS"), "{message}");
    }
}
