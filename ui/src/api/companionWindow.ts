//! 面板窗口事件：窗口本身由 Rust 侧创建与管理（带「返回启动器」菜单）。
//!
//! 面板是**外部页面**（本地 HTTP），不需要也不允许调用启动器的 IPC；
//! 前端只订阅后端状态，不再自己建窗、关窗。

import { listen } from "@tauri-apps/api/event";

import { isDesktop } from "./bridge";
import type { CompanionRunning } from "./types";

/** 面板进程自己退出时后端发来的通知。 */
export interface CompanionExit {
  /** 退出的是哪个面板进程。 */
  pid: number;
  /** 退出码；被系统结束时为 null。 */
  code: number | null;
  /** 面板日志路径。 */
  log: string;
  /** 哪个战役。 */
  campaign_id: string;
  /** 哪个版本。 */
  variant_id: string;
}

/**
 * 订阅面板进程退出；返回取消订阅。
 *
 * 后端在发这条通知前已经关掉面板窗口、把主界面提回前面 —— 这里只把原因告诉用户，
 * 别让人对着一个白窗口猜。
 */
export async function bindCompanionExit(
  handler: (exit: CompanionExit) => void,
): Promise<() => void> {
  if (!isDesktop) return () => undefined;
  return listen<CompanionExit>("companion://exited", (event) => handler(event.payload));
}

/** 订阅面板后端变化；payload 是当前完整的运行列表。 */
export async function bindCompanionChanged(
  handler: (running: CompanionRunning[]) => void,
): Promise<() => void> {
  if (!isDesktop) return () => undefined;
  return listen<CompanionRunning[]>("companion://changed", (event) => handler(event.payload));
}

/** 订阅「还有面板后端在跑时点了退出」；返回取消订阅。 */
export async function bindCompanionQuitBlocked(
  handler: (running: CompanionRunning[]) => void,
): Promise<() => void> {
  if (!isDesktop) return () => undefined;
  return listen<CompanionRunning[]>("companion://quit-blocked", (event) =>
    handler(event.payload),
  );
}
