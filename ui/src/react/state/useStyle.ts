import { useSyncExternalStore } from "react";

/** 控件样式：经典（现有） / Ring UI（JetBrains 紧凑）。页面布局另见 useLayout.ts。 */
export type StyleMode = "classic" | "ring";

export const STYLE_KEY = "miyin.style";

const listeners = new Set<() => void>();

function readStored(): StyleMode {
  try {
    return localStorage.getItem(STYLE_KEY) === "ring" ? "ring" : "classic";
  } catch {
    return "classic";
  }
}

let current: StyleMode = readStored();

function apply(mode: StyleMode): void {
  document.documentElement.dataset.style = mode;
}

export function readStoredStyle(): StyleMode {
  return readStored();
}

export function writeStoredStyle(mode: StyleMode): void {
  try {
    localStorage.setItem(STYLE_KEY, mode);
  } catch {
    /* 存不了就只在当次生效 */
  }
}

function emit(): void {
  for (const listener of listeners) listener();
}

/** 首屏样式必须在 render 前贴上去；?style=ring 可用于预览。 */
export function applyInitialStyle(search = location.search): StyleMode {
  const forced = new URLSearchParams(search).get("style");
  current = forced === "ring" || forced === "classic" ? forced : readStored();
  apply(current);
  return current;
}

export function setStyleMode(mode: StyleMode): void {
  if (mode === current) return;
  current = mode;
  writeStoredStyle(mode);
  apply(mode);
  emit();
}

export function useStyleMode(): [StyleMode, (mode: StyleMode) => void] {
  const mode = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
    () => current,
  );
  return [mode, setStyleMode];
}
