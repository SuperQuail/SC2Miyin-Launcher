//! 平台能力查询（跨任务契约：`docs/macos-port.md` §6）。
//!
//! 前端靠这一条命令区分「功能在哪都有」与「Windows 专属」——而不是自己在
//! `navigator.userAgent` 里猜平台。命令名与返回字段是 IPC 契约，不要改。

/// 当前平台对启动器各功能的支持情况。
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct PlatformCapabilities {
    /// `"windows"` / `"macos"` / 其它平台为 `"other"`。
    pub os: String,
    /// 提权助手（数据 / 游戏目录写不进去时的兜底）。macOS 用文件权限管理，不需要。
    pub privileged_worker: bool,
    /// 把战役自带的 exe 式启动器托管进我们的窗口。
    pub native_launcher: bool,
    /// 内嵌「7-Zip 解压工具」窗口（7zFM）。macOS 只内嵌 7zz 命令行。
    pub sevenzip_file_manager: bool,
    /// 应用内自动更新（Windows 与 macOS：下载 → 替换 → 重启）。
    pub self_update: bool,
    /// 找到了暴雪战网客户端（「开始游戏」可用）。
    pub battle_net: bool,
}

#[tauri::command(async)]
pub(crate) fn get_platform_capabilities() -> PlatformCapabilities {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "other"
    };
    let windows = cfg!(windows);
    PlatformCapabilities {
        os: os.to_string(),
        privileged_worker: windows,
        native_launcher: windows,
        sevenzip_file_manager: windows,
        // macOS 也走应用内更新：解出新的 .app，退出后由脚本替换并重启
        self_update: cfg!(any(windows, target_os = "macos")),
        battle_net: crate::platform::battle_net_executable().is_some(),
    }
}
