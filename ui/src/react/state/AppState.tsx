import { createContext, useCallback, useContext, useState, type ReactNode } from "react";

import { isDesktop } from "../../api/bridge";
import { useBusy } from "./useBusy";
import { CapabilitiesProvider } from "./useCapabilities";
import { useCompanion, type CompanionApi } from "./useCompanion";
import { useInstallation, type InstallationApi } from "./useInstallation";
import { useLibrary, type LibraryApi } from "./useLibrary";
import { useMerge, type MergeApi } from "./useMerge";
import { useNavigation, type NavigationApi } from "./useNavigation";
import { useNotify, type Notify, type Toast } from "./useNotify";
import { useSaves, type SavesApi } from "./useSaves";
import { useSiteLinks, type SiteLinksApi } from "./useSiteLinks";
import { useTheme, type ThemeApi } from "./useTheme";
import { useTools } from "./useTools";
import { useUpdate, type UpdateApi } from "./useUpdate";

/**
 * 外壳的全局状态，按领域拆分。
 *
 * 每个领域一个 hook，跨页面共享的部分在此组装为 context：不使用集中式全能对象，
 * 也不依赖模块级单例。
 */
export interface AppState {
  /** 是否运行在 Tauri 桌面壳内。 */
  isDesktop: boolean;
  notify: Notify;
  /** 提示队列，最新的在前（右下角堆叠） */
  toasts: Toast[];
  /** 关闭指定提示（✕ 按钮使用），按 id 精确定位 */
  dismiss: (id: number) => void;
  /** 鼠标悬停在提示堆叠上时暂停全部倒计时，移开后继续 */
  pauseToasts: () => void;
  resumeToasts: () => void;
  /** 是否有会写盘的动作正在执行。 */
  busy: boolean;
  /** 是否正在读取战役库。 */
  loading: boolean;
  installation: InstallationApi;
  library: LibraryApi;
  /** 战役自带的控制面板后端（关闭窗口后仍运行）。 */
  companion: CompanionApi;
  /** 启动时的数据合并（本地数据 -> 游戏目录数据）。 */
  merge: MergeApi;
  saves: SavesApi;
  update: UpdateApi;
  theme: ThemeApi;
  nav: NavigationApi;
  sites: SiteLinksApi;
  /** 启动时安装可选工具（默认静默）。 */
  ensureTools: () => Promise<void>;
}

const AppStateContext = createContext<AppState | null>(null);

export function AppStateProvider({ children }: { children: ReactNode }) {
  const { toasts, notify, dismiss, pause: pauseToasts, resume: resumeToasts } = useNotify();
  const { busy, run: runBusy } = useBusy();
  const [loading, setLoading] = useState(false);
  const [ready, setReady] = useState(false);

  const theme = useTheme();
  const sites = useSiteLinks();
  const nav = useNavigation({ notify });

  const library = useLibrary({ notify, busy: runBusy, setLoading });
  const companion = useCompanion({ notify });
  const installation = useInstallation({
    notify,
    ready,
    setReady,
    setLoading,
    refreshLibrary: library.refresh,
    applySlots: library.setSlots,
  });
  const saves = useSaves({ notify, busy: runBusy, refreshLibrary: library.refresh });
  const merge = useMerge({ notify });

  const openSettings = useCallback(() => nav.setView("settings"), [nav.setView]);
  const update = useUpdate({ notify, onOpenSettings: openSettings });
  const { ensureTools } = useTools({ notify });

  const value: AppState = {
    isDesktop,
    notify,
    toasts,
    dismiss,
    pauseToasts,
    resumeToasts,
    busy,
    loading,
    installation,
    library,
    companion,
    merge,
    saves,
    update,
    theme,
    nav,
    sites,
    ensureTools,
  };

  // 平台能力挂在最外层：各入口（原生启动器托管 / 提权 / 自动更新 / 工具）按能力隐藏
  return (
    <CapabilitiesProvider>
      <AppStateContext.Provider value={value}>{children}</AppStateContext.Provider>
    </CapabilitiesProvider>
  );
}

export function useAppState(): AppState {
  const value = useContext(AppStateContext);
  if (!value) throw new Error("useAppState 只能在 AppStateProvider 内使用");
  return value;
}
