import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { variant } from "../../../api/demo/fixtures";
import type { SlotView, VersionPreview } from "../../../api/types";
import type { CampaignsHost } from "./host";
import { PackageDropContext, routePackageDrop, type DropBinding } from "../../lib/packageDrop";
import { VersionPanel } from "./VersionPanel";

const { list, preview, manage, pick } = vi.hoisted(() => ({
  list: vi.fn(), preview: vi.fn(), manage: vi.fn(), pick: vi.fn(),
}));
vi.mock("../../../api/bridge", () => ({
  api: { listVariantVersions: list, previewVariantVersion: preview, manageVariantVersion: manage, pickPackage: pick },
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const mod = variant("fixed", "测试改版", "作者", "2.0", 1, 2048);
const current = { ...mod, id: "fingerprint" };
const older = { ...current, id: "v-older", version: "1.0" };
const info: VersionPreview = { incremental: true, name: mod.name, registration_id: null,
  version: "3.0", writes: 3, deletes: 1, bytes: 2048 };
const host = { notify: vi.fn(), refresh: vi.fn(), busy: false } as unknown as CampaignsHost;
const removed = vi.fn();
const receiver: { current: DropBinding } = { current: null };
let root: ReturnType<typeof createRoot>;
let container: HTMLElement;

beforeEach(() => {
  vi.resetAllMocks();
  list.mockResolvedValue({ current, history: [older] });
  preview.mockResolvedValue(info);
  pick.mockResolvedValue("D:/update.zip");
  manage.mockResolvedValue([]);
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

async function render(path?: string, active = false) {
  const slot = { slug: "wol", enabled_variants: active ? ["fixed"] : [] } as SlotView;
  await act(async () => root.render(
    <StrictMode>
      <PackageDropContext.Provider value={receiver}>
        <VersionPanel slot={slot} variant={mod} host={host} onRemoved={removed} initialPackagePath={path} />
      </PackageDropContext.Provider>
    </StrictMode>,
  ));
}

function button(label: string, index = 0) {
  const found = [...container.querySelectorAll("button")].filter((item) => item.textContent?.trim() === label);
  expect(found[index]).toBeDefined();
  return found[index];
}

async function click(label: string, index = 0) {
  await act(async () => button(label, index).click());
}

it("外部包只预检一次，明确确认后才按原槽位提交", async () => {
  await render("D:/external.zip");
  expect(preview).toHaveBeenCalledExactlyOnceWith("wol", "fixed", "D:/external.zip");
  expect(pick).not.toHaveBeenCalled();
  expect(container.textContent).toContain("弥音增量");
  expect(container.textContent).toContain("2.0 → 3.0");
  expect(manage).not.toHaveBeenCalled();
  await click("导入并切换");
  expect(manage).toHaveBeenCalledExactlyOnceWith({ slot: "wol", variantId: "fixed", expected: current.id,
    action: { kind: "import", preview: info }, path: "D:/external.zip" });
  expect(preview).toHaveBeenCalledOnce();
  expect(host.refresh).toHaveBeenCalledOnce();
});

it("误导入只报告后端拒绝原因，不调用更新", async () => {
  preview.mockRejectedValue("同名包的注册 ID 与此 Mod 不符。");
  await render();
  await click("导入更新包");
  expect(host.notify).toHaveBeenCalledWith("error", "同名包的注册 ID 与此 Mod 不符。");
  expect(manage).not.toHaveBeenCalled();
});

it("删除最后一版明确提示整个 Mod，取消不写入", async () => {
  list.mockResolvedValue({ current, history: [] });
  await render();
  await click("删除");
  expect(container.textContent).toContain("删除最后一个版本等于删除整个 Mod");
  await click("取消");
  expect(manage).not.toHaveBeenCalled();
  await click("删除");
  await click("删除整个 Mod");
  expect(manage).toHaveBeenCalledWith(expect.objectContaining({ action: { kind: "delete_last" } }));
  expect(removed).toHaveBeenCalledOnce();
});

it("删除当前版本必须指定接替版本，保留卡片", async () => {
  await render();
  await click("删除");
  await click("切换并删除");
  expect(manage).toHaveBeenCalledWith(expect.objectContaining({
    action: { kind: "delete_current", replacement: older.id },
  }));
  expect(removed).not.toHaveBeenCalled();
});

it("切换绑定历史标识，失败时不退出当前卡片", async () => {
  manage.mockRejectedValue("文件被占用");
  await render();
  await click("切换");
  await click("确认切换");
  expect(manage).toHaveBeenCalledWith(expect.objectContaining({ action: { kind: "switch", id: older.id } }));
  expect(host.notify).toHaveBeenCalledWith("error", "文件被占用");
  expect(removed).not.toHaveBeenCalled();
});

it("启用时仍能切换、删除和更新版本", async () => {
  await render(undefined, true);
  expect(button("导入更新包").disabled).toBe(false);
  expect(button("切换").disabled).toBe(false);
  expect(button("删除").disabled).toBe(false);
  await click("删除", 1);
  await click("确认删除");
  expect(manage).toHaveBeenCalledWith(expect.objectContaining({ action: { kind: "delete", id: older.id } }));
});

it("拖入更新包后先核对对象，点击确认前不修改文件", async () => {
  await render();
  const generic = vi.fn();
  const warn = vi.fn();
  const drop = () => routePackageDrop(["D:/聚合.zip"], receiver.current, receiver.current, generic, warn);
  await act(async () => drop());
  expect(preview).toHaveBeenCalledExactlyOnceWith("wol", "fixed", "D:/聚合.zip");
  expect(container.textContent).toContain("2.0 → 3.0");
  expect(pick).not.toHaveBeenCalled();
  expect(manage).not.toHaveBeenCalled();
  await act(async () => drop());
  expect(warn).toHaveBeenCalledOnce();
  expect(preview).toHaveBeenCalledOnce();
  expect(generic).not.toHaveBeenCalled();
  await click("导入并切换");
  expect(manage).toHaveBeenCalledWith(expect.objectContaining({ path: "D:/聚合.zip", slot: "wol", variantId: "fixed" }));
});

it("启用时拖入只预览，点一次确认就更新，无需手动停用", async () => {
  const warn = vi.fn();
  await render(undefined, true);
  await act(async () => routePackageDrop(["D:/full.zip"], receiver.current, receiver.current, vi.fn(), warn));
  expect(preview).toHaveBeenCalledExactlyOnceWith("wol", "fixed", "D:/full.zip");
  expect(button("更新并保持启用").disabled).toBe(false);
  expect(manage).not.toHaveBeenCalled();
  await click("更新并保持启用");
  expect(manage).toHaveBeenCalledExactlyOnceWith({
    slot: "wol", variantId: "fixed", path: "D:/full.zip", action: { kind: "import", preview: info }, expected: current.id,
  });
});

it("可以单独停用正在使用的 Mod", async () => {
  await render(undefined, true);
  await click("停用此 Mod");
  expect(manage).toHaveBeenCalledExactlyOnceWith({
    slot: "wol", variantId: "fixed", expected: current.id, action: { kind: "deactivate" },
  });
});

it("拖入多个包、错误类型都不执行更新", async () => {
  const warn = vi.fn();
  const drop = (...paths: string[]) => routePackageDrop(paths, receiver.current, receiver.current, vi.fn(), warn);
  await render();
  await act(async () => drop("D:/a.zip", "D:/b.zip"));
  expect(warn).toHaveBeenLastCalledWith(expect.stringContaining("一次"));
  await act(async () => drop("D:/补丁.SC2Mod"));
  expect(host.notify).toHaveBeenCalledWith("error", expect.stringContaining("补丁管理"));
  expect(preview).not.toHaveBeenCalled();
  expect(manage).not.toHaveBeenCalled();
});

it("选择更新包中间卷后只预检首卷，确认时卷组变动则不切换", async () => {
  const group = { path: "版本.zip.001", stamp: "1", count: 3, bytes: 3000, error: null };
  const invoke = vi.fn().mockResolvedValueOnce([group]).mockResolvedValue([{ ...group, stamp: "2" }]);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  try {
    await render("版本.zip.002");
    expect(preview).toHaveBeenCalledExactlyOnceWith("wol", "fixed", group.path);
    await click("导入并切换");
    expect(manage).not.toHaveBeenCalled();
    expect(host.notify).toHaveBeenCalledWith("error", expect.stringContaining("分卷已变动"));
  } finally {
    vi.unstubAllGlobals();
  }
});
