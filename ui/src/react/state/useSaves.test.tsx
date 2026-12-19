import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, expect, it, vi } from "vitest";

import { api } from "../../api/bridge";
import { useSaves, type SavesApi } from "./useSaves";

vi.mock("../../api/bridge", () => ({
  api: {
    saveIsolation: vi.fn(),
    setSaveIsolation: vi.fn(),
    listSaves: vi.fn(),
    listSaveBackups: async () => [],
    savesTargets: async () => [],
  },
}));
vi.mock("./usePermission", () => ({ usePermissionGate: () => ({}) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let current: SavesApi;
const notify = vi.fn();
const enabled = { enabled: true, manage_saves: true, active: "原版-1", assignments: {} };
const disabled = { enabled: false, manage_saves: false, active: null, assignments: {} };

function Probe() {
  current = useSaves({ notify, busy: (action) => action(), refreshLibrary: async () => {} });
  return null;
}

async function mount() {
  const root = createRoot(document.createElement("div"));
  await act(async () => root.render(createElement(Probe)));
  return async () => act(async () => root.unmount());
}

afterEach(() => { vi.resetAllMocks(); });

it("读取隔离偏好先于 Banks 枚举，目录故障仍显示真实开关", async () => {
  const close = await mount();
  expect(current.saveIsolation.pending).toBe(true);
  vi.mocked(api.saveIsolation).mockResolvedValue(enabled);
  vi.mocked(api.listSaves).mockRejectedValue(new Error("目录不可用"));
  await act(() => current.refreshSaves());
  expect(current.saveIsolation).toEqual(enabled);
  expect(notify).toHaveBeenCalledWith("error", "目录不可用");
  expect(api.setSaveIsolation).not.toHaveBeenCalled();
  await close();
});

it("关闭后不被较早的读取覆盖，刷新失败不自动重开", async () => {
  const close = await mount();
  let resolve!: (value: typeof enabled) => void;
  const first = new Promise<typeof enabled>((done) => { resolve = done; });
  vi.mocked(api.saveIsolation).mockReturnValueOnce(first).mockResolvedValue(disabled);
  vi.mocked(api.setSaveIsolation).mockResolvedValue(disabled);
  vi.mocked(api.listSaves).mockResolvedValue({ missing: true, bytes: 0, files: [] });
  const pending = current.refreshSaves();
  await act(() => current.toggleSaveIsolation(false));
  resolve(enabled);
  await act(() => pending);
  expect(current.saveIsolation).toEqual(disabled);
  vi.mocked(api.saveIsolation).mockRejectedValueOnce(new Error("无法读取状态"));
  await act(() => current.refreshSaves());
  expect(current.saveIsolation).toMatchObject({ enabled: false, warning: "无法读取状态" });
  expect(api.setSaveIsolation).toHaveBeenCalledExactlyOnceWith(false);
  await close();
});
