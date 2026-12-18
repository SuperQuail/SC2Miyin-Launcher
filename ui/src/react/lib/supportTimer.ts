import { useEffect, useSyncExternalStore } from "react";

/**
 * 首页「SC2绝迹」投稿提醒定时器。
 *
 * 默认打开；存 `localStorage`（与主题、界面样式一样是本机界面偏好，不进 data/）。
 * 关闭后不启动定时器，也不预取投稿；点击按钮仍可打开投稿页。
 */
export const SUPPORT_TIMER_KEY = "miyin.supportTimer";

const listeners = new Set<() => void>();

function read(): boolean {
  try {
    return localStorage.getItem(SUPPORT_TIMER_KEY) !== "0";
  } catch {
    // 读不到本地存储时按默认打开处理。
    return true;
  }
}

function emit(): void {
  for (const listener of listeners) listener();
}

export function isSupportTimerEnabled(): boolean {
  return read();
}

export function setSupportTimerEnabled(enabled: boolean): void {
  try {
    if (enabled) localStorage.removeItem(SUPPORT_TIMER_KEY);
    else localStorage.setItem(SUPPORT_TIMER_KEY, "0");
  } catch {
    // 存不了就只在当次生效。
  }
  emit();
}

export function useSupportTimer(): [boolean, (enabled: boolean) => void] {
  const enabled = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    read,
    () => true,
  );

  useEffect(() => {
    const sync = () => emit();
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  return [enabled, setSupportTimerEnabled];
}
