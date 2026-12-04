import { useCallback, useEffect, useRef, useState } from "react";

import { api, isDesktop } from "../../api/bridge";
import {
  bindCompanionChanged,
  bindCompanionExit,
  bindCompanionQuitBlocked,
} from "../../api/companionWindow";
import { errorText } from "../../api/errors";
import type { CompanionRunning } from "../../api/types";
import { openCompanionPanel } from "../lib/companion";
import type { Notify } from "./useNotify";

/** 面板后端 + 退出确认。 */
export interface CompanionApi {
  /** 当前在跑的面板后端；查询失败时保留最后一次成功快照。 */
  running: CompanionRunning[];
  /** 最近一次状态查询失败，当前列表可能已过时。 */
  unknown: boolean;
  /** 非空 = 还有后端在跑时用户点了退出，要弹确认框。 */
  quitPrompt: CompanionRunning[] | null;
  /** 在启动器里打开 / 唤回某个版本的面板。 */
  open: (campaignId: string, variantId: string) => Promise<void>;
  /** 在系统浏览器里打开同一个地址（后端已经在跑就复用）。 */
  openInBrowser: (campaignId: string, variantId: string) => Promise<void>;
  /** 结束某个版本的面板后端（卡片上的「结束」）。 */
  stop: (campaignId: string, variantId: string) => Promise<void>;
  /** 重新读一遍在跑的面板。 */
  refresh: () => Promise<void>;
  /** 确认框：结束全部面板并退出。 */
  quit: () => Promise<void>;
  /** 确认框：最小化到托盘（面板继续跑）。 */
  minimize: () => Promise<void>;
  /** 确认框：算了，留在启动器。 */
  cancelQuit: () => void;
}

export function useCompanion(options: { notify: Notify }): CompanionApi {
  const { notify } = options;
  const [running, setRunning] = useState<CompanionRunning[]>([]);
  const [unknown, setUnknown] = useState(true);
  const [quitPrompt, setQuitPrompt] = useState<CompanionRunning[] | null>(null);
  const refreshVersion = useRef(0);

  const refresh = useCallback(async () => {
    const version = ++refreshVersion.current;
    try {
      const next = await api.runningCompanions();
      if (version !== refreshVersion.current) return;
      setRunning(next);
      setUnknown(false);
    } catch {
      if (version === refreshVersion.current) setUnknown(true);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const keep = (off: () => void): void => {
      if (cancelled) off();
      else unlisteners.push(off);
    };

    const acceptRunning = (list: CompanionRunning[]): void => {
      if (cancelled) return;
      refreshVersion.current += 1;
      setRunning(list);
      setUnknown(false);
    };

    void (async () => {
      const bindings = await Promise.allSettled([
        bindCompanionChanged(acceptRunning),
        bindCompanionExit((exit) => {
          const code = exit.code === null ? "" : `（退出码 ${exit.code}）`;
          notify("error", `控制面板已退出${code}，已回到启动器。日志：${exit.log}`);
          void refresh();
        }),
        bindCompanionQuitBlocked((list) => setQuitPrompt(list)),
      ]);
      for (const binding of bindings) {
        if (binding.status === "fulfilled") keep(binding.value);
      }
      if (!cancelled) await refresh();
    })();

    return () => {
      cancelled = true;
      refreshVersion.current += 1;
      for (const off of unlisteners.splice(0)) off();
    };
  }, [notify, refresh]);

  const open = useCallback(
    async (campaignId: string, variantId: string) => {
      await openCompanionPanel(notify, campaignId, variantId);
      await refresh();
    },
    [notify, refresh],
  );

  const openInBrowser = useCallback(
    async (campaignId: string, variantId: string) => {
      let launch: Awaited<ReturnType<typeof api.openCompanion>> | undefined;
      try {
        launch = await api.openCompanion(campaignId, variantId);
        await api.openUrl(launch.url);
        notify(
          "info",
          isDesktop ? "已在系统浏览器中打开控制面板。" : "演示模式不会打开系统浏览器，控制面板后端已就绪。",
        );
      } catch (error) {
        if (launch && !launch.reused) {
          await api.stopCompanion(campaignId, variantId).catch(() => undefined);
        }
        notify("error", errorText(error));
      }
      await refresh();
    },
    [notify, refresh],
  );

  const stop = useCallback(
    async (campaignId: string, variantId: string) => {
      try {
        await api.stopCompanion(campaignId, variantId);
      } catch (error) {
        notify("error", errorText(error));
      }
      await refresh();
    },
    [notify, refresh],
  );

  const quit = useCallback(async () => {
    try {
      await api.quitLauncher();
    } catch (error) {
      notify("error", errorText(error));
    }
  }, [notify]);

  const minimize = useCallback(async () => {
    setQuitPrompt(null);
    try {
      await api.hideLauncher();
    } catch (error) {
      notify("error", errorText(error));
    }
  }, [notify]);

  const cancelQuit = useCallback(() => setQuitPrompt(null), []);

  return { running, unknown, quitPrompt, open, openInBrowser, stop, refresh, quit, minimize, cancelQuit };
}
