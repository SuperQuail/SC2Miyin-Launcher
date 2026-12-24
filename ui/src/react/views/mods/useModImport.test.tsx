import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";

import { useModImport } from "./useMods";

const { previewMod, importMod } = vi.hoisted(() => ({ previewMod: vi.fn(), importMod: vi.fn() }));
vi.mock("../../../api/bridge", () => ({ api: { previewMod, importMod } }));
vi.mock("../../state/usePermission", () => ({
  usePermissionGate: () => ({ run: (task: () => Promise<unknown>) => task() }),
}));

it("独立模组按首卷验密，选择版本后拒绝已变动的分卷", async () => {
  const group = { path: "mod.7z.001", bytes: 1600, count: 2, stamp: "a", error: null };
  const notify = vi.fn();
  const host = { notify, reveal: vi.fn(), installationRoot: null, showMenu: vi.fn(), bootstrap: vi.fn() };
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke: async () => [group] });
  const root = createRoot(document.createElement("div"));
  let importer!: ReturnType<typeof useModImport>;
  function Demo() {
    importer = useModImport(host, vi.fn());
    return null;
  }
  try {
    await act(async () => root.render(<Demo />));
    previewMod.mockRejectedValueOnce("MOD_PASSWORD").mockRejectedValueOnce("MOD_PASSWORD")
      .mockResolvedValue({ duplicate: false, existing: [{}] });
    await act(() => importer.importMod("file", undefined, "mod.7z.002"));
    expect(importer.locked).toBe(false);
    await act(() => importer.importMod("file", undefined, group.path, "bad"));
    expect(importer.locked).toBe(true);
    await act(() => importer.importMod("file", undefined, group.path, "secret"));
    expect(previewMod).toHaveBeenLastCalledWith(group.path, "secret");
    const choice = importer.choosing!;
    vi.stubGlobal("__TAURI_INTERNALS__", { invoke: async () => [{ ...group, stamp: "b" }] });
    await act(() => importer.importMod("file", "version", choice.path, choice.password));
    expect(importMod).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("分卷已变动"));
    vi.stubGlobal("__TAURI_INTERNALS__", { invoke: async () => [group] });
    await act(() => importer.importMod("file", "version", choice.path, choice.password));
    expect(importMod).toHaveBeenCalledExactlyOnceWith(group.path, "version", "secret");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
