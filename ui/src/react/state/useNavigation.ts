import { useCallback, useState } from "react";

import { useTabMode } from "../lib/tabMode";
import { useEnhancedMode } from "../lib/devMode";
import { back, navigate, useRoute, type ViewId } from "../lib/router";

export interface NavigationApi {
  /** 顶层视图 —— 来自 URL 的 `?view=`（见 docs/navigation.md）。 */
  view: ViewId;
  setView: (view: ViewId) => void;
  /** 作弊码这类查询工具走弹层，不占标签位。 */
  cheatsOpen: boolean;
  openCheats: () => void;
  closeCheats: () => void;
  enhanced: boolean;
  setEnhanced: (enabled: boolean) => void;
  /** 开发者页是独立入口（AGENTS §18），整页跳过去。 */
  openDevPage: () => void;
  /** 安装页的入口：战役包还是自制战役包（决定预检按哪套规则认归属）—— 来自 `?entry=`。 */
  installEntry: "campaign" | "custom";
  /** 进「导入战役包」页。**先到页面、再在那里选文件** —— 别一上来就弹系统选择器。 */
  openInstall: (entry?: "campaign" | "custom") => void;
  /** 回上一处（装完 / 返回）。 */
  back: () => void;
}

/**
 * 导航状态全在 URL 里，这里只是把它读出来 + 提供几个动作。
 *
 * 以前 `view` 是自己的 useState（刷新就丢）、`installReturn` 专门记"从哪来"
 * （自制战役页那条路忘了适配就是 bug）—— 现在都不用：`?view=&slot=` 就是状态，
 * 回原处一律 `back()`。
 */
export function useNavigation(): NavigationApi {
  const [enhanced, setEnhanced] = useEnhancedMode();
  const route = useRoute();
  const { visible } = useTabMode();
  const [cheatsOpen, setCheatsOpen] = useState(false);

  /** 切页是**页面级**跳转：push，能 back 回上一页。 */
  const setView = useCallback((view: ViewId) => navigate({ view }), []);

  const openCheats = useCallback(() => setCheatsOpen(true), []);
  const closeCheats = useCallback(() => setCheatsOpen(false), []);

  const openDevPage = useCallback(() => {
    location.href = "/ide.html";
  }, []);

  const openInstall = useCallback((entry: "campaign" | "custom" = "campaign") => {
    // 只写"位置"：当前页与 `?slot=` 都留着，装完 back() 就回到原处
    navigate({ view: "install", entry });
  }, []);

  return {
    // 历史记录和深链也遵循界面模式。存档服务始终由 AppState 持有。
    view: !enhanced && (route.view === "room" || ((route.view === "wheel" || route.view === "mods" || route.view === "saves") && !visible.includes(route.view))) ? "settings" : route.view,
    setView,
    cheatsOpen,
    openCheats,
    closeCheats,
    enhanced,
    setEnhanced,
    openDevPage,
    installEntry: route.entry === "custom" ? "custom" : "campaign",
    openInstall,
    back,
  };
}
