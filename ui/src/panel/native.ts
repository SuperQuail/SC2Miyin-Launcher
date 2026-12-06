/**
 * 托管窗口的外壳逻辑：只负责顶栏那三个窗口按钮和「结束」。
 *
 * 顶栏以下不是页面 —— 那是被 SetParent 收进来的第三方原生窗口（见 src-tauri/src/native_panel.rs）。
 * 所以这里没有任何布局代码，页面只画上面那 48px。
 */

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

const win = getCurrentWindow();
const isDesktop = "__TAURI_INTERNALS__" in window;

async function stop(): Promise<void> {
  if (isDesktop) {
    try {
      // 后端会先结束子进程再关窗口；关窗口会让这个 webview 一起消失
      await invoke("native_launcher_stop");
      return;
    } catch {
      // 后端不在（例如浏览器里打开这个页面）就退回关窗口
    }
  }
  await win.close();
}

async function toggleMaximize(): Promise<void> {
  if (await win.isMaximized()) await win.unmaximize();
  else await win.maximize();
}

/**
 * 按住顶栏拖动窗口。
 *
 * data-tauri-drag-region 只认事件落在带属性的元素本身，点到里面任何子元素就不响应，
 * 用户的感觉就是「有时能拖有时不能」。所以自己接管（与主窗口 TopBar 同一套做法）。
 */
document.querySelector<HTMLElement>(".topbar")?.addEventListener("mousedown", (event) => {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, a, input, select, textarea, .winctl")) return;
  void win.startDragging().catch(() => undefined);
});

document.getElementById("stop")?.addEventListener("click", () => void stop());
document.getElementById("close")?.addEventListener("click", () => void stop());
document.getElementById("min")?.addEventListener("click", () => void win.minimize());
document.getElementById("max")?.addEventListener("click", () => void toggleMaximize());
