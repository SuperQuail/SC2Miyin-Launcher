import { useCallback, useEffect, useState } from "react";

import { api } from "../../api/bridge";

/**
 * 订阅后端的安装进度（0–100）。
 *
 * 返回的 `percent` 为 null 表示还没收到第一条；`reset` 在每次开始安装前调用。
 * 订阅失败、老后端没有这个事件、事件带脏数据 —— 一律只让进度条停在不确定态，
 * 不影响导入本身：进度是装饰，不能因为它把流程弄挂。
 */
export function useImportProgress(): { percent: number | null; reset: () => void } {
  const [percent, setPercent] = useState<number | null>(null);

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    try {
      const pending = api.onImportProgress?.((event) => {
        if (!active) return;
        const value = Number(event?.percent);
        if (Number.isFinite(value)) {
          setPercent(Math.min(100, Math.max(0, Math.round(value))));
        }
      });
      pending?.then((unlisten) => {
        stop = unlisten;
      }).catch(() => undefined);
    } catch {
      // 订阅通道本身不存在时什么也不做：进度条保持不确定态。
    }
    return () => {
      active = false;
      stop?.();
    };
  }, []);

  const reset = useCallback(() => setPercent(null), []);
  return { percent, reset };
}
