import { useSyncExternalStore } from "react";

/** 界面样式（页面布局）：默认（顶栏页签） / 枢纽（左侧导航栏）。 */
export type LayoutMode = "default" | "hub";

export const LAYOUT_KEY = "miyin.layout";

const listeners = new Set<() => void>();

function readStored(): LayoutMode {
  try {
    return localStorage.getItem(LAYOUT_KEY) === "hub" ? "hub" : "default";
  } catch {
    return "default";
  }
}

let current: LayoutMode = readStored();

function apply(mode: LayoutMode): void {
  document.documentElement.dataset.layout = mode;
}

export function readStoredLayout(): LayoutMode {
  return readStored();
}

export function writeStoredLayout(mode: LayoutMode): void {
  try {
    localStorage.setItem(LAYOUT_KEY, mode);
  } catch {
    /* 存不了就只在当次生效 */
  }
}

function emit(): void {
  for (const listener of listeners) listener();
}

/** 首屏布局必须在 render 前贴上去；?layout=hub 可用于预览。 */
export function applyInitialLayout(search = location.search): LayoutMode {
  const forced = new URLSearchParams(search).get("layout");
  current = forced === "hub" || forced === "default" ? forced : readStored();
  apply(current);
  return current;
}

export function setLayoutMode(mode: LayoutMode): void {
  if (mode === current) return;
  current = mode;
  writeStoredLayout(mode);
  apply(mode);
  emit();
}

export function useLayoutMode(): [LayoutMode, (mode: LayoutMode) => void] {
  const mode = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
    () => current,
  );
  return [mode, setLayoutMode];
}
