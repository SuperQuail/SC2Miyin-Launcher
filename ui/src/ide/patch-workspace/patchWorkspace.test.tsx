import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { PatchManifest } from "./api";
import { PatchWorkspace } from "./PatchWorkspace";
import type { PatchSettings } from "../lib/settings";

const { invoke } = vi.hoisted(() => {
  window.matchMedia = vi.fn().mockReturnValue({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() });
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
  return { invoke: vi.fn() };
});
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...await original<typeof import("@tauri-apps/api/core")>(),
  invoke,
}));
vi.mock("../api", async (original) => ({ ...await original<typeof import("../api")>(), isDesktop: true }));
vi.mock("../../api/bridge", () => ({
  api: {
    windowIsMaximized: async () => false,
    windowMinimize: async () => {},
    windowToggleMaximize: async () => false,
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const indexPath = "D:\\Project\\index.json";
const dest = "D:\\Project\\patch.zip";
const outputDirectory = "D:\\Project\\out";
const manifest: PatchManifest = {
  mod_name: "测试模组",
  from_version: "1",
  to_version: "2",
  writes: [
    { path: "Maps/战役/01.SC2Map", sha256: "a".repeat(64), size: 10 },
    { path: "Mods/包/Base.xml", sha256: "b".repeat(64), size: 20 },
  ],
  deletes: ["Mods/包/旧.xml"],
};
const workspace = {
  mod_name: "测试模组",
  source_root: "D:\\src",
  selections: [{ path: "", is_dir: true }],
  remaps: [],
};
const allSelected = ["Maps/战役/01.SC2Map", "Mods/包/Base.xml", "Mods/包/旧.xml"];

let root: Root;
let host: HTMLElement;
let loadVersion: string;
let onOutputDirectory: (id: string, path: string) => void;
let onIndexPath: (id: string, path: string) => void;

const settings = (overrides: Partial<PatchSettings> = {}): PatchSettings => ({
  draft: { mod_name: "", source_root: "", selections: [], remaps: [] },
  version: "",
  indexPath: "",
  outputDirectory: "",
  ...overrides,
});

beforeEach(() => {
  invoke.mockReset();
  loadVersion = "1";
  onOutputDirectory = vi.fn();
  onIndexPath = vi.fn();
  invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case "dev_patch_pick_index": return indexPath;
      case "dev_patch_load": return { workspace, version: loadVersion, file_count: 3 };
      case "dev_patch_preview": return manifest;
      case "dev_pick_export_path": return dest;
      case "dev_patch_export": return manifest;
      case "dev_patch_pick_output_directory": return outputDirectory;
      case "dev_patch_scan_output_directory": return [];
      case "dev_patch_pick_inputs": return ["D:\\Other\\patch-1.0.0-1.1.0.zip"];
      case "dev_patch_plan_aggregate": return {
        mod_name: "测试模组",
        to_version: "2",
        patches: [{ path: "D:\\Other\\patch-1.0.0-1.1.0.zip", from_version: "1", to_version: "2" }],
        plans: [{ from_version: "1", patches: ["D:\\Other\\patch-1.0.0-1.1.0.zip"] }],
      };
      case "dev_patch_export_aggregate": return {
        mod_name: "测试模组",
        to_version: "2",
        patches: [{ path: "D:\\Other\\patch-1.0.0-1.1.0.zip", from_version: "1", to_version: "2" }],
        plans: [{ from_version: "1", patches: ["D:\\Other\\patch-1.0.0-1.1.0.zip"] }],
      };
      default: return [];
    }
  });
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});

afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

async function render(initial = settings()) {
  await act(async () => root.render(
    <PatchWorkspace projectId="p1" initial={initial} onIndexPath={onIndexPath} onOutputDirectory={onOutputDirectory}
      onDraft={() => {}} onProjects={() => {}} />,
  ));
}

function button(label: string) {
  const found = [...host.querySelectorAll("button")].find((item) =>
    (item.getAttribute("aria-label") ?? item.textContent?.trim()) === label);
  expect(found, `缺少按钮：${label}`).toBeDefined();
  return found as HTMLButtonElement;
}

function row(path: string) {
  const found = host.querySelector<HTMLButtonElement>(`button[title="${path}"]`);
  expect(found, `缺少树行：${path}`).not.toBeNull();
  return found!;
}

function field(label: string) {
  const found = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
  expect(found, `缺少输入框：${label}`).not.toBeNull();
  return found!;
}

function step(title: string) {
  const found = [...host.querySelectorAll<HTMLButtonElement>(".pw-step")].find((item) => item.textContent?.includes(title));
  expect(found, `缺少步骤：${title}`).toBeDefined();
  return found!;
}

async function click(label: string) {
  await act(async () => button(label).click());
}

async function type(label: string, value: string) {
  const input = field(label);
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function press(target: HTMLElement, key: string) {
  await act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });
}

async function openIndex() {
  await click("打开已有索引…");
}

async function preview() {
  await openIndex();
  await type("目标版本", "2");
  await click("预览文件变化");
}

const exported = () => invoke.mock.calls.filter(([command]) => command === "dev_patch_export").at(-1)?.[1];
const previews = () => invoke.mock.calls.filter(([command]) => command === "dev_patch_preview");
const tree = () => host.querySelector<HTMLElement>('[aria-label="最终包内路径树"]')!;

it("未打开基线时给出引导，第一步进行中且不可导出", async () => {
  await render();
  expect(host.textContent).toContain("尚未打开基线索引");
  expect(host.textContent).toContain("尚未预览文件变化");
  expect(step("基线索引").classList.contains("is-active")).toBe(true);
  expect(step("预览变更").classList.contains("is-todo")).toBe(true);
  expect(button("导出补丁…").disabled).toBe(true);
  expect(host.textContent).toContain("尚未打开基线索引。");
});

it("打开索引后第一步完成、第二步进行中，关闭后回到未完成", async () => {
  await render();
  await openIndex();
  expect(onIndexPath).toHaveBeenCalledWith("p1", indexPath);
  expect(host.textContent).toContain("测试模组");
  expect(step("基线索引").classList.contains("is-done")).toBe(true);
  expect(step("预览变更").classList.contains("is-active")).toBe(true);
  await click("关闭索引");
  expect(step("基线索引").classList.contains("is-active")).toBe(true);
  expect(onIndexPath).toHaveBeenLastCalledWith("p1", "");
});

it("预览不带选中与路径调整，导出带全部勾选项", async () => {
  await render();
  await preview();
  expect(previews()[0][1]).toEqual({ indexPath, version: "2", mode: "strict" });
  expect(step("预览变更").classList.contains("is-done")).toBe(true);
  expect(step("调整路径").classList.contains("is-done")).toBe(true);
  expect(step("导出与聚合").classList.contains("is-active")).toBe(true);
  await click("导出补丁…");
  expect(exported()).toEqual({
    indexPath, version: "2", mode: "strict", dest, selectedPaths: allSelected,
  });
});

it("导出后重新读取索引，第四步标记为已完成", async () => {
  await render();
  await preview();
  loadVersion = "2";
  await click("导出补丁…");
  expect(step("导出与聚合").classList.contains("is-done")).toBe(true);
  expect(host.textContent).toContain("已导出 1 → 2");
});

it("从树里选目标文件夹移动，导出只带所选写入项的调整", async () => {
  await render();
  await preview();
  await act(async () => row("Maps/战役/01.SC2Map").click());
  await click("移动到…");
  await click("移动到 Mods");
  await click("导出补丁…");
  expect(exported()).toEqual({
    indexPath, version: "2", mode: "strict", dest, selectedPaths: allSelected,
    pathEdits: [{ from: "Maps/战役/01.SC2Map", to: "Mods/01.SC2Map" }],
  });
});

it("新建文件夹后把文件移进去", async () => {
  await render();
  await preview();
  await click("新建文件夹");
  await type("新建文件夹名称", "新目录");
  await click("确定");
  await act(async () => row("Maps/战役/01.SC2Map").click());
  await click("移动到…");
  await click("移动到 新目录");
  await click("导出补丁…");
  expect(exported()).toMatchObject({
    pathEdits: [{ from: "Maps/战役/01.SC2Map", to: "新目录/01.SC2Map" }],
  });
});

it("F2 就地改名只改最后一段", async () => {
  await render();
  await preview();
  await act(async () => row("Mods/包/Base.xml").click());
  await press(tree(), "F2");
  await type("重命名 Mods/包/Base.xml", "新数据.xml");
  await press(field("重命名 Mods/包/Base.xml"), "Enter");
  await click("导出补丁…");
  expect(exported()).toMatchObject({
    pathEdits: [{ from: "Mods/包/Base.xml", to: "Mods/包/新数据.xml" }],
  });
});

it("还原、撤销与全部还原都能收回调整", async () => {
  await render();
  await preview();
  await act(async () => row("Maps/战役/01.SC2Map").click());
  await click("移动到…");
  await click("移动到 Mods");
  await click("还原");
  await click("计算实际输出");
  expect(previews().at(-1)?.[1]).not.toHaveProperty("pathEdits");

  await act(async () => row("Mods/包/Base.xml").click());
  await press(tree(), "F2");
  await type("重命名 Mods/包/Base.xml", "改名.xml");
  await press(field("重命名 Mods/包/Base.xml"), "Enter");
  await click("重新计算");
  expect(previews().at(-1)?.[1]).toMatchObject({
    pathEdits: [{ from: "Mods/包/Base.xml", to: "Mods/包/改名.xml" }],
  });
  await click("撤销");
  await click("重新计算");
  expect(previews().at(-1)?.[1]).not.toHaveProperty("pathEdits");

  await act(async () => row("Mods/包/Base.xml").click());
  await press(tree(), "F2");
  await type("重命名 Mods/包/Base.xml", "改名.xml");
  await press(field("重命名 Mods/包/Base.xml"), "Enter");
  await click("全部还原");
  await click("重新计算");
  expect(previews().at(-1)?.[1]).not.toHaveProperty("pathEdits");
});

it("删除项不可调整，且始终留在原路径", async () => {
  await render();
  await preview();
  await act(async () => row("Mods/包/旧.xml").click());
  expect(button("移动到…").disabled).toBe(true);
  expect(button("重命名").disabled).toBe(true);
  await click("导出补丁…");
  expect(exported()).toMatchObject({ selectedPaths: allSelected });
  expect(exported()).not.toHaveProperty("pathEdits");
});

it("取消勾选的条目既不导出也不带调整", async () => {
  await render();
  await preview();
  await act(async () => row("Maps/战役/01.SC2Map").click());
  await click("移动到…");
  await click("移动到 Mods");
  await act(async () => host.querySelector<HTMLInputElement>('input[aria-label="导出 Mods/01.SC2Map"]')?.click());
  await click("导出补丁…");
  expect(exported()).toEqual({
    indexPath, version: "2", mode: "strict", dest, selectedPaths: ["Mods/包/Base.xml", "Mods/包/旧.xml"],
  });
});

it("写入落到删除项的路径时报冲突并拦住导出", async () => {
  await render();
  await preview();
  await act(async () => row("Mods/包/Base.xml").click());
  await press(tree(), "F2");
  await type("重命名 Mods/包/Base.xml", "旧.xml");
  await press(field("重命名 Mods/包/Base.xml"), "Enter");
  expect(host.textContent).toContain("路径重复");
  expect(host.textContent).toContain("需消除后方可导出");
  expect(step("调整路径").classList.contains("is-active")).toBe(true);
  expect(button("导出补丁…").disabled).toBe(true);
  expect(exported()).toBeUndefined();
});

it("计算实际输出按当前勾选与调整重算，过期后提示重新计算", async () => {
  await render();
  await preview();
  await act(async () => row("Maps/战役/01.SC2Map").click());
  await click("移动到…");
  await click("移动到 Mods");
  await click("计算实际输出");
  expect(previews().at(-1)?.[1]).toEqual({
    indexPath, version: "2", mode: "strict", selectedPaths: allSelected,
    pathEdits: [{ from: "Maps/战役/01.SC2Map", to: "Mods/01.SC2Map" }],
  });
  expect(host.textContent).toContain("写入 2 · 删除 1");
  await click("撤销");
  expect(host.textContent).toContain("待刷新");
});

it("改目标版本后旧预览作废", async () => {
  await render();
  await preview();
  expect(tree()).not.toBeNull();
  await type("目标版本", "3");
  expect(host.querySelector('[aria-label="最终包内路径树"]')).toBeNull();
  expect(host.textContent).toContain("尚未预览文件变化");
});

it("方向键在树行之间移动焦点", async () => {
  await render();
  await preview();
  await act(async () => { row("Maps").click(); row("Maps").focus(); });
  expect(document.activeElement).toBe(row("Maps"));
  await press(tree(), "ArrowDown");
  expect(document.activeElement).toBe(row("Maps/战役"));
});

it("设置输出目录后重新扫描，并进入聚合资产源", async () => {
  await render();
  await preview();
  await click("选择…");
  expect(onOutputDirectory).toHaveBeenCalledWith("p1", outputDirectory);
  // 项目设置写回之后，聚合面板才会拿到新的输出目录并扫描一遍。
  await render(settings({ outputDirectory }));
  expect(invoke.mock.calls.some(([command]) => command === "dev_patch_scan_output_directory")).toBe(true);
  expect(host.textContent).toContain("输出目录中没有增量补丁");
});

it("聚合：手动添加补丁、显示版本链并导出聚合包", async () => {
  await render();
  await click("添加补丁 ZIP…");
  await act(async () => { await Promise.resolve(); });
  expect(host.textContent).toContain("patch-1.0.0-1.1.0.zip");
  expect(host.querySelector('[aria-label="应用顺序"]')).not.toBeNull();
  await click("导出聚合包…");
  expect(invoke.mock.calls.filter(([command]) => command === "dev_patch_export_aggregate").at(-1)?.[1]).toMatchObject({
    inputs: ["D:\\Other\\patch-1.0.0-1.1.0.zip"],
  });
});
