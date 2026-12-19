// 与 src-tauri/src/commands/platform_caps.rs 的 `PlatformCapabilities` 一一对应。
//
// 前端靠这条命令区分「功能在哪都有」与「Windows 专属」，而不是自己在
// navigator.userAgent 里猜平台 —— 命令名与字段是 IPC 契约，不要改。

/** 当前平台对启动器各功能的支持情况（bootstrap 时取一次）。 */
export interface PlatformCapabilities {
  /** `"windows"` / `"macos"` / 其它平台为 `"other"`。 */
  os: string;
  /** 提权助手（写不进目录时的兜底）。macOS 用文件权限管理，没有。 */
  privileged_worker: boolean;
  /** 把战役自带的 exe 式启动器托管进我们的窗口。 */
  native_launcher: boolean;
  /** 内嵌「7-Zip 解压工具」窗口（7zFM）。macOS 只内嵌 7zz 命令行。 */
  sevenzip_file_manager: boolean;
  /** 应用内自动更新。 */
  self_update: boolean;
  /** 找到了暴雪战网客户端（「开始游戏」可用）。 */
  battle_net: boolean;
}
