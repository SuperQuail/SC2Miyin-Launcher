// 演示模式下的进度事件：把模拟进度发给订阅了 onImportProgress 的界面。
import type { ImportProgressEvent } from "../types/bridge";

const listeners = new Set<(event: ImportProgressEvent) => void>();

export function subscribeDemoProgress(handler: (event: ImportProgressEvent) => void): () => void {
  listeners.add(handler);
  return () => {
    listeners.delete(handler);
  };
}

export function emitDemoProgress(event: ImportProgressEvent): void {
  for (const listener of listeners) listener(event);
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** 模拟启用 Mod：先不确定态，再按写入文件数走到 96%。 */
export async function simulateDeployProgress(): Promise<void> {
  emitDemoProgress({ stage: "install-to-game", percent: null, files: 0, totalFiles: 0, bytes: 0 });
  const total = 24;
  for (let done = 1; done <= total; done += 1) {
    await sleep(130);
    emitDemoProgress({
      stage: "install-to-game",
      percent: null,
      files: done,
      totalFiles: total,
      bytes: 0,
    });
  }
}

/** 模拟安装补丁：解压百分比后进入写入文件计数。 */
export async function simulatePatchProgress(): Promise<void> {
  for (const percent of [12, 28, 45, 66, 88]) {
    await sleep(110);
    emitDemoProgress({ stage: "extract", percent, files: 0, totalFiles: 0, bytes: 0 });
  }
  for (const files of [1, 2, 3]) {
    await sleep(110);
    emitDemoProgress({ stage: "install", percent: null, files, totalFiles: 3, bytes: 0 });
  }
}
