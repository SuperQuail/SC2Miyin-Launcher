import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { currentRoute, navigate, useRoute } from "../lib/router";
import { Guide, useGuides } from "./Guide";
import type { GuideId } from "./guideSteps";

function Demo({ paused, modal }: { paused?: boolean; modal?: boolean }) {
  const guides = useGuides([]);
  const { view } = useRoute();
  return <>
    <button className="automatic" onClick={() => guides.toggleAutomatic(!guides.automatic)}>自动</button>
    <button className="replay" onClick={() => guides.replay("campaigns")}>重看</button>
    <button className="sample" onClick={() => guides.replay("manage")}>管理示意</button>
    <button data-guide="import-archive">压缩包</button>
    <button data-guide="import-folder">文件夹</button>
    <div className="atlas-search" />
    {modal && <div className="sheet" />}
    <Guide paused={!!paused} view={view} guides={guides} />
  </>;
}

let root: ReturnType<typeof createRoot>;
const query = (selector: string) => document.querySelector<HTMLElement>(selector);
const click = (selector: string) => act(() => query(selector)!.click());
const next = () => click(".tour .btn-primary");
const go = (view: GuideId | "settings") => act(() => navigate({ view }));
const content = () => query(".tour")?.textContent;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  localStorage.clear();
  localStorage.setItem("miyin.guide.auto", "1");
  history.replaceState({}, "", "/");
  root = createRoot(document.body.appendChild(document.createElement("div")));
});

afterEach(() => {
  act(() => root.unmount());
  document.body.replaceChildren();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("默认不主动显示引导，仍可按需重看", () => {
  localStorage.removeItem("miyin.guide.auto");
  act(() => root.render(<Demo />));
  expect(query(".tour")).toBeNull();
  click(".replay");
  expect(content()).toContain("导入 Mod");
});

it("主动开启后按页引导，关闭后不再自动显示", () => {
  localStorage.removeItem("miyin.guide.auto");
  act(() => root.render(<Demo />));
  click(".automatic");
  expect(content()).toContain("导入 Mod");
  go("catalog");
  expect(content()).toContain("战役库");
  click(".automatic");
  expect(query(".tour")).toBeNull();
  expect(localStorage.getItem("miyin.guide.auto")).toBe("0");
});

it.each([false, true])("仅引导当前页，缺少 Mod 和存储受限时仍可完成（%s）", blocked => {
  if (blocked) {
    act(() => root.render(<Demo />));
    const fail = () => { throw new Error("blocked"); };
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(fail);
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(fail);
  }
  act(() => root.render(<Demo />));
  expect(query(".tour-target")?.textContent).toBe("压缩包");
  next();
  expect(query(".tour-target")?.textContent).toBe("文件夹");
  click(".tour .btn-outline");
  expect(content()).toContain("1 / 2");
  next();
  act(() => root.render(<Demo paused />));
  expect(query(".tour, .tour-target")).toBeNull();
  act(() => root.render(<Demo />));
  expect(content()).toContain("2 / 2");
  go("catalog");
  expect(document.querySelectorAll(".tour")).toHaveLength(1);
  expect(content()).toContain("战役库");
  next();
  expect(query(".atlas-search.tour-target")).toBeTruthy();
  click(".tour .btn-text");
  go("hotkeys");
  expect(content()).toContain("选定游戏热键档");
  for (const label of ["编辑命令", "检查冲突", "网格键位", "恢复备份"]) {
    next();
    expect(content()).toContain(label);
  }
  next();
  expect(query(".tour")).toBeNull();
  go("campaigns");
  expect(content()).toContain("2 / 2");
  expect(content()).not.toContain("管理此 Mod");
  next();
  expect(query(".tour")).toBeNull();
  click(".sample");
  next();
  next();
  expect(query(".tour-target")).toBeNull();
  expect(content()).toContain("示意");
  for (const label of ["管理此 Mod", "基本信息", "补丁管理", "普通补丁", "版本管理", "说明与指令", "作者说明", "文件详情"]) {
    expect(content()).toContain(label);
  }
  next();
  if (!blocked) {
    act(() => root.render(null));
    act(() => root.render(<Demo />));
  }
  for (const view of ["settings", "campaigns", "catalog", "hotkeys"] as const) {
    go(view);
    expect(query(".tour, .tour-target")).toBeNull();
  }
  click(".replay");
  expect(content()).toContain("1 / 2");
});

it("页面内弹窗出现时撤下高亮，关闭后续接原步骤", async () => {
  act(() => root.render(<Demo />));
  next();
  await act(async () => root.render(<Demo modal />));
  expect(query(".tour, .tour-target")).toBeNull();
  await act(async () => root.render(<Demo />));
  expect(query(".tour-target")?.textContent).toBe("文件夹");
});

it("沿用旧引导完成记录，允许重看", () => {
  localStorage.setItem("miyin.guide.complete", "1");
  act(() => root.render(<Demo />));
  for (const view of ["campaigns", "catalog", "hotkeys"] as const) {
    go(view);
    expect(query(".tour")).toBeNull();
  }
  click(".replay");
  expect(content()).toContain("导入 Mod");
});

it.each(["campaigns", "custom"])("%s 等到导入的卡片选中才引导，关闭时只清除 guideMod", async view => {
  act(() => root.render(<Demo />));
  click(".sample");
  click(".tour .btn-text");
  expect(localStorage.getItem("miyin.guide.manage.complete")).toBeNull();

  const slot = view === "custom" ? "custom" : "wol";
  const request = { view, slot, guideMod: '新"版', keep: "abc" };
  act(() => navigate(request));
  expect(query(".tour")).toBeNull();
  const page = document.body.appendChild(document.createElement("div"));
  await act(async () => {
    page.innerHTML = `
      <article class="variant">
        <button aria-pressed="true" data-guide-mod="other">其他 Mod</button>
        <button data-guide="activate-mod">错误的按钮</button>
      </article>
      <article class="variant">
        <button aria-pressed="false" data-guide-mod="新&quot;版">刚导入</button>
        <button data-guide="activate-mod">启用</button>
        <button data-guide="manage-mod">管理此 Mod</button>
      </article>`;
  });
  expect(query(".tour")).toBeNull();
  await act(async () => query('[aria-pressed="false"]')!.setAttribute("aria-pressed", "true"));
  expect(query(".tour-target")?.textContent).toBe("刚导入");
  next();
  expect(query(".tour-target")?.textContent).toBe("启用");
  next();
  expect(query(".tour-target")?.textContent).toBe("管理此 Mod");
  if (view === "custom") click(".tour .btn-text");
  else next();
  expect(currentRoute()).toEqual({ view, slot, keep: "abc" });
  expect(query(".tour, .tour-target")).toBeNull();
  act(() => navigate(request));
  expect(query(".tour")).toBeNull();
  expect(currentRoute().guideMod).toBeUndefined();
  expect(localStorage.getItem("miyin.guide.manage.complete")).toBe("1");
});
