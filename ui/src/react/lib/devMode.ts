import { useCallback, useEffect, useState } from "react";

/** 增强模式只控制本机入口可见性，旧开发者开关不自动升级。 */
const KEY = "miyin.enhancedMode";

/** 现在开着吗。 */
export function isEnhancedMode(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

/** 开关它。 */
export function setEnhancedMode(on: boolean): void {
  try {
    if (on) localStorage.setItem(KEY, "1");
    else localStorage.removeItem(KEY);
  } catch {
    // 隐私模式之类写不进去 —— 仍保留本次会话的选择
  }
}

/** 由导航层持有，设置和顶栏共用。 */
export function useEnhancedMode(): [boolean, (on: boolean) => void] {
  const [on, setOn] = useState(() => isEnhancedMode());

  // 别的标签页改了也跟上
  useEffect(() => {
    const sync = () => setOn(isEnhancedMode());
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  const toggle = useCallback((next: boolean) => {
    setEnhancedMode(next);
    setOn(next);
  }, []);

  return [on, toggle];
}
