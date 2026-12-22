/**
 * 启动器内的自定义鼠标指针（弥音 · 绯红星晶刃 v0.1.0，上游仓库见 {@link CUSTOM_CURSOR_REPO}）。
 *
 * 设置页的「启动器内使用自定义鼠标指针」默认开启：开启后把界面里所有
 * `cursor: <关键字>` 换成 `ui/public/cursors/miyin/pointer/` 下对应的 32 px PNG，
 * 关闭后原样还原。不依赖 React —— 用户侧与开发者页两个入口都能直接引。
 *
 * 为什么用 PNG 而不是上游的 `.ani`：CSS `cursor` 只认普通图片格式，
 * WebView2 不会解码 RIFF/ANIM 动画光标，`url(...ani)` 会整条失效并退回系统指针。
 * PNG 是从每个 `.ani` 首帧内嵌的 32 px 档原样取出的（未缩放），热点也是同档自带的。
 *
 * 为什么改写样式表而不是叠一层 `* { cursor: … !important }`：
 * 界面里有 pointer / text / not-allowed / progress / grab / col-resize 等多种语义，
 * 一刀切会把它们全压成默认箭头。逐条把「关键字」换成「指针图 + 原关键字作回退」，
 * 既保留原来的交互提示，又不动 CSS 的选择器与优先级。
 */

/** 本机界面偏好（`localStorage`）：`"0"` 表示关闭，缺省为开启。 */
export const CUSTOM_CURSOR_KEY = "miyin.customCursor";

/** 上游指针项目（弥音鼠标指针）的 GitHub 仓库。 */
export const CUSTOM_CURSOR_REPO = "https://github.com/HXHndj/miyin-cursor";

/** 指针图片在前端的存放目录（对应 `ui/public/cursors/miyin/pointer/`）。 */
export const CUSTOM_CURSOR_ROOT = "/cursors/miyin/pointer/";

interface CursorImage {
  file: string;
  /** 热点横坐标（32 px 帧自带的热点）。 */
  x: number;
  /** 热点纵坐标。 */
  y: number;
}

/** 32 px 帧的统一热点（上游「统一热点零跳动」设计）。 */
const ARROW: CursorImage = { file: "normal-select.png", x: 5, y: 5 };

/** CSS cursor 关键字 → 对应的弥音指针。 */
const KEYWORD_IMAGES: Record<string, CursorImage> = {
  default: ARROW,
  pointer: { file: "link.png", x: 5, y: 5 },
  text: { file: "text-select.png", x: 5, y: 5 },
  "vertical-text": { file: "text-select.png", x: 5, y: 5 },
  crosshair: { file: "precision-select.png", x: 5, y: 5 },
  cell: { file: "precision-select.png", x: 5, y: 5 },
  wait: { file: "busy.png", x: 5, y: 5 },
  progress: { file: "work.png", x: 5, y: 5 },
  help: { file: "help-select.png", x: 5, y: 5 },
  "not-allowed": { file: "unavailable.png", x: 5, y: 5 },
  "no-drop": { file: "unavailable.png", x: 5, y: 5 },
  move: { file: "move.png", x: 5, y: 5 },
  "all-scroll": { file: "move.png", x: 5, y: 5 },
  grab: { file: "move.png", x: 5, y: 5 },
  grabbing: { file: "move.png", x: 5, y: 5 },
  alias: { file: "alternate-select.png", x: 5, y: 5 },
  copy: { file: "alternate-select.png", x: 5, y: 5 },
  "col-resize": { file: "horizontal-resize.png", x: 5, y: 5 },
  "ew-resize": { file: "horizontal-resize.png", x: 5, y: 5 },
  "row-resize": { file: "vertical-resize.png", x: 5, y: 5 },
  "ns-resize": { file: "vertical-resize.png", x: 5, y: 5 },
  "nwse-resize": { file: "diagonal-resize-1.png", x: 5, y: 5 },
  "nesw-resize": { file: "diagonal-resize-2.png", x: 5, y: 5 },
};

/** 指针文件的完整 URL。 */
export function cursorUrl(file: string): string {
  return CUSTOM_CURSOR_ROOT + file;
}

/** 把一个 CSS cursor 关键字换成弥音指针；不认识的返回 `null`。 */
export function withMiyinCursor(keyword: string): string | null {
  const image = KEYWORD_IMAGES[keyword.trim().toLowerCase()];
  if (!image) return null;
  return `url("${cursorUrl(image.file)}") ${image.x} ${image.y}, ${keyword}`;
}

interface Rewritten {
  value: string;
  priority: string;
}

/** 被改过的规则 → 原值，关闭时按它还原。 */
const rewritten = new Map<CSSStyleRule, Rewritten>();

// 初值直接读本机开关（缺省开启）：即使入口还没调 applyInitialCursor，界面状态也是对的。
let enabled = readCustomCursorEnabled();
let hooksInstalled = false;
let scheduled = false;
const listeners = new Set<() => void>();

/** 读本机开关：默认开启，只有显式存了 `"0"` 才算关闭。 */
export function readCustomCursorEnabled(): boolean {
  try {
    return localStorage.getItem(CUSTOM_CURSOR_KEY) !== "0";
  } catch {
    // 读不到本地存储时按默认开启处理。
    return true;
  }
}

/** 当前是否正在使用自定义指针。 */
export function isCustomCursorEnabled(): boolean {
  return enabled;
}

function rewriteRule(rule: CSSStyleRule): void {
  const raw = rule.style.getPropertyValue("cursor").trim();
  if (!raw || raw.includes("url(")) return;
  const replacement = withMiyinCursor(raw);
  if (!replacement) return;
  const priority = rule.style.getPropertyPriority("cursor");
  if (!rewritten.has(rule)) rewritten.set(rule, { value: raw, priority });
  rule.style.setProperty("cursor", replacement, priority);
}

function walkRules(rules: CSSRuleList): void {
  for (const rule of Array.from(rules)) {
    if (rule instanceof CSSStyleRule) rewriteRule(rule);
    // @media / @supports / @layer 与 CSS 嵌套规则里的子规则。
    if ("cssRules" in rule) {
      try {
        walkRules((rule as CSSGroupingRule).cssRules);
      } catch {
        // 取不到的规则集直接跳过。
      }
    }
  }
}

function rewriteSheets(): void {
  if (!enabled) return;
  for (const sheet of Array.from(document.styleSheets)) {
    let rules: CSSRuleList | null = null;
    try {
      rules = sheet.cssRules;
    } catch {
      // 跨源样式表读不到规则，跳过。
      continue;
    }
    if (rules) walkRules(rules);
  }
  document.documentElement?.style.setProperty(
    "cursor",
    `url("${cursorUrl(ARROW.file)}") ${ARROW.x} ${ARROW.y}, auto`,
  );
}

function restoreSheets(): void {
  for (const [rule, original] of rewritten) {
    rule.style.setProperty("cursor", original.value, original.priority);
  }
  rewritten.clear();
  document.documentElement?.style.removeProperty("cursor");
}

function apply(next: boolean): void {
  enabled = next;
  if (enabled) rewriteSheets();
  else restoreSheets();
}

/** 稍后补扫一遍：新插入的 <style> / 加载完成的 <link> 里也可能带 cursor 规则。 */
function scheduleRescan(): void {
  if (scheduled) return;
  scheduled = true;
  queueMicrotask(() => {
    scheduled = false;
    if (enabled) rewriteSheets();
  });
}

function emit(): void {
  for (const listener of listeners) listener();
}

function installHooks(): void {
  if (hooksInstalled || typeof document === "undefined") return;
  hooksInstalled = true;

  const head = document.head ?? document.documentElement;
  if (head && typeof MutationObserver !== "undefined") {
    const observer = new MutationObserver((records) => {
      for (const record of records) {
        for (const node of Array.from(record.addedNodes)) {
          if (node instanceof HTMLLinkElement) {
            node.addEventListener("load", scheduleRescan);
          }
        }
      }
      if (enabled) scheduleRescan();
    });
    observer.observe(head, { childList: true, subtree: false });
  }

  // 整页加载完成后再补扫一遍：<link> 里的样式表可能在首帧调用时还没就绪。
  window.addEventListener("load", scheduleRescan);

  // 另一个窗口改了开关，这里跟着变（同一来源的 localStorage 共享）。
  window.addEventListener("storage", (event) => {
    if (event.key !== null && event.key !== CUSTOM_CURSOR_KEY) return;
    apply(readCustomCursorEnabled());
    emit();
  });
}

/**
 * 首帧调用：按本机开关决定是否启用自定义指针，并挂上样式表监听。
 *
 * 两个前端入口（`main.tsx` / `ide/main.tsx`）都要在 render 之前调它，
 * 否则界面会先闪一下系统指针。
 */
export function applyInitialCursor(): boolean {
  installHooks();
  apply(readCustomCursorEnabled());
  return enabled;
}

/** 设置页开关：写入本机偏好并立即生效。 */
export function setCustomCursorEnabled(next: boolean): void {
  try {
    if (next) localStorage.removeItem(CUSTOM_CURSOR_KEY);
    else localStorage.setItem(CUSTOM_CURSOR_KEY, "0");
  } catch {
    // 存不了就只在当次生效。
  }
  apply(next);
  emit();
}

/** 订阅开关变化（React 侧的 `useSyncExternalStore` 用）。 */
export function subscribeCustomCursor(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
