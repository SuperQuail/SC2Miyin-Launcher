import { beforeEach, describe, expect, it } from "vitest";

import { applyInitialLayout, LAYOUT_KEY, setLayoutMode } from "./useLayout";

beforeEach(() => {
  setLayoutMode("default");
  localStorage.clear();
  document.documentElement.dataset.layout = "";
});

describe("界面样式（布局）", () => {
  it("?layout=hub 只强制当次，不写偏好", () => {
    applyInitialLayout("?layout=hub");
    expect(document.documentElement.dataset.layout).toBe("hub");
    expect(localStorage.getItem(LAYOUT_KEY)).toBeNull();
  });

  it("切换后写入偏好并立即生效", () => {
    applyInitialLayout("?layout=default");
    setLayoutMode("hub");
    expect(document.documentElement.dataset.layout).toBe("hub");
    expect(localStorage.getItem(LAYOUT_KEY)).toBe("hub");
    applyInitialLayout("");
    expect(document.documentElement.dataset.layout).toBe("hub");
  });

  it("读不到偏好时回到默认布局", () => {
    applyInitialLayout("");
    expect(document.documentElement.dataset.layout).toBe("default");
  });
});
