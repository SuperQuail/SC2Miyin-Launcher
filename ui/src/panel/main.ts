/**
 * 战役控制面板窗口的外壳：启动器自己的顶栏 + 内嵌第三方面板页。
 *
 * 第三方面板只占下面那一块 —— 返回入口由我们保证，不指望它们自己提供。
 * 浏览器演示模式（没有 Tauri）时从查询串取 url / name，方便单独截图验证。
 */

import { panelApi, type PanelAction, type PanelInfo } from "../api/panelBridge";

const isDesktop = "__TAURI_INTERNALS__" in window;
const params = new URLSearchParams(location.search);

const nameEl = document.getElementById("name") as HTMLElement;
const frame = document.getElementById("frame") as HTMLIFrameElement;
const empty = document.getElementById("empty") as HTMLElement;
const emptyText = document.getElementById("empty-text") as HTMLElement;

function showEmpty(text: string): void {
  emptyText.textContent = text;
  empty.hidden = false;
}

async function act(action: PanelAction): Promise<void> {
  if (!isDesktop) return;
  try {
    await panelApi.act(action);
  } catch {
    // 窗口正在关闭 / 后端已经停了：什么都不做比弹错误好
  }
}

async function boot(): Promise<void> {
  let info: PanelInfo | null = null;
  if (isDesktop) {
    try {
      info = await panelApi.info();
    } catch {
      info = null;
    }
  }
  if (!info) {
    const url = params.get("url");
    if (url) info = { url, name: params.get("name") ?? "控制面板" };
  }
  if (!info) {
    showEmpty("没有拿到控制面板地址，请回到启动器重新进入。");
    return;
  }

  const target = info;
  nameEl.textContent = target.name;
  document.title = target.name + " · 控制面板";
  frame.src = target.url;

  document.getElementById("browser")?.addEventListener("click", () => {
    void panelApi.openExternal(target.url).catch(() => undefined);
  });
}

document.getElementById("back")?.addEventListener("click", () => void act("back"));
document.getElementById("stop")?.addEventListener("click", () => void act("stop"));
document.getElementById("min")?.addEventListener("click", () => void act("minimize"));
document.getElementById("max")?.addEventListener("click", () => void act("toggle-maximize"));
document.getElementById("close")?.addEventListener("click", () => void act("hide"));

void boot();
