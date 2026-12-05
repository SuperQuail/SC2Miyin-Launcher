import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "../../api/bridge";
import type { ImportProgressEvent, ImportStage } from "../../api/types";

/** 结束状态在页面上停多久再收起（毫秒）。 */
const LINGER_MS = 1500;

/** 导入结束时的收尾状态。 */
export type ImportOutcome = "done" | "failed";

/** 一个包的安装进度。 */
export interface ImportProgressState {
  /** 当前阶段；还没收到事件时是 null。 */
  stage: ImportStage | null;
  /** 解压百分比（0–100）；还没收到、或这个包没有百分比时是 null。 */
  percent: number | null;
  /** 已落盘文件数 / 清单里的文件总数（目录导入、铺放阶段用）。 */
  files: number;
  totalFiles: number;
  bytes: number;
  /** 收尾状态；停 LINGER_MS 后自动回到 null，进度条随之收起。 */
  outcome: ImportOutcome | null;
  /** 每次开始导入一个包前调用。 */
  reset: () => void;
  /** 导入结束（成功 / 失败）时调用。 */
  settle: (outcome: ImportOutcome) => void;
}

const IDLE = {
  stage: null,
  percent: null,
  files: 0,
  totalFiles: 0,
  bytes: 0,
  outcome: null,
};

/**
 * 订阅后端的安装进度。
 *
 * 百分比只认后端报来的真实值；没有就交给界面画不确定态 + 已完成文件数，不自己编。
 * 订阅失败、老后端没有这个事件、事件带脏数据 —— 一律只让进度条停在不确定态，
 * 不影响导入本身：进度是装饰，不能因为它把流程弄挂。
 */
export function useImportProgress(): ImportProgressState {
  const [state, setState] = useState<{
    stage: ImportStage | null;
    percent: number | null;
    files: number;
    totalFiles: number;
    bytes: number;
    outcome: ImportOutcome | null;
  }>(IDLE);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    try {
      const pending = api.onImportProgress?.((event: ImportProgressEvent) => {
        if (!active) return;
        setState((current) => ({
          ...current,
          stage: event?.stage ?? current.stage,
          percent:
            typeof event?.percent === "number" && Number.isFinite(event.percent)
              ? Math.min(100, Math.max(0, Math.round(event.percent)))
              : current.percent,
          files: typeof event?.files === "number" ? event.files : current.files,
          totalFiles: typeof event?.totalFiles === "number" ? event.totalFiles : current.totalFiles,
          bytes: typeof event?.bytes === "number" ? event.bytes : current.bytes,
        }));
      });
      pending
        ?.then((unlisten) => {
          stop = unlisten;
        })
        .catch(() => undefined);
    } catch {
      // 订阅通道本身不存在时什么也不做：进度条保持不确定态。
    }
    return () => {
      active = false;
      stop?.();
    };
  }, []);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const reset = useCallback(() => {
    window.clearTimeout(timer.current);
    setState(IDLE);
  }, []);

  const settle = useCallback((outcome: ImportOutcome) => {
    setState((current) => ({
      ...current,
      outcome,
      percent: outcome === "done" ? 100 : current.percent,
    }));
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setState(IDLE), LINGER_MS);
  }, []);

  return { ...state, reset, settle };
}
