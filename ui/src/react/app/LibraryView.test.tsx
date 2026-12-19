import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "../../api/bridge";
import { copyText } from "../lib/clipboard";
import { Support } from "../views/campaigns/Support";
import { Library } from "./Library";
import catalog from "./catalog.json";

vi.mock("../../api/bridge", () => ({
  api: { openUrl: vi.fn().mockResolvedValue(undefined), latestSc2Video: vi.fn() },
}));
vi.mock("../lib/clipboard", () => ({ copyText: vi.fn().mockResolvedValue(true) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const notify = vi.fn();
let root: Root;
beforeEach(() => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(() => {
  act(() => root.unmount());
  document.body.innerHTML = "";
  localStorage.clear();
  vi.useRealTimers();
  vi.clearAllMocks();
});

function button(selector: string, text: string) {
  return [...document.querySelectorAll<HTMLButtonElement>(selector)].find(el => el.textContent?.includes(text))!;
}

function input(value: string) {
  const field = document.querySelector("input")!;
  act(() => {
    // 启动器右键菜单直接写入 value 后再派发 input，React 的 onChange 会忽略这个写入。
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

describe("战役库界面", () => {
  it("在不同分类粘贴后重查全库，选中行与详情同步，空结果可以清除", () => {
    act(() => root.render(<Library notify={notify} />));
    act(() => button("aside button", "诺娃").click());
    input("真实比例虫心");
    expect(document.querySelector("aside [aria-pressed=true]")?.textContent).toContain("全部战役");
    const title = document.querySelector("article h2")!.textContent!;
    expect(title).toContain("真实比例虫群之心");
    expect(document.querySelector(".atlas-list [aria-pressed=true]")?.textContent).toContain(title);
    expect(document.querySelector("article")?.textContent).not.toMatch(/本地管理|导入本地包/);
    input("不存在的战役qqq");
    expect(document.querySelector(".atlas-list")?.textContent).toContain("没有找到");
    expect(document.querySelector("article h2")).toBeNull();
    act(() => button(".atlas-list button", "清空搜索").click());
    expect(document.querySelector("input")?.value).toBe("");
    expect(document.querySelector("article h2")).toBeTruthy();
  });

  it("展开和收起后保留具体版本，分享和实况分别打开选中条目的链接", async () => {
    act(() => root.render(<Library notify={notify} />));
    const group = button(".atlas-list button", "帝国之翼及其改版");
    act(() => group.click());
    act(() => button(".versions button", "轻享版").click());
    act(() => group.click());
    expect(group.getAttribute("aria-current")).toBe("true");
    act(() => group.click());
    expect(document.querySelector(".versions [aria-pressed=true]")?.textContent).toContain("轻享版");
    const item = catalog.find(x => x.id === 171)!;
    expect(document.querySelectorAll("article button")).toHaveLength(2);
    await act(async () => button("article button", "夸克网盘").click());
    await act(async () => button("article button", "观看").click());
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.videoUrl]]);
    expect(copyText).not.toHaveBeenCalled();
  });

  it("苏联之翼的正式版、两种生命倍率及旧改版分列，点击打开各自资源", async () => {
    act(() => root.render(<Library notify={notify} />));
    act(() => button(".atlas-list button", "苏联之翼及其改版").click());
    const versions = document.querySelector(".versions")!;
    for (const version of ["末影合集", "汉化合辑", "1.6挑战版"]) {
      expect(versions.textContent).toContain(version);
    }
    for (const [label, id] of [["1.9 正式版", 5004], ["5 倍血", 5005], ["2 倍血", 5006]] as const) {
      act(() => button(".versions button", label).click());
      expect(document.querySelector("article h2")?.textContent).toContain(label);
      await act(async () => button("article button", "夸克网盘").click());
      expect(api.openUrl).toHaveBeenLastCalledWith(catalog.find(x => x.id === id)!.shareUrl);
    }
  });

  it("战役本体与配套资源各自打开，不把替代更新包误标成本版", async () => {
    act(() => root.render(<Library notify={notify} />));
    const item = catalog.find(x => x.id === 200)!;
    input(item.name);
    await act(async () => button("article button", "战役本体").click());
    await act(async () => button("article button", "配套模组").click());
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.extraUrl]]);
    expect(copyText).not.toHaveBeenCalled();
    expect(document.querySelector("article")?.textContent).not.toContain(item.code);
    await act(async () => button("article button", "复制").click());
    expect(copyText).toHaveBeenCalledWith(item.code);
    expect(notify).toHaveBeenCalledWith("success", "已复制提取码");
    input("地堡之遗汉化版0.13RB5");
    expect(document.querySelector("article")?.textContent).toContain("缺少依赖");
    expect(button("article button", "RB7")).toBeTruthy();
  });

  it("实况与两个难度的下载入口分别打开，提取码与对应的版本匹配", async () => {
    act(() => root.render(<Library notify={notify} />));
    const item = catalog.find(x => x.id === 57)!;
    input(item.name);
    for (const name of ["噩梦版", "普残汉化版", "观看实况"]) {
      await act(async () => button("article button", name).click());
    }
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.extraUrl], [item.videoUrl]]);
    for (const label of ["噩梦版", "普残汉化版"]) {
      const control = document.querySelector<HTMLButtonElement>('article button[aria-label="复制' + label + '提取码"]')!;
      await act(async () => control.click());
    }
    expect(vi.mocked(copyText).mock.calls).toEqual([[item.code], [item.extraCode]]);
  });

  it("AI 盟友诺娃的 2.3、原作、机翻和实况四个入口均可独立访问", async () => {
    act(() => root.render(<Library notify={notify} />));
    const item = catalog.find(x => x.id === 125)!;
    input(item.name);
    for (const name of ["2.3 版", "原作分享", "机翻汉化版", "观看实况"]) {
      await act(async () => button("article button", name).click());
    }
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.extraUrl], [item.translationUrl], [item.videoUrl]]);
    expect(copyText).not.toHaveBeenCalled();
  });

  it("UPL 之翼可同时访问授权整理版与实况，并能切换到注明依赖的终章地图", async () => {
    act(() => root.render(<Library notify={notify} />));
    const item = catalog.find(x => x.id === 8)!;
    input("UPL之翼");
    await act(async () => button("article button", "1.15").click());
    await act(async () => button("article button", "观看实况").click());
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.videoUrl]]);
    input("UPL进入虚空");
    expect(document.querySelector("article")?.textContent).toContain("Deep Dark Fantasies UPL.SC2Mod");
  });

  it("关闭定时器后不自动查询、不显示提醒，点击仍打开投稿页", async () => {
    localStorage.setItem("miyin.supportTimer", "0");
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:05:00Z"));
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(icon.textContent).toContain("SC2绝迹最新视频");
    expect(api.latestSc2Video).not.toHaveBeenCalled();
    act(() => icon.focus());
    act(() => { vi.advanceTimersByTime(120000); });
    expect(api.latestSc2Video).not.toHaveBeenCalled();
    await act(async () => icon.click());
    expect(api.openUrl).toHaveBeenCalledWith("https://space.bilibili.com/32724316/video");
    expect(notify).not.toHaveBeenCalled();
  });

  it("投稿查询被拒绝时不影响使用，点击回退到投稿页", async () => {
    vi.mocked(api.latestSc2Video).mockRejectedValue(new Error("offline"));
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    await act(async () => icon.click());
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("无法获取最新视频"));
    expect(api.openUrl).toHaveBeenLastCalledWith("https://space.bilibili.com/32724316/video");
  });

  it("日间可直接打开最新视频，跨过 18:01 和午夜正确更新，断网时明确提示", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:00:59Z"));
    vi.mocked(api.latestSc2Video).mockResolvedValue(null)
      .mockResolvedValueOnce("https://www.bilibili.com/video/BV1234567890/");
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(icon.textContent).toContain("SC2绝迹最新视频");
    expect(icon.textContent).not.toContain("点它");
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    expect(api.openUrl).not.toHaveBeenCalled();
    act(() => icon.focus());
    await act(async () => icon.click());
    await act(async () => icon.click());
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    expect(api.openUrl).toHaveBeenCalledTimes(2);
    expect(api.openUrl).toHaveBeenCalledWith("https://www.bilibili.com/video/BV1234567890/");
    act(() => { vi.advanceTimersByTime(1000); });
    expect(icon.textContent).toContain("点它");
    expect(api.latestSc2Video).toHaveBeenCalledTimes(2);
    await act(async () => icon.click());
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("无法获取最新视频"));
    expect(api.openUrl).toHaveBeenLastCalledWith("https://space.bilibili.com/32724316/video");
    vi.setSystemTime(new Date("2026-12-17T16:00:00Z"));
    act(() => { document.dispatchEvent(new Event("visibilitychange")); });
    expect(icon.textContent).not.toContain("点它");
  });

  it("星标按钮仍指向 NeoBot 仓库", async () => {
    act(() => root.render(<Support notify={notify} />));
    const star = document.querySelector<HTMLButtonElement>(".support-author")!;
    expect(star.textContent).toContain("添加星标支持作者");
    await act(async () => star.click());
    expect(api.openUrl).toHaveBeenCalledWith("https://github.com/SuperQuail/NeoBot/");
  });
});
