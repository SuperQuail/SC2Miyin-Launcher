import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "../../../../api/bridge";
import type { BoundPatch } from "../../../../api/types";
import { PackageDropContext, routePackageDrop, type DropBinding } from "../../../lib/packageDrop";
import { PatchPanel } from "./PatchPanel";

vi.mock("../../../../api/bridge", () => ({
  api: {
    listBindings: vi.fn(),
    deletePatch: vi.fn(),
    unbindPatch: vi.fn(),
    bindPatch: vi.fn(),
    pickModSource: vi.fn(),
    importPatch: vi.fn(),
    prepareImport: vi.fn(),
    inspectIncrementalPatch: vi.fn(async () => null),
    listAvailablePatches: vi.fn(),
    previewComposition: vi.fn(),
    updatePatch: vi.fn(),
    configurePatch: vi.fn(),
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const boundPatch: BoundPatch = {
  id: "p1",
  name: "幼儿园补丁",
  author: null,
  version: "3.0",
  description: null,
  registration_id: null,
  priority: 100,
  requires: [],
  payloads: [],
  imported_at: 0,
  size_bytes: 1,
  mod_count: 1,
  enabled: true,
  matched: false,
};

const mounted: Array<() => Promise<void>> = [];

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(api.listAvailablePatches).mockResolvedValue([]);
  vi.mocked(api.previewComposition).mockResolvedValue({ files: [], overridden: [] });
  vi.mocked(api.listBindings).mockReset();
  vi.mocked(api.deletePatch).mockReset();
  vi.mocked(api.configurePatch).mockReset();
  vi.mocked(api.listBindings).mockResolvedValue([boundPatch]);
});

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function mount() {
  const receiver: { current: DropBinding } = { current: null };
  const notify = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(PackageDropContext.Provider, { value: receiver },
      createElement(PatchPanel, { slot: "wol", variant: "v1", notify })));
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  return { notify, receiver };
}

describe("补丁面板", () => {
  it("复选框在最左侧，切换时按改版写回", async () => {
    await mount();
    const checkbox = document.querySelector<HTMLInputElement>(".pitem__check");
    expect(checkbox, "补丁行没有复选框").toBeTruthy();
    expect(checkbox?.closest(".pitem")?.firstElementChild).toBe(checkbox);

    await act(async () => {
      checkbox?.click();
      await Promise.resolve();
    });
    expect(vi.mocked(api.configurePatch)).toHaveBeenCalledWith("wol", "v1", "p1", false, null);
  });

  it("移除只解绑当前改版并保留原件", async () => {
    const { notify } = await mount();

    const remove = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
      (button) => button.textContent === "移除",
    );
    expect(remove, "补丁行上没有删除按钮").toBeTruthy();

    await act(async () => {
      remove?.click();
    });

    const confirm = document.querySelector<HTMLButtonElement>(".sheet__actions .btn-danger");
    expect(confirm?.textContent).toBe("移除");

    await act(async () => {
      confirm?.click();
      await Promise.resolve();
    });

    expect(api.unbindPatch).toHaveBeenCalledWith("wol", "v1", "p1");
    expect(api.deletePatch).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith("success", expect.stringContaining("幼儿园补丁"));
  });
});

async function click(label: string) {
  const button = [...document.querySelectorAll("button")].find((item) => item.textContent === label);
  expect(button).toBeTruthy();
  await act(async () => button?.click());
}

it.each([
  ["file", "test.SC2Mod", "压缩包或 .SC2Mod 文件"],
  ["file", "test.zip", "压缩包或 .SC2Mod 文件"],
  ["folder", "test", "文件夹"],
])("仅导入当前改版 %s %s", async (kind, path, label) => {
  vi.mocked(api.pickModSource).mockResolvedValue(path);
  vi.mocked(api.prepareImport).mockResolvedValue({ inspection: { needs_password: false } } as Awaited<ReturnType<typeof api.prepareImport>>);
  await mount();
  await click("导入补丁");
  await click(label);
  expect(api.pickModSource).toHaveBeenCalledWith(kind);
  expect(api.importPatch).toHaveBeenCalledWith(path, null, "wol", "v1", null);
  expect(api.inspectIncrementalPatch).not.toHaveBeenCalled();
  expect(api.prepareImport).toHaveBeenCalledTimes(path.endsWith(".zip") ? 1 : 0);
});

it("压缩包需要密码时只打开密码框，不提前导入", async () => {
  vi.mocked(api.prepareImport).mockResolvedValueOnce({ inspection: { needs_password: true } } as Awaited<ReturnType<typeof api.prepareImport>>);
  const { receiver } = await mount();
  await act(async () => routePackageDrop(["加密.zip"], receiver.current, receiver.current, vi.fn(), vi.fn()));
  expect(api.prepareImport).toHaveBeenCalledExactlyOnceWith("加密.zip", "campaign", null);
  expect(api.importPatch).not.toHaveBeenCalled();
  expect(document.querySelector("input[type=password]")).toBeTruthy();
});

it("从库里重新选择旧补丁时只启用当前 Mod", async () => {
  vi.mocked(api.listAvailablePatches).mockResolvedValue([{ ...boundPatch, id: "p2", name: "旧补丁" }]);
  await mount();
  await click("导入补丁");
  expect(document.body.textContent).toContain("旧补丁");
  await click("启用");
  expect(api.bindPatch).toHaveBeenCalledWith("wol", "v1", "p2");
});

it("逐文件补丁展示类型和实际被覆盖的文件", async () => {
  vi.mocked(api.listBindings).mockResolvedValue([{ ...boundPatch, file_overlay: true }]);
  const target = "Maps/Campaign/A.SC2Map/MapScript.galaxy";
  vi.mocked(api.previewComposition).mockResolvedValue({
    files: [{ target, expanded: false, layer: { kind: "patch", id: "p1", name: boundPatch.name, priority: 100 } }],
    overridden: [{ target, expanded: false, layer: { kind: "campaign" } }],
  });
  await mount();
  expect(document.querySelector(".pitem__name")?.textContent).toContain("逐文件覆盖");
  expect(document.querySelector("details")?.textContent).toContain(target);
  await click("导入补丁");
  expect(document.body.textContent).toContain("未涉及的文件会保留");
});

it("预览列出同路径覆盖的文件、最终补丁和被覆盖层", async () => {
  vi.mocked(api.previewComposition).mockResolvedValue({
    files: [{ target: "Mods/Foo.SC2Mod", expanded: false, layer: { kind: "patch", id: "p1", name: "胜出", priority: 100 } }],
    overridden: [{ target: "Mods/foo.SC2Mod", expanded: false, layer: { kind: "campaign" } }],
  });
  await mount();
  expect(document.querySelector("details")?.textContent).toContain("Mods/foo.SC2Mod · 胜出（优先级 100） 覆盖 Mod 本体");
  const priority = document.querySelector<HTMLInputElement>(".pitem__input")!;
  await act(async () => {
    priority.focus();
    priority.value = "-20";
    priority.blur();
  });
  expect(api.configurePatch).toHaveBeenCalledWith("wol", "v1", "p1", null, -20);
});

it.each(["D:/修复.SC2Mod", "D:/更新修正.7z", "D:/已解压的补丁"])("补丁页拖入 %s 不打开通用安装页", async (path) => {
  const { receiver } = await mount();
  const fallback = vi.fn();
  const warn = vi.fn();
  await click("导入补丁");
  vi.mocked(api.prepareImport).mockResolvedValue({ inspection: { kind: "patch", needs_password: false } } as Awaited<ReturnType<typeof api.prepareImport>>);
  await act(async () => routePackageDrop([path], receiver.current, receiver.current, fallback, warn));
  expect(api.importPatch).toHaveBeenCalledExactlyOnceWith(path, null, "wol", "v1", null);
  expect(api.pickModSource).not.toHaveBeenCalled();
  expect(fallback).not.toHaveBeenCalled();
  expect(warn).not.toHaveBeenCalled();
});

it("普通补丁页误拖增量包时提示切至版本管理，保留现有补丁", async () => {
  vi.mocked(api.prepareImport).mockRejectedValueOnce(new Error("请在「管理此 Mod → 版本管理」导入增量更新包"));
  const { receiver, notify } = await mount();
  await act(async () => routePackageDrop(["D:/更新.zip"], receiver.current, receiver.current, vi.fn(), vi.fn()));
  expect(api.importPatch).not.toHaveBeenCalled();
  expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("版本管理"));
});
