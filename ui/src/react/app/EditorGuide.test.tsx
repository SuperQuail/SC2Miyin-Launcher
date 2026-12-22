import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setLayoutMode } from "../state/useLayout";
import { api } from "../../api/bridge";
import { demoslots } from "../../api/demo/fixtures";
import { PackageDropContext, type DropBinding } from "../lib/packageDrop";
import { currentRoute, navigate, useRoute } from "../lib/router";
import { CampaignsView } from "../views/campaigns/CampaignsView";
import type { CampaignsHost } from "../views/campaigns/host";
import { CustomView } from "../views/custom/CustomView";
import { Guide, useGuides } from "./Guide";

vi.mock("../../api/bridge", () => ({
  api: {
    listScnexusCampaigns: async () => [],
    variantCover: async () => null,
    mainMapChoice: async () => null,
    variantDoc: async () => null,
    variantMaps: vi.fn(async () => []),
    variantMods: async () => [],
    listBindings: vi.fn(async () => []),
    listAvailablePatches: async () => [],
    listIncrementalPatchBackups: async () => [],
    listVariantVersions: vi.fn(async () => ({
      current: { id: "current", version: "1.0", imported_at: 0, size_bytes: 1 }, history: [],
    })),
    variantAuthorNotes: vi.fn(async () => []),
    variantGameCommands: vi.fn(async () => ({ commands: [] })),
    manageVariantVersion: vi.fn(),
    configurePatch: vi.fn(),
  },
}));

const receiver: { current: DropBinding } = { current: null };
const activate = vi.fn();
const key = "miyin.guide.editor.complete";
const query = (selector: string) => document.querySelector<HTMLElement>(selector);
const click = async (selector: string) => act(async () => query(selector)!.click());
const next = () => click(".tour .btn-primary");
let root: ReturnType<typeof createRoot>;

function Demo({ slug }: { slug?: string }) {
  const slots = demoslots.filter(item => item.slug === slug);
  const state = useGuides(slots);
  const { view } = useRoute();
  const host = {
    slots, activate, onEditorChange: state.setEditor, companions: [], bootstrap: vi.fn(), notify: vi.fn(),
  } as unknown as CampaignsHost;
  return <PackageDropContext.Provider value={receiver}>
    <button className="replay" onClick={() => state.replay("editor")}>管理此 Mod</button>
    {view === "campaigns" && !!slots.length && <CampaignsView {...host} />}
    {view === "custom" && <CustomView {...host} />}
    <Guide paused={false} view={view} guides={state} />
  </PackageDropContext.Provider>;
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.clearAllMocks();
  localStorage.clear();
  localStorage.setItem("miyin.guide.complete", "1");
  history.replaceState({}, "", "/?view=settings");
  root = createRoot(document.body.appendChild(document.createElement("div")));
});

afterEach(async () => {
  await act(async () => root.unmount());
  setLayoutMode("default");
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

function checkTab(title: string, content: string) {
  expect(document.querySelectorAll(".tour")).toHaveLength(1);
  expect(query(".ve-guide .tour h3")?.textContent).toBe(title);
  expect(query('.ve-tab[aria-current="page"].tour-target')?.textContent).toBe(title);
  expect(query(".ve-main")?.textContent).toContain(content);
  expect(query(".tour__example")).toBeNull();
}

it("旧引导完成后仍首次介绍五个实际面板，按需加载，手动切页同步且不写入 Mod", async () => {
  localStorage.setItem("miyin.guide.manage.complete", "1");
  const route = { view: "campaigns", slot: "wol", variant: demoslots[0].variants[0].id };
  navigate(route);
  await act(async () => root.render(<StrictMode><Demo slug="wol" /></StrictMode>));
  checkTab("基本信息", "安装信息");
  expect(api.listBindings).not.toHaveBeenCalled();
  await click(".ve-select__button");
  expect(query(".tour, .tour-target")).toBeNull();
  await click(".ve-select__button");
  checkTab("基本信息", "编辑信息");
  await next();
  checkTab("补丁管理", "导入补丁");
  expect(api.listVariantVersions).not.toHaveBeenCalled();
  await next();
  checkTab("版本管理", "导入更新包");
  expect(api.variantAuthorNotes).not.toHaveBeenCalled();
  expect(api.variantGameCommands).not.toHaveBeenCalled();
  await click(".tour .btn-outline");
  checkTab("补丁管理", "导入补丁");
  await click('[data-guide="editor-notes"]');
  checkTab("说明与指令", "作者说明");
  expect(api.variantGameCommands).toHaveBeenCalledWith("wol", route.variant, false);
  expect(api.variantMaps).not.toHaveBeenCalled();
  await next();
  checkTab("文件详情", "打开 Mod 目录");
  expect(api.variantMaps).toHaveBeenCalledWith("wol", route.variant);
  await next();
  expect(query(".tour, .tour-target")).toBeNull();
  expect(query(".ve-tab.is-on")?.textContent).toBe("文件详情");
  expect(localStorage.getItem(key)).toBe("1");
  expect(currentRoute()).toEqual(route);
  await act(async () => root.render(null));
  await act(async () => root.render(<Demo slug="wol" />));
  expect(query(".tour, .tour-target")).toBeNull();
  expect(api.manageVariantVersion).not.toHaveBeenCalled();
  expect(api.configurePatch).not.toHaveBeenCalled();
  expect(activate).not.toHaveBeenCalled();
});

it("按引导切页只改变拖放目标，选择另一份 Mod 后回到基本信息", async () => {
  const [first, second] = demoslots[0].variants;
  navigate({ view: "campaigns", slot: "wol", variant: first.id });
  await act(async () => root.render(<Demo slug="wol" />));
  expect(receiver.current).toBeNull();
  await next();
  expect(receiver.current?.current.kind).toBe("patch");
  await next();
  expect(receiver.current?.current.kind).toBe("version");
  await click(".ve-select__button");
  await click(".ve-menu__item:last-child");
  expect(currentRoute().variant).toBe(second.id);
  checkTab("基本信息", second.version!);
  expect(receiver.current).toBeNull();
  await next();
  expect(api.listBindings).toHaveBeenLastCalledWith("wol", second.id);
  expect(activate).not.toHaveBeenCalled();
});

it.each([
  ["wol", "default"], ["custom", "default"], ["wol", "hub"], ["custom", "hub"],
] as const)("%s %s 从导入引导直接进入管理页，跳过后可在设置重看", async (slug, layout) => {
  setLayoutMode(layout);
  const view = slug === "custom" ? "custom" : "campaigns";
  const id = demoslots.find(slot => slot.slug === slug)!.variants[0].id;
  navigate({ view, slot: slug, guideMod: id, keep: "abc" });
  await act(async () => root.render(<Demo slug={slug} />));
  expect(query(".tour h3")?.textContent).toBe("选择 Mod");
  await next();
  await next();
  await click('[data-guide="manage-mod"]');
  checkTab("基本信息", "安装信息");
  expect(currentRoute().guideMod).toBeUndefined();
  expect(currentRoute().keep).toBe("abc");
  expect(localStorage.getItem("miyin.guide.manage.complete")).toBe("1");
  expect(localStorage.getItem(key)).toBeNull();
  await click(".tour .btn-text");
  expect(localStorage.getItem(key)).toBe("1");
  await click(".ve-back");
  expect(query(".tour, .tour-target")).toBeNull();
  await click('[data-guide="manage-mod"]');
  expect(query(".tour, .tour-target")).toBeNull();
  await act(async () => navigate({ view: "settings" }));
  await click(".replay");
  checkTab("基本信息", "安装信息");
  expect(currentRoute().view).toBe(view);
  expect(activate).not.toHaveBeenCalled();
});

it("未安装 Mod 时重看五步示意，不占用真实管理页的首次引导", async () => {
  await act(async () => root.render(<Demo />));
  await click(".replay");
  for (const title of ["基本信息", "补丁管理", "版本管理", "说明与指令", "文件详情"]) {
    expect(query(".tour h3")?.textContent).toBe(title);
    expect(query(".tour__example")).toBeTruthy();
    expect(query(".tour-target")).toBeNull();
    await next();
  }
  expect(localStorage.getItem(key)).toBeNull();
  expect(query(".tour")).toBeNull();
});
