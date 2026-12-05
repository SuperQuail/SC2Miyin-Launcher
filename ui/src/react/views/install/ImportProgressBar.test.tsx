import { createElement, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, expect, it } from "vitest";

import { ImportProgressBar } from "./ImportProgressBar";

/** 三个状态各画一遍：不确定态、百分比、收尾（完成 / 失败）。 */

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mounted: Array<() => Promise<void>> = [];
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function render(element: ReactElement): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => root.render(element));
  mounted.push(async () => {
    await act(async () => root.unmount());
    host.remove();
  });
  return host;
}

const base = {
  files: 12,
  totalFiles: 130,
  bytes: 2048,
  label: "正在导入「大包」",
  count: 1,
  total: 1,
};

it("还没有百分比：不确定态 + 已完成文件数（不编百分比）", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, percent: null, outcome: null }),
  );
  expect(host.querySelector(".progress--indeterminate"), "没有百分比就画不确定态").not.toBeNull();
  expect(host.textContent).toContain("已完成 12 / 130 个文件");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBeNull();
});

it("有百分比：画真实百分比", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, percent: 42, outcome: null }),
  );
  expect(host.querySelector(".progress--indeterminate")).toBeNull();
  expect(host.textContent).toContain("42%");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("42");
});

it("完成：100% + 收尾文案", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, percent: 100, outcome: "done" }),
  );
  expect(host.textContent).toContain("导入完成");
  expect(host.textContent).toContain("100%");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("100");
});

it("失败：收尾成中止状态，不再像还在跑", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, percent: 42, outcome: "failed" }),
  );
  expect(host.textContent).toContain("导入失败");
  expect(host.textContent).toContain("已中止");
  expect(host.querySelector(".install__progress--failed")).not.toBeNull();
});
