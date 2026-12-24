// 与 src-tauri/src/commands/platform_caps.rs 的 `PlatformCapabilities` 一一对应。
//
// 前端通过这条命令区分各平台通用功能与 Windows 专属功能，避免自行解析
// navigator.userAgent。命令名与字段属于 IPC 契约，不可更改。

/** 当前平台对启动器各功能的支持情况（bootstrap 时获取一次）。 */
export interface PlatformCapabilities {
  /** `"windows"` / `"macos"` / 其它平台为 `"other"`。 */
  os: string;
  /** 提权助手（无法写入目录时的兜底）。macOS 由文件权限管理，无此项。 */
  privileged_worker: boolean;
  /** 把战役自带的 exe 式启动器托管到本程序窗口内。 */
  native_launcher: boolean;
  /** 内嵌「7-Zip 解压工具」窗口（7zFM）。macOS 只内嵌 7zz 命令行。 */
  sevenzip_file_manager: boolean;
  /** 应用内自动更新。 */
  self_update: boolean;
  /** 已找到暴雪战网客户端（「开始游戏」可用）。 */
  battle_net: boolean;
}
