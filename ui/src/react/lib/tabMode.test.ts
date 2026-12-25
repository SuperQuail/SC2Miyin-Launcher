import { afterEach, describe, expect, it } from "vitest";

import {
  normalizeCustom,
  setCustomTab,
  setTabMode,
  tabModeState,
  TAB_CUSTOM_KEY,
  TAB_MODE_KEY,
  visibleTabs,
} from "./tabMode";

afterEach(() => {
  localStorage.clear();
  setTabMode("standard");
  setCustomTab("mods", false);
  setCustomTab("saves", false);
  setCustomTab("dev", false);
});

describe("标签页模式", () => {
  it("标准模式默认显示除模组、开发、存档之外的全部标签页", () => {
    expect(tabModeState().mode).toBe("standard");
    expect(visibleTabs("standard", [])).toEqual([
      "campaigns",
      "custom",
      "hotkeys",
      "catalog",
      "wheel",
      "bilibili",
      "settings",
    ]);
  });

  it("精简模式只有战役、自制战役、设置", () => {
    expect(visibleTabs("simple", [])).toEqual(["campaigns", "custom", "settings"]);
  });

  it("自定义模式补上必选项且无法取消", () => {
    expect(normalizeCustom(["mods", "dev"])).toEqual([
      "campaigns",
      "custom",
      "mods",
      "settings",
      "dev",
    ]);

    setTabMode("custom");
    setCustomTab("mods", true);
    setCustomTab("saves", true);
    setCustomTab("campaigns", false);
    expect(tabModeState().visible).toEqual([
      "campaigns",
      "custom",
      "mods",
      "saves",
      "settings",
    ]);
    expect(tabModeState().custom).toContain("campaigns");

    setCustomTab("mods", false);
    expect(tabModeState().visible).not.toContain("mods");
  });

  it("写入本机偏好，并能从坏数据里恢复默认", () => {
    setTabMode("custom");
    setCustomTab("dev", true);
    expect(localStorage.getItem(TAB_MODE_KEY)).toBe("custom");
    expect(JSON.parse(localStorage.getItem(TAB_CUSTOM_KEY) ?? "[]")).toContain("dev");

    setTabMode("simple");
    expect(localStorage.getItem(TAB_MODE_KEY)).toBe("simple");
  });
});
