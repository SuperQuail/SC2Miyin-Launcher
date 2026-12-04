import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { ImportProgress } from "./ImportProgress";

/**
 * 进度条只是「把数字摆对」：百分比被夹在 0–100、没数字时走不确定态、无障碍属性跟着变。
 * 这三件事错了界面不会报错，只会悄悄骗人，所以逐个钉住。
 */
function render(percent: number | null): HTMLElement {
  const host = document.createElement("div");
  host.innerHTML = renderToStaticMarkup(createElement(ImportProgress, { percent }));
  return host;
}

describe("ImportProgress", () => {
  it("没有进度时走不确定态，不编百分比", () => {
    const host = render(null);
    const bar = host.querySelector("[role=progressbar]")!;
    expect(bar.getAttribute("aria-valuenow")).toBeNull();
    expect(host.querySelector(".import__progress-fill--waiting")).not.toBeNull();
    expect(host.textContent).toBe("正在安装，请稍候");
  });

  it("有进度时按百分比画，并报给读屏器", () => {
    const host = render(42);
    const bar = host.querySelector("[role=progressbar]")!;
    expect(bar.getAttribute("aria-valuenow")).toBe("42");
    expect(bar.getAttribute("aria-valuetext")).toContain("已完成 42%");
    const fill = host.querySelector(".import__progress-fill") as HTMLElement;
    expect(fill.getAttribute("style")).toContain("42%");
    expect(fill.classList.contains("import__progress-fill--waiting")).toBe(false);
  });

  it("越界的数字被夹住，不会把条画到框外", () => {
    expect(render(140).querySelector("[role=progressbar]")!.getAttribute("aria-valuenow")).toBe("100");
    expect(render(-3).querySelector("[role=progressbar]")!.getAttribute("aria-valuenow")).toBe("0");
    expect(render(Number.NaN).querySelector("[role=progressbar]")!.getAttribute("aria-valuenow")).toBeNull();
  });
});
