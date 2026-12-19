import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { demoslots } from "../../../api/demo/fixtures";
import type { AuthorNote, GameCommands, Variant } from "../../../api/types";
import type { CampaignsHost } from "./host";
import { AuthorNotesPanel } from "./AuthorNotesPanel";

const read = vi.fn<(_slot: string, _id: string) => Promise<AuthorNote[]>>();
const scan = vi.fn<(_slot: string, _id: string, _refresh: boolean) => Promise<GameCommands>>();
const copy = vi.fn<(_text: string) => Promise<boolean>>();
vi.mock("../../../api/bridge", () => ({
  api: {
    variantAuthorNotes: (slot: string, id: string) => read(slot, id),
    variantGameCommands: (slot: string, id: string, refresh: boolean) => scan(slot, id, refresh),
  },
}));
vi.mock("../../lib/clipboard", () => ({ copyText: (text: string) => copy(text) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const slot = demoslots[0];
const variant = slot.variants[0];
const notify = vi.fn();
const host = { notify } as unknown as CampaignsHost;
const el = document.createElement("div");
let root: ReturnType<typeof createRoot>;

async function show(current: Variant) {
  await act(async () => root.render(<AuthorNotesPanel slot={slot} variant={current} host={host} />));
}

beforeEach(() => {
  scan.mockResolvedValue({ commands: [], partial: false });
  read.mockResolvedValue([]);
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.resetAllMocks();
});

it("只显示原文，可切换来源并复制当前说明", async () => {
  root = createRoot(el);
  const text = "测试指令：-demo\n<img src='x'> [文字](https://invalid.test)";
  read.mockResolvedValue([{ source: "说明.txt", text }, { source: "README.md", text: "另一份" }]);
  copy.mockResolvedValue(true);
  await show(variant);
  expect(read).toHaveBeenCalledWith(slot.slug, variant.id);
  expect(el.querySelector("p")?.textContent).toBe(text);
  expect(el.querySelector("img, a")).toBeNull();
  const button = el.querySelector<HTMLButtonElement>(".btn")!;
  await act(async () => button.click());
  expect(copy).toHaveBeenCalledWith(text);
  expect(notify).toHaveBeenCalledWith("success", "已复制说明全文");
  await act(async () => el.querySelector<HTMLButtonElement>("[aria-haspopup]")!.click());
  await act(async () => document.querySelectorAll<HTMLButtonElement>("[role=option]")[1].click());
  expect(el.querySelector("p")?.textContent).toBe("另一份");
  copy.mockResolvedValue(false);
  await act(async () => button.click());
  expect(copy).toHaveBeenLastCalledWith("另一份");
  expect(notify).toHaveBeenLastCalledWith("error", expect.stringContaining("复制失败"));
});

it("旧请求迟到不能覆盖新版本，空说明与读取错误分别展示", async () => {
  root = createRoot(el);
  let finish!: (items: AuthorNote[]) => void;
  read.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }))
    .mockResolvedValueOnce([])
    .mockRejectedValueOnce("无法读取版本目录");
  await show(variant);
  expect(el.textContent).toContain("正在读取说明");
  await show({ ...variant, id: "next" });
  await act(async () => finish([{ source: "旧版.txt", text: "过期的说明" }]));
  expect(el.textContent).toContain("此版本暂无作者说明");
  expect(el.textContent).not.toContain("过期");
  await show({ ...variant, id: "next", version: "2.0" });
  expect(el.textContent).toContain("无法读取版本目录");
  expect(el.querySelector(".ve-panel:not(.ve-commands) .btn")).toBeNull();
  expect(el.textContent).toContain("此版本未识别到游戏内指令");
});

const sample = {
  command: "-minerals", aliases: ["-m"], description: "晶矿增加 5000", usage: "", scope: "", developer: false,
};
const debug = { ...sample, command: "Stage2", aliases: [], developer: true, scope: "解放日", description: "" };

async function click(selector: string) {
  await act(async () => el.querySelector<HTMLButtonElement>(selector)!.click());
}

it("游戏内指令默认收起调试组，分别复制指令与别名，参数不写入剪贴板", async () => {
  root = createRoot(el);
  scan.mockResolvedValue({ commands: [{ ...sample, usage: "数量" }, debug], partial: true });
  copy.mockResolvedValue(true);
  await show(variant);
  expect(scan).toHaveBeenCalledWith(slot.slug, variant.id, false);
  expect([...el.querySelectorAll("details")].map((node) => node.open)).toEqual([true, false]);
  expect(el.textContent).toContain("数量");
  expect(el.textContent).toContain("用途未确认");
  expect(el.textContent).toContain("解放日");
  expect(el.textContent).toContain("不全");
  await click('[title="复制指令 -minerals"]');
  expect(copy).toHaveBeenLastCalledWith("-minerals");
  expect(notify).toHaveBeenLastCalledWith("success", expect.stringContaining("补上数量"));
  await click('[title="复制别名 -m"]');
  expect(copy).toHaveBeenLastCalledWith("-m");
  copy.mockResolvedValue(false);
  await click('[title="复制指令 Stage2"]');
  expect(notify).toHaveBeenLastCalledWith("error", expect.stringContaining("复制失败"));
});

it("长说明可完整复制，扫描出错不影响阅读与手动重试，脚本片段只显示为文本", async () => {
  root = createRoot(el);
  const original = "第 1 行\n第 2 行\n第 3 行\n第 4 行\n第 5 行\n末尾说明";
  read.mockResolvedValue([{ source: "指南.txt", text: original }]);
  const cmd = { ...sample, description: "<img src='x'>", scope: "<a>模拟</a>" };
  scan.mockRejectedValueOnce("读取地图失败").mockResolvedValueOnce({ commands: [cmd], partial: false });
  copy.mockResolvedValue(true);
  await show(variant);
  expect(el.textContent).not.toContain("末尾说明");
  expect(el.textContent).toContain("读取地图失败");
  await click(".ve-panelhead .btn-outline");
  expect(copy).toHaveBeenCalledWith(original);
  await click(".ve-panelhead .btn-text");
  expect(el.textContent).toContain("末尾说明");
  await click(".ve-commands .ve-panelhead .btn");
  expect(scan).toHaveBeenLastCalledWith(slot.slug, variant.id, true);
  expect(el.textContent).toContain("<img src='x'>");
  expect(el.querySelector("img, a")).toBeNull();
  expect(el.textContent).not.toContain("读取地图失败");
});

it("切换版本后丢弃旧扫描的迟到结果，同一版本重新渲染不重复请求", async () => {
  root = createRoot(el);
  let finish!: (data: GameCommands) => void;
  scan.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
  read.mockResolvedValue([{ source: "作者.txt", text: "说明已就绪" }]);
  await show(variant);
  expect(el.textContent).toContain("正在查找游戏内指令");
  expect(el.textContent).toContain("说明已就绪");
  await show({ ...variant });
  expect(scan).toHaveBeenCalledTimes(1);
  await show({ ...variant, imported_at: variant.imported_at + 1 });
  expect(scan).toHaveBeenCalledTimes(2);
  await act(async () => finish({ commands: [sample], partial: false }));
  expect(el.textContent).not.toContain("-minerals");
  expect(el.textContent).toContain("未识别到");
});

it("按关卡、别名和效果本地筛选，刷新失败保留结果，空列表清除筛选", async () => {
  root = createRoot(el);
  const records = { commands: [{ ...sample, aliases: ["-ore"] }, debug], partial: false };
  scan.mockResolvedValueOnce(records).mockRejectedValueOnce("刷新失败")
    .mockResolvedValueOnce({ commands: [], partial: false }).mockResolvedValueOnce(records);
  await show(variant);
  const filter = async (value: string) => {
    const field = el.querySelector("input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, value);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
  };
  await filter(" 解放日 ");
  expect(el.querySelector("details")?.open).toBe(true);
  expect(el.querySelector(".ve-command-name code")?.textContent).toBe("Stage2");
  await filter("晶矿");
  expect(el.querySelector(".ve-command-name code")?.textContent).toBe("-minerals");
  await filter("没有匹配项");
  expect(el.textContent).toContain("未找到匹配");
  await filter("-ORE");
  expect(el.querySelectorAll("details")).toHaveLength(1);
  expect(scan).toHaveBeenCalledTimes(1);
  const refresh = () => click(".ve-commands .ve-panelhead .btn");
  await refresh();
  expect(el.textContent).toContain("仍显示上次扫描结果");
  expect(el.textContent).toContain("-minerals");
  await refresh();
  expect(el.querySelector("input")).toBeNull();
  expect(el.textContent).toContain("未识别到游戏内指令");
  await refresh();
  expect(el.querySelector("input")?.value).toBe("");
  expect(el.querySelectorAll("details")).toHaveLength(2);
  expect(read).toHaveBeenCalledTimes(1);
});
