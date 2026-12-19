import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useLibrary, type LibraryApi } from "./useLibrary";

const { conflicts, preview, activate, launch } = vi.hoisted(() => ({
  conflicts:vi.fn(), preview:vi.fn(), activate:vi.fn(), launch:vi.fn(),
}));
vi.mock("../../api/bridge", () => ({
  activationConflicts: conflicts,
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
  conflicts.mockResolvedValue([{ target: "Mods/Test" }]);
  preview.mockResolvedValue({ add:["a"], overwrite:[], takeover:[], delete:[] });
  activate.mockResolvedValue([]);
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(<Test />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  localStorage.clear();
});

it("先核对冲突和预览，全部同意后才启动指定战役一次", async () => {
  await act(async () => { await library.requestActivation("wol","first",true); });
  expect(library.pendingConflict).not.toBeNull();
  await act(async () => { await library.confirmConflict(); });
  expect(library.pendingActivation).not.toBeNull();
  expect(launch).not.toHaveBeenCalled();
  await act(async () => { await library.confirmActivation(); });
  expect(activate).toHaveBeenCalledExactlyOnceWith("wol","first");
  expect(launch).toHaveBeenCalledExactlyOnceWith("wol");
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
