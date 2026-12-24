/**
 * 让 webview 不具备浏览器行为：**页面层**的兜底。
 *
 * 硬开关在 Rust 侧（`src-tauri/src/lib.rs` 的 `tame_webview`）：关闭 WebView2 的
 * 浏览器加速键与原生右键菜单。本模块补充三项：
 * 1. 浏览器演示模式（无 WebView2 硬开关）下同样拦截；
 * 2. 硬开关无法覆盖的窗口级组合键（Ctrl+W / Ctrl+T…）尽量拦截；
 * 3. 拖文件进窗口、中键点击、Ctrl+滚轮缩放等会暴露浏览器行为的默认操作。
 *
 * 右键菜单不在本模块处理：两个入口各自有 `onContextMenu` 兜底（AGENTS §18.2）。
 */

/** 是否为 macOS（按 navigator.platform 判断；用于文案与快捷键提示）。 */
export const isMac =
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || "");

/** 要拦掉的组合：修饰键顺序固定为 ctrl → alt → shift → 键名（小写）。 */
const BLOCKED = new Set([
  "ctrl+r",
  "ctrl+shift+r",
  "f5", // 刷新
  "ctrl+p", // 打印
  "ctrl+u", // 查看源码
  "ctrl+f", // 浏览器查找：开发者页留给编辑器，通过 allow 放行
  "ctrl+0",
  "ctrl+=",
  "ctrl++",
  "ctrl+-", // 缩放
  // 前进后退。**注意**：用户侧用 Alt+←/→ 做战役卡片排序（views/campaigns/useSlotOrder.ts），
  // 该监听在 window 捕获阶段注册。此处使用 preventDefault + stopPropagation，同一节点上
  // 后注册的监听仍会执行，排序不受影响。**不要改成 stopImmediatePropagation**，否则该
  // 快捷键将失效。
  "alt+arrowleft",
  "alt+arrowright",
  "f12",
  "ctrl+shift+i",
  "ctrl+shift+j",
  "ctrl+shift+c", // 开发者工具
  "f7", // 光标浏览
]);

/** 单次按键 → 归一化的组合串（macOS 的 ⌘ 按 ctrl 处理）。 */
export function comboOf(event: KeyboardEvent): string {
  const parts: string[] = [];
  if (event.ctrlKey || (isMac && event.metaKey)) parts.push("ctrl");
  if (event.altKey) parts.push("alt");
  if (event.shiftKey) parts.push("shift");
  parts.push(event.key.toLowerCase());
  return parts.join("+");
}

/** 该不该拦。allow 里的组合原样放过（大小写不敏感）。 */
export function shouldBlock(event: KeyboardEvent, allow: string[] = []): boolean {
  if (event.defaultPrevented) return false; // 页面已自行处理
  const combo = comboOf(event);
  if (allow.some((item) => item.toLowerCase() === combo)) return false;
  return BLOCKED.has(combo);
}

export type GuardOptions = {
  /** 放行的组合，例如开发者页的 `["Ctrl+F", "F12"]`（编辑器需要自带的查找与调试工具）。 */
  allow?: string[];
};

/** 安装拦截并返回卸载函数（用于测试与热更新）。 */
export function installWebviewGuards(options: GuardOptions = {}): () => void {
  const allow = options.allow ?? [];

  const onKeyDown = (event: KeyboardEvent) => {
    if (!shouldBlock(event, allow)) return;
    event.preventDefault();
    event.stopPropagation();
  };
  // 把文件拖到窗口空白处会触发浏览器导航。页面自身的 drop 目标会先 preventDefault，此处仅作兜底。
  const onDrag = (event: DragEvent) => {
    if (!event.defaultPrevented) event.preventDefault();
  };
  // 中键点击 = 新窗口 / 新标签
  const onAuxClick = (event: MouseEvent) => {
    if (event.button !== 1) return;
    event.preventDefault();
    event.stopPropagation();
  };
  // Ctrl+滚轮 = 页面缩放
  const onWheel = (event: WheelEvent) => {
    if (event.ctrlKey) event.preventDefault();
  };

  addEventListener("keydown", onKeyDown, true);
  addEventListener("dragover", onDrag, false);
  addEventListener("drop", onDrag, false);
  addEventListener("auxclick", onAuxClick, true);
  addEventListener("wheel", onWheel, { passive: false, capture: true });

  return () => {
    removeEventListener("keydown", onKeyDown, true);
    removeEventListener("dragover", onDrag, false);
    removeEventListener("drop", onDrag, false);
    removeEventListener("auxclick", onAuxClick, true);
    removeEventListener("wheel", onWheel, { capture: true });
  };
}
