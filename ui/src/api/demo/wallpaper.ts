// 演示后端：自定义壁纸选择返回内置壁纸地址，模拟后端复制后回传 data URL 的形态。
import type { LauncherApi } from "../types";

let imported = "";

export const wallpaperDemo: Pick<LauncherApi, "pickCustomWallpaper" | "loadCustomWallpaper"> = {
  pickCustomWallpaper: async () => {
    imported = "/wallpapers/wallpaper-2.jpg";
    return imported;
  },
  loadCustomWallpaper: async () => imported,
};
