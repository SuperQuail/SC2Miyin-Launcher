import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { IdeApp } from "./IdeApp";
import { loadProjects, newProject, saveProjects } from "./lib/settings";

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
vi.mock("../api/bridge", () => ({ api: { windowIsMaximized: async () => false } }));
vi.mock("./api", async (original) => ({ ...await original<typeof import("./api")>(), isDesktop: true }));
vi.mock("./gallery/Gallery", () => ({ Gallery: () => null }));
vi.mock("./spike/Spike", () => ({ Spike: () => null }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const indexPath = "D:\\Project\\index.json";
const index = { workspace: { mod_name: "测试模组", source_root: "", selections: [], remaps: [] }, version: "1", file_count: 2 };
let root: Root;
let host: HTMLElement;

beforeEach(() => {
  localStorage.clear();
  history.replaceState(null, "", "/ide.html");
  invoke.mockReset();
  invoke.mockImplementation(async (command: string) => {
    if (command === "dev_scan") return { entries: [], external_roots: [] };
    if (command === "dev_patch_pick_index") return indexPath;
    if (command === "dev_patch_load") return index;
    return [];
  });
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});

afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

async function render() {
  await act(async () => root.render(<IdeApp />));
}

async function reload() {
  await act(async () => root.unmount());
  root = createRoot(host);
  await render();
}

async function click(label: string) {
  const button = [...host.querySelectorAll("button")].find((item) =>
    (item.getAttribute("aria-label") ?? item.textContent?.trim()) === label,
  );
  expect(button).toBeDefined();
  await act(async () => button?.click());
}

function input(placeholder: string) {
  const field = host.querySelector<HTMLInputElement>(`input[placeholder="${placeholder}"]`);
  if (!field) throw new Error(`缺少输入框：${placeholder}`);
  return field;
}

async function type(placeholder: string, value: string) {
  const field = input(placeholder);
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function fill(label: string, value: string) {
  const field = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
  if (!field) throw new Error(`缺少输入框：${label}`);
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

it("首次打开显示项目管理，项目切换与重新加载保留各自工作台草稿", async () => {
  await render();
  expect(host.querySelector("h1")?.textContent).toBe("项目管理");
  expect(invoke).not.toHaveBeenCalledWith("dev_scan", expect.anything());
  await type("项目名称", " 第一项 ");
  await click("新建项目");
  await type("给你的包起个名字", "第一个包");
  await click("返回项目管理");
  await type("项目名称", "第二项");
  await click("新建项目");
  expect(input("给你的包起个名字").value).toBe("");
  await type("给你的包起个名字", "第二个包");
  await click("返回项目管理");
  await click("打开项目 第一项");
  expect(input("给你的包起个名字").value).toBe("第一个包");
  await click("返回项目管理");
  await reload();
  expect(input("给你的包起个名字").value).toBe("第一个包");
  expect(loadProjects().projects.map(({ workbench }) => workbench.pkg)).toEqual(["第一个包", "第二个包"]);
});

it("工作台工具栏提供补丁制作入口", async () => {
  const project = newProject("patch-project", "补丁项目");
  saveProjects({ version: 1, activeId: project.id, projects: [project] });
  await render();
  const tree = host.querySelector('[role="region"][aria-label="游戏目录文件树"]');
  expect(tree?.getAttribute("tabindex")).toBe("0");
  expect(tree?.classList.contains("pbody--flat")).toBe(false);
  await click("补丁制作");
  await act(async () => window.dispatchEvent(new HashChangeEvent("hashchange")));
  expect(host.querySelector("h1")?.textContent).toBe("补丁工作区");
});

it("按项目保存输出目录，并在导出和手动刷新后重新发现补丁", async () => {
  const project = newProject("patch-project", "补丁项目");
  project.patch.indexPath = indexPath;
  const other = newProject("other-project", "其他项目");
  saveProjects({ version: 1, activeId: project.id, projects: [project, other] });
  const raw = JSON.parse(localStorage.getItem("miyin.dev.projects")!);
  delete raw.projects[0].patch.outputDirectory; // Settings saved before output folders existed.
  localStorage.setItem("miyin.dev.projects", JSON.stringify(raw));
  history.replaceState(null, "", "/ide.html#patch-workspace");

  const directory = "D:\\Project\\输出";
  const patchPath = `${directory}\\patch-1-2.zip`;
  const manualPath = "E:\\manual.zip";
  const manifest = { mod_name: "测试模组", from_version: "1", to_version: "2", writes: [], deletes: ["old.txt"] };
  let exported = false;
  invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case "dev_scan": return { entries: [], external_roots: [] };
      case "dev_patch_load": return { ...index, version: exported ? "2" : "1" };
      case "dev_patch_pick_output_directory": return directory;
      case "dev_patch_scan_output_directory": return exported ? [{ path: patchPath, ...manifest }] : [];
      case "dev_patch_preview": return manifest;
      case "dev_patch_export_to_directory":
        exported = true;
        return { path: patchPath, manifest };
      case "dev_patch_pick_inputs": return [patchPath, manualPath];
      case "dev_patch_plan_aggregate": return { mod_name: "测试模组", to_version: "2", patches: [], plans: [] };
      default: return [];
    }
  });

  await render();
  expect(loadProjects().projects[0].patch.outputDirectory).toBe("");
  await click("选择…");
  expect(loadProjects().projects.map(({ patch }) => patch.outputDirectory)).toEqual([directory, ""]);
  expect(host.textContent).toContain("输出目录中没有增量补丁");
  await reload();
  const scans = () => invoke.mock.calls.filter(([command]) => command === "dev_patch_scan_output_directory");
  expect(scans()).toEqual([
    ["dev_patch_scan_output_directory", { directory }],
    ["dev_patch_scan_output_directory", { directory }],
  ]);
  await fill("目标版本", "2");
  await click("预览文件变化");
  await click("导出补丁…");
  expect(invoke).toHaveBeenCalledWith("dev_patch_export_to_directory", {
    indexPath, version: "2", mode: "strict", directory, selectedPaths: ["old.txt"],
  });
  expect(scans()).toHaveLength(3);
  expect(host.textContent).toContain(`${patchPath} · 测试模组 · 1 → 2`);
  await click("添加补丁 ZIP…");
  expect(invoke).toHaveBeenLastCalledWith("dev_patch_plan_aggregate", { inputs: [patchPath, manualPath], starts: [] });
  await click("重新扫描输出目录");
  expect(scans()).toHaveLength(4);
  expect(invoke).toHaveBeenLastCalledWith("dev_patch_plan_aggregate", { inputs: [patchPath, manualPath], starts: [] });
  await click("清除");
  expect(loadProjects().projects[0].patch.outputDirectory).toBe("");
  expect(scans()).toHaveLength(4);
});

it("打开索引后按项目恢复索引引用，主动关闭后不再恢复", async () => {
  const project = newProject("patch-project", "补丁项目");
  saveProjects({ version: 1, activeId: project.id, projects: [project] });
  history.replaceState(null, "", "/ide.html#patch-workspace");
  await render();
  await click("打开已有索引…");
  expect(loadProjects().projects[0].patch.indexPath).toBe(indexPath);
  invoke.mockClear();
  await reload();
  expect(invoke).toHaveBeenCalledWith("dev_patch_load", { indexPath });
  expect(host.textContent).toContain("测试模组");
  await click("关闭索引");
  expect(loadProjects().projects[0].patch.indexPath).toBe("");
  invoke.mockClear();
  await reload();
  expect(invoke).not.toHaveBeenCalledWith("dev_patch_load", expect.anything());
});
