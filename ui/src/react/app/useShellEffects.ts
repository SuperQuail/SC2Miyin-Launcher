import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { repository } from "../../../package.json";

import { api } from "../../api/bridge";
import { contextMenuHandledRecently, showContextMenu } from "../lib/contextMenu";
import { dropHint, routePackageDrop, type DropBinding, type DropHint } from "../lib/packageDrop";
import { useAppState, type AppState } from "../state/AppState";

/** 会触发水波纹的元素选择器。新增组件时补充对应类名。 */
const RIPPLE_TARGETS =
  ".btn, .chip, .tab, .variant, .slot, .map, .target, .ctx__item, .group__head, .update-badge";

/**
 * 点击波纹：在按钮 / 卡片上按下时从落点扩散一圈。
 *
 * 采用全局监听而非给每个组件添加指令：界面中可点元素众多，此处按选择器统一处理，
 * 新增组件自动生效。
 */
function spawnRipple(event: MouseEvent): void {
  const target = (event.target as HTMLElement | null)?.closest<HTMLElement>(RIPPLE_TARGETS);
  if (!target || target.hasAttribute("disabled")) return;

  const rect = target.getBoundingClientRect();
  const style = getComputedStyle(target);

  // 放在独立的固定定位层中按目标矩形裁剪：目标重渲染会重写 className，
  // 挂在目标内部的波纹会丢失定位祖先并移到视口左上角。
  const layer = document.createElement("span");
  layer.className = "ripple-layer";
  layer.style.left = rect.left + "px";
  layer.style.top = rect.top + "px";
  layer.style.width = rect.width + "px";
  layer.style.height = rect.height + "px";
  layer.style.borderRadius = style.borderRadius;
  layer.style.color = style.color;

  // 直径取长边两倍，保证从任意位置点击都能铺满
  const size = Math.max(rect.width, rect.height) * 2;
  const dot = document.createElement("span");
  dot.className = "ripple";
  dot.style.width = dot.style.height = size + "px";
  dot.style.left = event.clientX - rect.left - size / 2 + "px";
  dot.style.top = event.clientY - rect.top - size / 2 + "px";
  layer.appendChild(dot);
  document.body.appendChild(layer);
  window.setTimeout(() => layer.remove(), 620);
}

/** 输入框里的剪切 / 复制 / 粘贴 / 全选。 */
async function editAction(element: HTMLElement, action: string): Promise<void> {
  const field = element as HTMLInputElement | HTMLTextAreaElement;

  if (action === "copy" || action === "cut") {
    const selected = field.value?.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0) ?? "";
    try {
      await navigator.clipboard.writeText(selected);
      if (action === "cut") {
        const start = field.selectionStart ?? 0;
        const end = field.selectionEnd ?? 0;
        field.value = field.value.slice(0, start) + field.value.slice(end);
        // 修改后通知 React，否则受控输入仍保留旧值
        field.dispatchEvent(new Event("input", { bubbles: true }));
      }
    } catch {
      // 剪贴板不可用时静默忽略，不弹出错误提示
    }
    return;
  }

  if (action === "paste") {
    try {
      const text = await navigator.clipboard.readText();
      const start = field.selectionStart ?? field.value.length;
      const end = field.selectionEnd ?? field.value.length;
      field.value = field.value.slice(0, start) + text + field.value.slice(end);
      field.selectionStart = field.selectionEnd = start + text.length;
      field.dispatchEvent(new Event("input", { bubbles: true }));
    } catch {
      // 读取剪贴板需要权限，被拒绝时静默忽略
    }
    return;
  }

  if (action === "selectAll") {
    field.focus();
    field.select();
  }
}

/**
 * 外壳挂载时注册的全局副作用。
 *
 * 统一通过 `latest` 读取当前状态：监听器与定时器只注册一次，而其中调用的动作每次渲染
 * 都会更新（React 不提供响应式 ref 自动同步最新值的机制）。
 */
export function useShellEffects() {
  const app = useAppState();
  const [dragging, setDragging] = useState<DropHint | null>(null);
  const receiver = useRef<DropBinding>(null);
  const latest = useRef<AppState>(app);
  latest.current = app;

  useEffect(() => {
    /**
     * 右键：**统一拦截浏览器原生菜单**。
     *
     * WebView 原生菜单包含「刷新 / 另存为 / 检查元素」，在桌面应用中不适用，
     * 因此整个窗口统一拦截并替换为自定义菜单：
     * - 组件已自行处理右键的（卡片、地图行…）使用组件自身菜单，通过时间戳识别
     * - **输入框内提供复制粘贴**，否则用户无法粘贴路径
     * - 其余位置使用默认菜单
     */
    const onContextMenu = (event: MouseEvent): void => {
      event.preventDefault();
      if (contextMenuHandledRecently()) return;

      const editable = (event.target as HTMLElement | null)?.closest<HTMLElement>(
        "input, textarea, [contenteditable='true']",
      );

      if (editable) {
        showContextMenu(
          event,
          [
            { id: "cut", label: "剪切" },
            { id: "copy", label: "复制" },
            { id: "paste", label: "粘贴" },
            { id: "selectAll", label: "全选", separatorBefore: true },
          ],
          (id) => void editAction(editable, id),
        );
        return;
      }

      showContextMenu(
        event,
        [
          { id: "refresh", label: "刷新数据" },
          { id: "settings", label: "设置", separatorBefore: true },
          { id: "repo", label: "项目主页" },
        ],
        (id) => {
          if (id === "refresh") void latest.current.installation.bootstrap();
          if (id === "settings") latest.current.nav.setView("settings");
          if (id === "repo") void api.openUrl(repository);
        },
      );
    };

    const onMouseDown = (event: MouseEvent): void => spawnRipple(event);

    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("contextmenu", onContextMenu);

    void latest.current.installation.bootstrap();

    // 启动时检查是否存在另一份待合并的 data；排在更新检查之前，因为它更关乎数据安全
    const mergeTimer = setTimeout(() => void latest.current.merge.check(), 600);
    // **启动即自动检查更新**，无须用户手动触发；稍作延后，避免与启动时的战役库读取争用
    const updateTimer = setTimeout(() => void latest.current.update.autoCheckUpdate(), 1200);
    // 可选工具默认静默安装，排在更新检查之后（更新检查优先级更高）
    const toolsTimer = setTimeout(() => void latest.current.ensureTools(), 2600);

    let cancelled = false;
    let started: DropBinding | undefined;
    let stopWatching: (() => void) | null = null;
    // 浏览器演示模式不提供该 API，静默跳过
    if (latest.current.isDesktop) {
      try {
        void getCurrentWebview()
          .onDragDropEvent((event) => {
            const payload = event.payload;

            if (cancelled) return;
            if (payload.type === "enter" || payload.type === "over") {
              if (payload.type === "enter" || started === undefined) {
                started = receiver.current;
                setDragging(dropHint(started));
              }
            } else if (payload.type === "leave") {
              started = undefined;
              setDragging(null);
            } else if (payload.type === "drop") {
              setDragging(null);
              const app = latest.current;
              routePackageDrop(payload.paths, started, receiver.current, (paths) => {
                // 通用导入仍支持批量，已在安装页时直接追加，保留自制战役归属。
                if (app.nav.view !== "install") app.nav.openInstall(app.nav.view === "custom" ? "custom" : "campaign");
                app.library.setDroppedPackages(paths);
              }, (message) => app.notify("warning", message), () => receiver.current);
              started = undefined;
            }
          })
          .then((unlisten) => {
            if (cancelled) unlisten();
            else stopWatching = unlisten;
          })
          .catch(() => {
            stopWatching = null;
          });
      } catch {
        stopWatching = null;
      }
    }

    return () => {
      cancelled = true;
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("contextmenu", onContextMenu);
      clearTimeout(mergeTimer);
      clearTimeout(updateTimer);
      clearTimeout(toolsTimer);
      stopWatching?.();
    };
  }, []);

  return { dragging, receiver };
}
