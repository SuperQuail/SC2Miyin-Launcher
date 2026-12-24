import { useCallback, useEffect, useState } from "react";

/**
 * 开发者模式。
 *
 * 存储位置：`localStorage`。它是开关而非业务数据，不写入 `data/`；换机或重装启动器后
 * 需要重新开启，这样也不会把作者模式带给普通用户。
 *
 * 读取方（lib/router.ts）在启动时直接读取 localStorage，因此此处无须广播事件；
 * 只有本 hook 的宿主需要重渲染。
 */
const KEY = "miyin.devMode";

/** 当前是否开启。 */
export function isDevMode(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    // 隐私模式等场景无法读取时，视为未开启
    return false;
  }
}

/** 设置开关状态。 */
export function setDevMode(on: boolean): void {
  try {
    if (on) localStorage.setItem(KEY, "1");
    else localStorage.removeItem(KEY);
  } catch {
    // 隐私模式等场景无法写入时，视为未开启，不抛出错误
  }
}

/** 供设置页使用的开关状态。 */
export function useDevMode(): [boolean, (on: boolean) => void] {
  const [on, setOn] = useState(() => isDevMode());

  // 其他标签页修改时同步
  useEffect(() => {
    const sync = () => setOn(isDevMode());
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  const toggle = useCallback((next: boolean) => {
    setDevMode(next);
    setOn(next);
  }, []);

  return [on, toggle];
}

/**
 * 「增强模式」是「开发者模式」的别名，保留以支持按该名称引用。
 */
export const isEnhancedMode = isDevMode;
export const setEnhancedMode = setDevMode;
export const useEnhancedMode = useDevMode;
