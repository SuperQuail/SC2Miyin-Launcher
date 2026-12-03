import { beforeEach, describe, expect, it } from "vitest";

import { applyInitialStyle, STYLE_KEY, setStyleMode } from "./useStyle";

beforeEach(() => {
  localStorage.clear();
  document.documentElement.dataset.style = "";
});

describe("界面样式", () => {
  it("?style=ring 只强制当次，不写偏好", () => {
    applyInitialStyle("?style=ring");
    expect(document.documentElement.dataset.style).toBe("ring");
    expect(localStorage.getItem(STYLE_KEY)).toBeNull();
  });

  it("切换后写入偏好并立即生效", () => {
    applyInitialStyle("?style=classic");
    setStyleMode("ring");
    expect(document.documentElement.dataset.style).toBe("ring");
    expect(localStorage.getItem(STYLE_KEY)).toBe("ring");
    applyInitialStyle("");
    expect(document.documentElement.dataset.style).toBe("ring");
  });
});
