/**
 * 浏览器演示后端。
 *
 * 没有 Tauri 运行时（例如直接用浏览器打开 `vite dev`）时，`bridge.ts` 用它替代真实后端，
 * 界面可以脱离桌面壳独立开发与截图验证。夹具与实现按域拆分在同目录：
 * campaign / versions / patches / saves / mods / hotkeys / install / platform /
 * update / dev / permission / fixtures。
 */
import type { LauncherApi } from "../types";

import { bilibiliDemo } from "./bilibili";
import { campaignDemo } from "./campaign";
import { devDemo } from "./dev";
import { hotkeysDemo } from "./hotkeys";
import { installDemo } from "./install";
import { modDemo } from "./mods";
import { patchesDemo } from "./patches";
import { platformDemo } from "./platform";
import { permissionDemo } from "./permission";
import { savesDemo } from "./saves";
import { updateDemo } from "./update";
import { versionsDemo } from "./versions";
import { wallpaperDemo } from "./wallpaper";

/** 各域拼装成与真实桥同形的接口表；缺少任一方法都会在编译期报出。 */
export const demo: LauncherApi = {
  ...campaignDemo,
  ...bilibiliDemo,
  ...versionsDemo,
  ...patchesDemo,
  inspectIncrementalPatch: async () => null,
  previewIncrementalPatch: async () => { throw new Error("演示模式不含增量补丁包。"); },
  applyIncrementalPatch: async () => { throw new Error("演示模式不含增量补丁包。"); },
  listIncrementalPatchBackups: async () => [],
  rollbackIncrementalPatch: async () => { throw new Error("演示模式不含版本备份。"); },
  deleteIncrementalPatchBackup: async () => { throw new Error("演示模式不含版本备份。"); },
  ...savesDemo,
  ...modDemo,
  ...hotkeysDemo,
  ...installDemo,
  platformCapabilities: async () => platformDemo,
  ...updateDemo,
  ...wallpaperDemo,
  ...devDemo,
  ...permissionDemo,
};

export {
  demoActivationConflicts,
  demoClearMapsAndMods,
  demoDeploymentConflicts,
  demoDisableDeployConflicts,
} from "./campaign";
export { delay } from "./fixtures";
