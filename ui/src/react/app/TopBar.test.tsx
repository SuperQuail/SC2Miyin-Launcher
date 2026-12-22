import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

const { appRef } = vi.hoisted(() => ({ appRef: { current: null as unknown as Record<string, unknown> } }));

vi.mock("../state/AppState", () => ({ useAppState: () => appRef.current }));
vi.mock("../../api/bridge", () => ({
  api: {
    windowIsMaximized: async () => false,
    windowMinimize: async () => undefined,
    windowToggleMaximize: async () => false,
    windowClose: async () => undefined,
  },
}));

import { setCustomTab, setTabMode } from "../lib/tabMode";
import { setLayoutMode } from "../state/useLayout";
import { TopBar } from "./TopBar";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let unmount: (() => Promise<void>) | undefined;

afterEach(async () => {
  if (unmount) await unmount();
  unmount = undefined;
  document.body.innerHTML = "";
  setLayoutMode("default");
  localStorage.clear();
  setTabMode("standard");
  setCustomTab("mods", false);
  setCustomTab("saves", false);
  setCustomTab("dev", false);
});

async function mount(view = "campaigns", enhanced = false) {
  const setView = vi.fn();
  appRef.current = {
    isDesktop: false,
    theme: { mode: "dark", theme: "dark", cycleTheme: vi.fn() },
    update: { updateAvailable: null },
    nav: { enhanced, view, setView, openDevPage: vi.fn() },
    installation: { launcherVersion: "1.0.2-alpha.3", installation: null },
  };
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(TopBar, { preview: false }));
  });
  unmount = async () => {
    await act(async () => root.unmount());
    host.remove();
  };
  return { setView };
}

function tabLabels(): string[] {
  return [...document.querySelectorAll<HTMLElement>(".tabs .tab")].map((tab) =>
    (tab.textContent ?? "").trim(),
  );
}

describe("顶栏标签页模式", () => {
  it("标准模式不显示模组、存档、开发", async () => {
    await mount();
    expect(tabLabels()).toEqual(["战役", "自制战役", "快捷键设置", "战役库", "设置"]);
    expect(document.querySelector(".tab--dev")).toBeNull();
  });

  it("增强模式显示全部入口", async () => {
    await mount("campaigns", true);
    expect(tabLabels()).toContain("转盘");
    expect(tabLabels()).toContain("存档");
    expect(document.querySelector(".tab--dev")).toBeTruthy();
  });

  it("精简模式只显示战役、自制战役、设置", async () => {
    await mount();
    await act(async () => setTabMode("simple"));
    expect(tabLabels()).toEqual(["战役", "自制战役", "设置"]);
  });

  it("自定义模式按勾选显示，必选项无法取消", async () => {
    await mount();
    await act(async () => setTabMode("custom"));
    expect(tabLabels()).toEqual(["战役", "自制战役", "设置"]);

    await act(async () => {
      setCustomTab("mods", true);
      setCustomTab("dev", true);
      setCustomTab("campaigns", false);
    });
    expect(tabLabels()).toEqual(["战役", "自制战役", "模组", "设置", "开发实验"]);
    expect(document.querySelector(".tab--dev")).toBeTruthy();
  });

  it("当前页被隐藏时回到战役页", async () => {
    const { setView } = await mount("mods");
    await act(async () => undefined);
    expect(setView).toHaveBeenCalledWith("campaigns");
  });
});

describe("枢纽布局的侧栏与页头", () => {
  it("侧栏与页头取代顶栏，导航仍按可见标签页渲染", async () => {
    setLayoutMode("hub");
    const { setView } = await mount("settings");
    expect(document.querySelector(".topbar")).toBeNull();
    expect(document.querySelector(".hub-side")).toBeTruthy();
    expect(document.querySelector(".hub-head .hub-head__title")?.textContent).toBe("设置");
    expect(document.querySelector(".hub-head .winctl")).toBeTruthy();
    expect(
      [...document.querySelectorAll(".hub-nav__item .hub-nav__label")].map(
        (item) => item.textContent,
      ),
    ).toEqual(["战役", "自制战役", "快捷键设置", "战役库", "设置"]);

    await act(async () => { setTabMode("custom"); setCustomTab("wheel", true); });
    const wheel = [...document.querySelectorAll<HTMLButtonElement>(".hub-nav__item")].find(
      (button) => button.textContent?.includes("转盘"),
    );
    await act(async () => wheel?.click());
    expect(setView).toHaveBeenCalledWith("wheel");
  });

  it("在标签页模式里隐藏的页面不会出现在侧栏", async () => {
    setLayoutMode("hub");
    await mount();
    await act(async () => setTabMode("simple"));
    expect(
      [...document.querySelectorAll(".hub-nav__item .hub-nav__label")].map(
        (item) => item.textContent,
      ),
    ).toEqual(["战役", "自制战役", "设置"]);
  });
});
