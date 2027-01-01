import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useLibrary, type LibraryApi } from "./useLibrary";

const { conflicts, disable, clear, preview, activate, launch } = vi.hoisted(() => ({
  conflicts:vi.fn(), disable:vi.fn(), clear:vi.fn(), preview:vi.fn(), activate:vi.fn(), launch:vi.fn(),
}));
vi.mock("../../api/bridge", () => ({
  deploymentConflicts: conflicts,
  disableDeployConflicts: disable,
  clearMapsAndMods: clear,
  api: { previewActivation:preview, activateVariant:activate, listSlots:async () => [], launchGame:launch },
}));
vi.mock("./campaignPreloader", () => ({ campaignPreloader: () => () => undefined }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: ReturnType<typeof createRoot>;
let library: LibraryApi;
function Test() {
  library = useLibrary({ busy: (f) => f(), notify: vi.fn(), setLoading: vi.fn() });
  return null;
}
beforeEach(async () => {
  localStorage.clear();
  vi.resetAllMocks();
  conflicts.mockResolvedValue([{ target: "Mods/Test", kind: "unmanaged", owner: null }]);
  disable.mockResolvedValue(["已停用冲突的 Mod。"]);
  clear.mockResolvedValue(["已清空游戏目录的 Maps 与 Mods 文件夹。"]);
  preview.mockResolvedValue({ add:["a"], overwrite:[], takeover:[], delete:[] });
  activate.mockResolvedValue([]);
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(<Test />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  localStorage.clear();
});

it("冲突时先弹窗，清空 Maps/Mods 后走预演并只启动一次", async () => {
  await act(async () => { await library.requestActivation("wol","first",true); });
  expect(library.pendingConflict).not.toBeNull();
  expect(clear).not.toHaveBeenCalled();
  await act(async () => { await library.clearConflict("recycle"); });
  expect(clear).toHaveBeenCalledExactlyOnceWith("recycle");
  expect(library.pendingActivation).not.toBeNull();
  expect(launch).not.toHaveBeenCalled();
  await act(async () => { await library.confirmActivation(); });
  expect(activate).toHaveBeenCalledExactlyOnceWith("wol","first");
  expect(launch).toHaveBeenCalledExactlyOnceWith("wol");
});

it("托管冲突走停用冲突 Mod，不调用清空，剩余未托管冲突时刷新弹窗", async () => {
  conflicts.mockResolvedValue([{ target: "Mods/Test", kind: "other_mod", owner: "旧 Mod" }]);
  await act(async () => { await library.requestActivation("wol","first",true); });
  expect(library.pendingConflict?.conflicts[0].kind).toBe("other_mod");
  // 停用后仍存在未托管冲突：不继续部署，弹窗刷新为未托管冲突
  conflicts.mockResolvedValue([{ target: "Maps/Leftover.SC2Map", kind: "unmanaged", owner: null }]);
  await act(async () => { await library.disableConflict(); });
  expect(disable).toHaveBeenCalledExactlyOnceWith("wol","first");
  expect(clear).not.toHaveBeenCalled();
  expect(library.pendingConflict).not.toBeNull();
  expect(library.pendingConflict?.conflicts[0].kind).toBe("unmanaged");
  expect(activate).not.toHaveBeenCalled();
  // 冲突清干净后再次点停用流程：继续部署
  conflicts.mockResolvedValue([]);
  await act(async () => { await library.disableConflict(); });
  expect(library.pendingActivation).not.toBeNull();
  expect(activate).not.toHaveBeenCalled();
  await act(async () => { await library.confirmActivation(); });
  expect(activate).toHaveBeenCalledExactlyOnceWith("wol","first");
});

it("取消或失败后不启动，下一次单独启用也不会误启动", async () => {
  await act(async () => { await library.requestActivation("wol","first",true); });
  act(() => library.cancelConflict());
  conflicts.mockResolvedValue([]);
  await act(async () => { await library.requestActivation("wol","second",true); });
  act(() => library.cancelActivation());
  expect(activate).not.toHaveBeenCalled();
  preview.mockResolvedValue(null);
  await act(async () => { await library.requestActivation("wol","third"); });
  expect(activate).toHaveBeenCalledExactlyOnceWith("wol","third");
  activate.mockRejectedValue(new Error("启用失败"));
  await act(async () => { await library.requestActivation("wol","fourth",true); });
  expect(launch).not.toHaveBeenCalled();
});
