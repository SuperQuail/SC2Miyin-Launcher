//! 控制面板窗口（`panel.html`）专用的 IPC 薄封装。
//!
//! 它不进 `LauncherApi`：面板窗口是独立入口，只需要这三条命令。
//! 命令名与参数在这里收口，外壳页面不再直接写 `invoke("…")` 字符串。

import { invoke } from "@tauri-apps/api/core";

/** 面板窗口的目标地址与版本名。 */
export interface PanelInfo {
  url: string;
  name: string;
}

/** 顶栏按钮对应的动作（Rust 侧 `companion_panel_action` 的入参）。 */
export type PanelAction = "back" | "hide" | "minimize" | "toggle-maximize" | "stop";

export const panelApi = {
  /** 取本窗口对应的面板地址；后端已经停了会抛错。 */
  info: () => invoke<PanelInfo>("companion_panel_info"),
  /** 执行一个顶栏动作。 */
  act: (action: PanelAction) => invoke<void>("companion_panel_action", { action }),
  /** 交给系统浏览器打开同一个地址。 */
  openExternal: (url: string) => invoke<void>("open_url", { url }),
};
