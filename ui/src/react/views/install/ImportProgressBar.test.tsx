import { createElement, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, expect, it } from "vitest";

import { ImportProgressBar, progressView } from "./ImportProgressBar";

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

it("解压阶段：画「解压中 N%」，整条只走到 12%", async () => {
  const host = await render(
    createElement(ImportProgressBar, {
      ...base,
      stage: "extract",
      percent: 42,
      outcome: null,
    }),
  );
  expect(host.textContent).toContain("解压中 42%");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("5");
});

it("安装阶段：画「安装文件 N / M」，不画解压百分比", async () => {
  const host = await render(
    createElement(ImportProgressBar, {
      ...base,
      stage: "install",
      percent: null,
      files: 3210,
      totalFiles: 11038,
      outcome: null,
    }),
  );
  expect(host.textContent).toContain("安装文件 3210 / 11038");
  expect(host.textContent).not.toContain("100%");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("20");
});

it("安装阶段不知道总量：不确定态 + 已安装数，不编百分比", async () => {
  const host = await render(
    createElement(ImportProgressBar, {
      ...base,
      stage: "install",
      percent: null,
      files: 5,
      totalFiles: 0,
      outcome: null,
    }),
  );
  expect(host.querySelector(".progress--indeterminate")).not.toBeNull();
  expect(host.textContent).toContain("已安装 5 个文件");
});

it("写入游戏目录：按文件数走 38–99%，耗时阶段占整条的最大区间", () => {
  const start = progressView({ stage: "install-to-game", percent: null, files: 0, totalFiles: 10, bytes: 0 });
  expect(start.value).toBe(38);
  expect(start.detail).toContain("0 / 10");
  const half = progressView({ stage: "install-to-game", percent: null, files: 5, totalFiles: 10, bytes: 0 });
  expect(half.value).toBe(69);
  expect(half.detail).toContain("5 / 10");
  const almost = progressView({ stage: "install-to-game", percent: null, files: 10, totalFiles: 10, bytes: 0 });
  expect(almost.value).toBe(99);
  const unknown = progressView({ stage: "install-to-game", percent: null, files: 0, totalFiles: 0, bytes: 0 });
  expect(unknown.value).toBeNull();
});

it("部署模式：install-to-game 按文件数走到 0–99%", () => {
  const half = progressView({ stage: "install-to-game", percent: null, files: 5, totalFiles: 10, bytes: 0, deploy: true });
  expect(half.value).toBe(50);
  expect(half.detail).toContain("5 / 10");
  const almost = progressView({ stage: "install-to-game", percent: null, files: 10, totalFiles: 10, bytes: 0, deploy: true });
  expect(almost.value).toBe(99);
});

it("写入游戏目录阶段：阶段标签与文件数可见", async () => {
  const host = await render(
    createElement(ImportProgressBar, {
      ...base,
      stage: "install-to-game",
      percent: null,
      files: 165,
      totalFiles: 196,
      outcome: null,
    }),
  );
  expect(host.textContent).toContain("写入游戏目录");
  expect(host.textContent).toContain("正在写入游戏目录 165 / 196");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("89");
});

it("finish 才是 100%", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, stage: "finish", percent: 100, outcome: null }),
  );
  expect(host.textContent).toContain("100%");
  expect(host.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("100");
});

it("进度单调递增，解压报 100% 之后不会停在 100%", () => {
  const events = [
    ...Array.from({ length: 10 }, (_, index) => ({
      stage: "extract" as const,
      percent: (index + 1) * 10,
      files: 0,
      totalFiles: 0,
    })),
    ...Array.from({ length: 20 }, (_, index) => ({
      stage: "install" as const,
      percent: null,
      files: (index + 1) * 50,
      totalFiles: 1000,
    })),
    { stage: "finish" as const, percent: 100, files: 1000, totalFiles: 1000 },
  ];

  const values = events.map(
    (event) => progressView({ ...event, bytes: 0 }).value as number,
  );

  expect(values.every((value) => value !== null)).toBe(true);
  expect(values.slice(0, -1).every((value, index) => value <= values[index + 1])).toBe(true);
  expect(Math.max(...values.slice(0, -1)), "安装结束时只到 38%").toBeLessThan(100);
  expect(values.at(-1)).toBe(100);
});

it("失败：收尾成中止状态，不再像还在跑", async () => {
  const host = await render(
    createElement(ImportProgressBar, { ...base, percent: 42, outcome: "failed" }),
  );
  expect(host.textContent).toContain("导入失败");
  expect(host.textContent).toContain("已中止");
  expect(host.querySelector(".install__progress--failed")).not.toBeNull();
});
