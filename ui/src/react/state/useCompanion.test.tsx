import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CompanionRunning } from "../../api/types";
import { useCompanion, type CompanionApi } from "./useCompanion";

const runningCompanions = vi.fn<() => Promise<CompanionRunning[]>>();
const openCompanion = vi.fn();
const openUrl = vi.fn();
const stopCompanion = vi.fn();
const bindChanged = vi.fn();
const bindExit = vi.fn();
const bindQuitBlocked = vi.fn();
const off = vi.fn();

vi.mock("../../api/bridge", () => ({
  isDesktop: true,
  api: {
    runningCompanions: () => runningCompanions(),
    openCompanion: (...args: unknown[]) => openCompanion(...args),
    openUrl: (url: string) => openUrl(url),
    stopCompanion: (...args: unknown[]) => stopCompanion(...args),
  },
}));
vi.mock("../../api/companionWindow", () => ({
  bindCompanionChanged: (handler: (running: CompanionRunning[]) => void) => bindChanged(handler),
  bindCompanionExit: (handler: unknown) => bindExit(handler),
  bindCompanionQuitBlocked: (handler: unknown) => bindQuitBlocked(handler),
}));
vi.mock("../lib/companion", () => ({ openCompanionPanel: vi.fn() }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const running: CompanionRunning = {
  campaign_id: "wol",
  variant_id: "v1",
  url: "http://127.0.0.1:39123/",
  pid: 4242,
  name: "演示",
};
const mounted: Array<() => Promise<void>> = [];
let latest: CompanionApi | null = null;

beforeEach(() => {
  vi.clearAllMocks();
  runningCompanions.mockResolvedValue([running]);
  openUrl.mockResolvedValue(undefined);
  stopCompanion.mockResolvedValue(undefined);
  bindChanged.mockResolvedValue(off);
  bindExit.mockResolvedValue(off);
  bindQuitBlocked.mockResolvedValue(off);
});
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
  latest = null;
});

async function mountHook(): Promise<CompanionApi> {
  const notify = vi.fn();
  function Probe() {
    latest = useCompanion({ notify });
    return null;
  }
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => root.render(createElement(Probe)));
  mounted.push(async () => {
    await act(async () => root.unmount());
    host.remove();
  });
  if (!latest) throw new Error("hook 没挂上");
  return latest;
}

describe("useCompanion", () => {
  it("先订阅 changed / exited / quit-blocked，再查询初始状态", async () => {
    let release: ((value: CompanionRunning[]) => void) | undefined;
    runningCompanions.mockImplementation(() => new Promise((resolve) => { release = resolve; }));
    const api = await mountHook();

    expect(bindChanged).toHaveBeenCalledTimes(1);
    expect(bindExit).toHaveBeenCalledTimes(1);
    expect(bindQuitBlocked).toHaveBeenCalledTimes(1);
    expect(runningCompanions).toHaveBeenCalledTimes(1);
    expect(api.unknown).toBe(true);

    await act(async () => release?.([running]));
    expect(latest?.running).toEqual([running]);
    expect(latest?.unknown).toBe(false);
  });

  it("查询失败保留最后快照并标记 unknown；changed 事件恢复已知状态", async () => {
    const api = await mountHook();
    expect(latest?.running).toEqual([running]);

    runningCompanions.mockRejectedValue(new Error("离线"));
    await act(async () => api.refresh());
    expect(latest?.running).toEqual([running]);
    expect(latest?.unknown).toBe(true);

    const changed = bindChanged.mock.calls[0][0] as (list: CompanionRunning[]) => void;
    await act(async () => changed([]));
    expect(latest?.running).toEqual([]);
    expect(latest?.unknown).toBe(false);
  });

  it("迟到的查询结果不会覆盖更新的 changed 快照", async () => {
    runningCompanions.mockResolvedValue([]);
    const api = await mountHook();
    let release: ((value: CompanionRunning[]) => void) | undefined;
    runningCompanions.mockImplementation(() => new Promise((resolve) => { release = resolve; }));
    let refresh: Promise<void>;
    await act(async () => { refresh = api.refresh(); });
    const changed = bindChanged.mock.calls[0][0] as (list: CompanionRunning[]) => void;
    await act(async () => changed([running]));
    await act(async () => {
      release?.([]);
      await refresh;
    });
    expect(latest?.running).toEqual([running]);
    expect(latest?.unknown).toBe(false);
  });

  it("浏览器打开失败只结束本次新启动的后端，复用后端不动", async () => {
    const api = await mountHook();
    openCompanion.mockResolvedValue({ url: running.url, pid: 4242, reused: false });
    openUrl.mockRejectedValue(new Error("没有默认浏览器"));
    await act(async () => api.openInBrowser("wol", "v1"));
    expect(stopCompanion).toHaveBeenCalledWith("wol", "v1");

    stopCompanion.mockClear();
    openCompanion.mockResolvedValue({ url: running.url, pid: 4242, reused: true });
    await act(async () => api.openInBrowser("wol", "v1"));
    expect(stopCompanion).not.toHaveBeenCalled();
  });
});
