import { afterEach, beforeEach, describe, expect, it } from "vitest";

import {
  applyInitialCursor,
  CUSTOM_CURSOR_KEY,
  CUSTOM_CURSOR_REPO,
  cursorUrl,
  isCustomCursorEnabled,
  setCustomCursorEnabled,
  withMiyinCursor,
} from "./customCursor";

/** 在 <head> 里放一张样式表，返回它的规则。 */
function styleSheet(css: string): CSSStyleSheet {
  const style = document.createElement("style");
  style.textContent = css;
  document.head.appendChild(style);
  return style.sheet as CSSStyleSheet;
}

const RULES = `
  .link { cursor: pointer; }
  .box { cursor: not-allowed; }
  body { cursor: default; }
  @media (min-width: 1px) { .inner { cursor: text; } }
  .pressed { cursor: grab !important; }
  .plain { color: red; }
`;

beforeEach(() => {
  document.head.innerHTML = "";
  localStorage.clear();
});

afterEach(() => {
  setCustomCursorEnabled(true);
  localStorage.clear();
  document.head.innerHTML = "";
  document.documentElement.removeAttribute("style");
});

describe("customCursor", () => {
  it("maps CSS cursor keywords to the bundled .ani files and keeps the keyword as fallback", () => {
    expect(withMiyinCursor("pointer")).toBe(
      'url("/cursors/miyin/pointer/link.png") 5 5, pointer',
    );
    expect(withMiyinCursor("default")).toContain("normal-select.png");
    expect(withMiyinCursor("not-allowed")).toContain("unavailable.png");
    expect(withMiyinCursor("col-resize")).toContain("horizontal-resize.png");
    expect(withMiyinCursor("nonsense")).toBeNull();
    expect(cursorUrl("move.png")).toBe("/cursors/miyin/pointer/move.png");
    expect(CUSTOM_CURSOR_REPO).toBe("https://github.com/HXHndj/miyin-cursor");
  });

  it("defaults to enabled and rewrites every cursor rule while on", () => {
    const sheet = styleSheet(RULES);

    expect(applyInitialCursor()).toBe(true);
    expect(isCustomCursorEnabled()).toBe(true);

    const link = sheet.cssRules[0] as CSSStyleRule;
    expect(link.style.getPropertyValue("cursor")).toContain("link.png");
    expect(link.style.getPropertyValue("cursor")).toMatch(/,\s*pointer$/);

    const box = sheet.cssRules[1] as CSSStyleRule;
    expect(box.style.getPropertyValue("cursor")).toContain("unavailable.png");

    const body = sheet.cssRules[2] as CSSStyleRule;
    expect(body.style.getPropertyValue("cursor")).toContain("normal-select.png");

    // 嵌套在 @media 里的规则也要换。
    const media = sheet.cssRules[3] as CSSMediaRule;
    const inner = media.cssRules[0] as CSSStyleRule;
    expect(inner.style.getPropertyValue("cursor")).toContain("text-select.png");

    // !important 保持住。
    const pressed = sheet.cssRules[4] as CSSStyleRule;
    expect(pressed.style.getPropertyPriority("cursor")).toBe("important");
    expect(pressed.style.getPropertyValue("cursor")).toContain("move.png");

    // 没有 cursor 的规则不动。
    const plain = sheet.cssRules[5] as CSSStyleRule;
    expect(plain.style.getPropertyValue("cursor")).toBe("");

    // 根元素自身也有默认指针（没有规则命中的地方继承它）。
    expect(document.documentElement.style.getPropertyValue("cursor")).toContain(
      "normal-select.png",
    );
  });

  it("restores the original rules when switched off and rewrites again when switched back on", () => {
    const sheet = styleSheet(RULES);
    applyInitialCursor();

    setCustomCursorEnabled(false);
    expect(isCustomCursorEnabled()).toBe(false);
    expect(localStorage.getItem(CUSTOM_CURSOR_KEY)).toBe("0");
    expect((sheet.cssRules[0] as CSSStyleRule).style.getPropertyValue("cursor")).toBe("pointer");
    expect((sheet.cssRules[4] as CSSStyleRule).style.getPropertyPriority("cursor")).toBe(
      "important",
    );
    expect(document.documentElement.style.getPropertyValue("cursor")).toBe("");

    // 关闭状态再启动：仍是系统指针。
    expect(applyInitialCursor()).toBe(false);
    expect((sheet.cssRules[0] as CSSStyleRule).style.getPropertyValue("cursor")).toBe("pointer");

    setCustomCursorEnabled(true);
    expect(localStorage.getItem(CUSTOM_CURSOR_KEY)).toBeNull();
    expect((sheet.cssRules[0] as CSSStyleRule).style.getPropertyValue("cursor")).toContain(
      "link.png",
    );
  });

  it("rewrites rules from stylesheets added after startup", async () => {
    applyInitialCursor();
    const sheet = styleSheet(".late { cursor: help; }");
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect((sheet.cssRules[0] as CSSStyleRule).style.getPropertyValue("cursor")).toContain(
      "help-select.png",
    );
  });
});
