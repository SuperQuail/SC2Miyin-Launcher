import { useSyncExternalStore } from "react";

import {
  isCustomCursorEnabled,
  setCustomCursorEnabled,
  subscribeCustomCursor,
} from "../../api/customCursor";

/**
 * 设置页的「启动器内使用自定义鼠标指针」开关。
 *
 * 读写与样式改写都在 `api/customCursor.ts`（框架无关，开发者页入口也用它）；
 * 这里只把它接成 React 状态。默认开启，存 `localStorage`（本机界面偏好，不进 data/）。
 */
export function useCustomCursor(): [boolean, (enabled: boolean) => void] {
  const enabled = useSyncExternalStore(
    subscribeCustomCursor,
    isCustomCursorEnabled,
    () => true,
  );
  return [enabled, setCustomCursorEnabled];
}
