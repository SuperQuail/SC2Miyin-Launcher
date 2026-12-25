// 演示后端：启动器内嵌浏览器（哔哩哔哩页与弹幕小窗）。
import type { BilibiliBrowserState, LauncherApi } from "../types";

import { delay } from "./fixtures";

const demoLogin = encodeURIComponent(
  JSON.stringify({ isLogin: true, uname: "弥音演示", mid: 10001, face: "", error: null }),
);

const demoState: BilibiliBrowserState = {
  url: "https://www.bilibili.com/",
  title: "哔哩哔哩",
  loading: false,
  login: demoLogin,
  risk: false,
};

export const bilibiliDemo = {
  // 演示模式没有 Tauri 子 WebView：接口照常返回，页面用占位层说明。
  bilibiliShow: () => delay(undefined),
  bilibiliHide: () => delay(undefined),
  bilibiliNavigate: () => delay(undefined),
  bilibiliBack: () => delay(undefined),
  bilibiliForward: () => delay(undefined),
  bilibiliReload: () => delay(undefined),
  bilibiliRefreshLogin: () => delay(true),
  bilibiliState: () => delay({ ...demoState }),
  openBilibiliMini: () => delay(undefined),
  onBilibiliState: async () => () => {},
  onBilibiliLogin: async () => () => {},
} satisfies Partial<LauncherApi>;
