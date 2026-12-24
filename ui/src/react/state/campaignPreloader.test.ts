import { afterEach, describe, expect, it, vi } from "vitest";

import type { SlotView } from "../../api/types";
import { campaignPreloader } from "./campaignPreloader";

function slots(...ids: string[]): SlotView[] {
  return [{ slug: "hots", variants: ids.map((id) => ({ id, imported_at: 1, size_bytes: 2 })) }] as SlotView[];
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("战役命令卡预读", () => {
  it("首次打开不扫全库，导入、更新后等到空闲才读，移除和过期任务不读", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestIdleCallback", undefined);
    const load = vi.fn(async () => []);
    const enqueue = campaignPreloader(load);
    enqueue(slots("A"));
    enqueue(slots("A", "B", "C"));
    await vi.advanceTimersByTimeAsync(1);
    expect(load).not.toHaveBeenCalled();
    const next = slots("A", "C");
    next[0].variants[1].size_bytes = 3;
    enqueue(next);
    enqueue(next);
    await vi.runAllTimersAsync();
    expect(load.mock.calls).toEqual([["hots", "C", "preload"]]);
    enqueue(slots("A", "C"));
    await vi.runAllTimersAsync();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("批量任务串行，某一包失败不影响后面的包", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestIdleCallback", (callback: () => void) => setTimeout(callback, 1));
    const order: string[] = [];
    const enqueue = campaignPreloader(async (_, id) => {
      order.push(id);
      await new Promise((resolve) => setTimeout(resolve, 8));
      order.push(id + "结束");
      if (id === "A") throw new Error("无法读取");
    });
    enqueue([]);
    enqueue(slots("A", "B"));
    await vi.runAllTimersAsync();
    expect(order).toEqual(["A", "A结束", "B", "B结束"]);
  });
});
