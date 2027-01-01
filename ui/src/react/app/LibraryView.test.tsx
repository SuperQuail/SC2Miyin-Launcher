import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "../../api/bridge";
import { copyText } from "../lib/clipboard";
import { Support } from "../views/campaigns/Support";
import { Library } from "./Library";
import catalog from "./catalog.json";

vi.mock("../../api/bridge", () => ({
  api: {
    openUrl: vi.fn().mockResolvedValue(undefined),
    openBilibiliMini: vi.fn().mockResolvedValue(undefined),
    latestSc2Video: vi.fn(),
  },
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
  window.history.replaceState(null, "", "/");
  window.dispatchEvent(new Event("popstate"));
  vi.useRealTimers();
  vi.clearAllMocks();
});

function embeddedUrl(): string | null {
  return new URLSearchParams(location.search).get("url");
}

function button(selector: string, text: string) {
  return [...document.querySelectorAll<HTMLButtonElement>(selector)].find(el => el.textContent?.includes(text))!;
}

function input(value: string) {
  const field = document.querySelector("input")!;
  act(() => {
    // 启动器右键菜单直接写入 value 后再派发 input 事件，React 的 onChange 会忽略该写入。
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

describe("战役库界面", () => {
  it("从中栏可以逐一选中全部版本，右栏每个资源按钮都指向当前条目", () => {
    act(() => root.render(<Library notify={notify} />));
    const entries = new Map(catalog.map(item => [item.name, item]));
    const visited = new Set<number>();
    function checkSelection() {
      const title = document.querySelector("article h2")!.textContent!;
      const item = entries.get(title)!;
      expect(item, title).toBeDefined();
      expect(visited.has(item.id), title).toBe(false);
      visited.add(item.id);
      vi.mocked(api.openUrl).mockClear();
      vi.mocked(api.openBilibiliMini).mockClear();
      vi.mocked(copyText).mockClear();
      window.history.replaceState(null, "", "/");
      const buttons = document.querySelectorAll<HTMLButtonElement>("article .atlas-links button");
      act(() => buttons.forEach(link => link.click()));
      const expected = [item.shareUrl, item.extraUrl, item.translationUrl].filter(Boolean);
      expect(vi.mocked(api.openUrl).mock.calls.map(([link]) => link), title).toEqual(expected);
      if (item.videoUrl) {
        expect(embeddedUrl(), title).toBe(item.videoUrl);
        if (/BV[0-9A-Za-z]{10}/.test(item.videoUrl)) {
          expect(api.openBilibiliMini, title).toHaveBeenCalledWith(item.videoUrl, item.videoTitle || item.name);
        } else {
          expect(api.openBilibiliMini, title).not.toHaveBeenCalled();
        }
      } else {
        expect(api.openBilibiliMini, title).not.toHaveBeenCalled();
      }
      expect(vi.mocked(copyText).mock.calls.map(([value]) => value), title).toEqual([item.code, item.extraCode].filter(Boolean));
    }
    for (const row of document.querySelectorAll<HTMLButtonElement>(".atlas-row")) {
      act(() => row.click());
      const versions = document.querySelectorAll<HTMLButtonElement>(".atlas-list .atlas-versions button");
      if (!versions.length) checkSelection();
      for (const version of versions) {
        act(() => version.click());
        checkSelection();
      }
    }
    expect(visited.size).toBe(catalog.length);
  }, 30000);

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

  it("左栏三种筛选互相切换，作者显示名称与数量，系列跨作者合并", () => {
    act(() => root.render(<Library notify={notify} />));
    expect([...document.querySelectorAll(".atlas-glass > *")].map(node => node.tagName))
      .toEqual(["ASIDE", "SECTION", "ARTICLE"]);
    const modes = [...document.querySelectorAll<HTMLInputElement>("aside input[type=radio]")];
    expect(modes.map(el => el.value)).toEqual(["种族", "作者", "系列"]);
    const labels = () => [...document.querySelectorAll("aside button span")].map(node => node.textContent);
    expect(labels()).toEqual(["全部战役", "自由之翼", "虫群之心", "虚空之遗", "诺娃的隐秘行动", "自制战役", "其它"]);
    act(() => button("aside button", "其它").click());
    expect(document.querySelector("[role=status]")?.textContent).toBe("8 项");
    act(() => modes[1].click());
    expect(labels()).toEqual(expect.arrayContaining(["Amith", "梅莉", "Kit", "Hags50", "坚果", "星辰爱吸猫"]));
    expect(document.querySelector("aside button svg, aside button img")).toBeNull();
    expect(document.querySelectorAll("aside button small")).toHaveLength(labels().length);
    expect(button("aside button", "Kit").querySelector("small")?.textContent).toBe("6");
    act(() => button("aside button", "Kit").click());
    expect(document.querySelector("[role=status]")?.textContent).toBe("6 项");
    expect(document.querySelector(".atlas-list")?.textContent).toContain("因子之翼");
    input("因子之翼");
    expect(button("aside button", "Kit").querySelector("small")?.textContent).toBe("1");
    input("");
    expect(button("aside button", "Kit").querySelector("small")?.textContent).toBe("6");
    act(() => modes[2].click());
    expect(labels()).toContain("换族");
    expect(labels().filter(label => label?.includes("肉鸽"))).toEqual(["肉鸽"]);
    act(() => button("aside button", "肉鸽").click());
    expect(document.querySelector("[role=status]")?.textContent).toBe("20 项");
    expect(document.querySelector(".atlas-versions")?.textContent).toMatch(/Hags50.*Redfrog.*疯狂星期四/);
    input("真实比例虫心");
    expect(document.querySelector("[role=status]")?.textContent).toBe("找到 2 项");
    expect(document.querySelector(".atlas-versions")?.textContent).toContain("1.8 翻译补全");
  });

  it("换族按原战役在中栏选种族，杀戮际霸单独提示启动方式", () => {
    act(() => root.render(<Library notify={notify} />));
    act(() => document.querySelector<HTMLInputElement>('aside input[value="系列"]')!.click());
    const swaps = button("aside button", "换族");
    expect(swaps.querySelector("small")?.textContent).toBe("10");
    act(() => swaps.click());
    expect(document.querySelector("article h2")?.textContent).toBe("自由之翼虫族版");
    act(() => button(".atlas-versions button", "神族版").click());
    expect(document.querySelector("article h2")?.textContent).toBe("自由之翼神族版");
    expect(document.querySelector(".atlas-note")?.textContent).toContain("手动安装");
    expect(document.querySelector(".atlas-links")?.textContent).toContain("下载 神族版");
    input("杀戮际霸");
    expect(document.querySelector(".atlas-note")?.textContent).toContain("独立启动器");
    expect(document.querySelector(".atlas-links")?.textContent).toContain("观看实况");
  });

  it("中栏展开和收起时保留具体版本，右栏仅有详情、资源和实况", async () => {
    act(() => root.render(<Library notify={notify} />));
    const group = button(".atlas-list button", "帝国之翼");
    act(() => group.click());
    expect(document.querySelector("article h2")?.textContent).toBe("帝国之翼");
    expect(document.querySelectorAll(".atlas-list .atlas-versions button")).toHaveLength(4);
    expect([...document.querySelectorAll(".atlas-versions small")].map(node => node.textContent))
      .toEqual(["子神", "Misuki", "星辰爱吸猫、坚果", "jddhsn"]);
    expect(document.querySelector("article .atlas-versions")).toBeNull();
    act(() => button(".atlas-list .atlas-versions button", "轻享版").click());
    expect(document.querySelector(".atlas-info")?.textContent).toContain("噩梦关卡");
    act(() => group.click());
    expect(group.getAttribute("aria-pressed")).toBe("true");
    expect(group.getAttribute("aria-expanded")).toBe("false");
    expect(group.textContent).toContain("轻享版 1.6");
    expect(document.querySelector(".atlas-versions")).toBeNull();
    expect(document.querySelector("article h2")?.textContent).toBe("帝国之翼轻享版");
    act(() => group.click());
    expect(group.getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector(".atlas-versions [aria-pressed=true]")?.textContent).toContain("轻享版");
    const item = catalog.find(x => x.id === 171)!;
    expect(document.querySelectorAll(".atlas-links button")).toHaveLength(3);
    expect(document.querySelectorAll("article button")).toHaveLength(3);
    await act(async () => button(".atlas-links button", "下载").click());
    await act(async () => button(".atlas-links button", "观看").click());
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl]]);
    expect(embeddedUrl()).toBe(item.videoUrl);
    expect(api.openBilibiliMini).not.toHaveBeenCalled();
    expect(copyText).not.toHaveBeenCalled();
  });

  it("Ctrl+F 搜索后可用方向键进出中栏版本，右栏随选中项更新", () => {
    act(() => root.render(<Library notify={notify} />));
    const key = (name: string, ctrlKey = false) => act(() => {
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: name, ctrlKey, bubbles: true }));
    });
    const field = document.querySelector('input[type="search"]')!;
    key("f", true);
    expect(document.activeElement).toBe(field);
    input("真实比例虫心");
    key("ArrowDown");
    expect(document.activeElement).toBe(document.querySelector(".atlas-row"));
    key("ArrowDown");
    key("ArrowDown");
    const second = button(".atlas-versions button", "1.8 翻译补全");
    expect(document.activeElement).toBe(second);
    act(() => second.click());
    expect(document.querySelector("article h2")?.textContent).toBe("真实比例虫群之心翻译补全");
    expect(document.querySelector("article .atlas-links")?.textContent).toContain("1.8 翻译补全");
    key("ArrowUp");
    key("ArrowUp");
    key("ArrowUp");
    expect(document.activeElement).toBe(field);
    key("Escape");
    expect(document.querySelector("[role=status]")?.textContent).toBe(catalog.length + " 项");
  });

  it("苏联之翼的正式版、两种生命倍率与其余改版分列，点击打开各自资源", async () => {
    act(() => root.render(<Library notify={notify} />));
    act(() => button(".atlas-list button", "苏联之翼").click());
    const versions = document.querySelector(".atlas-versions")!;
    for (const version of ["末影合集", "汉化合辑", "1.6挑战版"]) {
      expect(versions.textContent).toContain(version);
    }
    for (const [label, id] of [["1.9 正式版", 5004], ["1.8 高血量版", 5005], ["1.8 挑战版", 5006]] as const) {
      const version = button(".atlas-versions button", label);
      expect(version.querySelector("small")).toBeNull();
      act(() => version.click());
      expect(document.querySelector("article h2")?.textContent).toBe(catalog.find(x => x.id === id)!.name);
      await act(async () => button(".atlas-links button", "下载").click());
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
    await act(async () => document.querySelector<HTMLButtonElement>(".atlas-copy")!.click());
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
    expect(document.querySelector(".atlas-resource")?.textContent).not.toMatch(/百度网盘|复制提取码/);
    for (const name of ["噩梦版", "普残汉化版", "观看实况"]) {
      await act(async () => button("article button", name).click());
    }
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.extraUrl]]);
    expect(embeddedUrl()).toBe(item.videoUrl);
    for (const label of ["噩梦版", "普残汉化版"]) {
      const control = document.querySelector<HTMLButtonElement>('article button[aria-label="复制' + label + '提取码"]')!;
      expect(control.previousElementSibling?.textContent).toContain(label);
      expect(control.previousElementSibling?.getAttribute("title")).toBe("百度网盘");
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
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl], [item.extraUrl], [item.translationUrl]]);
    expect(embeddedUrl()).toBe(item.videoUrl);
    expect(copyText).not.toHaveBeenCalled();
  });

  it("UPL 之翼可同时访问授权整理版与实况，并能切换到注明依赖的终章地图", async () => {
    act(() => root.render(<Library notify={notify} />));
    const item = catalog.find(x => x.id === 8)!;
    input("UPL之翼");
    await act(async () => button("article button", "1.15").click());
    await act(async () => button("article button", "观看实况").click());
    expect(vi.mocked(api.openUrl).mock.calls).toEqual([[item.shareUrl]]);
    expect(embeddedUrl()).toBe(item.videoUrl);
    input("UPL进入虚空");
    expect(document.querySelector("article")?.textContent).toContain("Deep Dark Fantasies UPL.SC2Mod");
  });

});

describe("首页投稿提醒", () => {
  const key = "miyin.support.clickedCycle";
  afterEach(() => {
    vi.restoreAllMocks();
    localStorage.removeItem(key);
    localStorage.removeItem("miyin.supportTimer");
  });

  function mountAt(time: string) {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(time + "+08:00"));
    vi.mocked(api.latestSc2Video).mockResolvedValue("https://www.bilibili.com/video/BV1234567890/");
    act(() => root.render(<Support notify={notify} />));
    return document.querySelector<HTMLButtonElement>(".support-latest")!;
  }

  it("18:00 仍可点击，18:01 重新查询，断网点击后本轮不显示气泡", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:00:59Z"));
    vi.mocked(api.latestSc2Video).mockResolvedValue(null)
      .mockResolvedValueOnce("https://www.bilibili.com/video/BV1234567890/");
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(icon.textContent).not.toContain("点它");
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    act(() => icon.focus());
    await act(async () => icon.click());
    await act(async () => icon.click());
    expect(localStorage.getItem(key)).toBeNull();
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    expect(embeddedUrl()).toBe("https://www.bilibili.com/video/BV1234567890/");
    expect(api.openUrl).not.toHaveBeenCalled();
    act(() => { vi.advanceTimersByTime(1000); });
    expect(icon.textContent).toContain("点它");
    expect(api.latestSc2Video).toHaveBeenCalledTimes(2);
    await act(async () => icon.click());
    expect(icon.textContent).not.toContain("点它");
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("无法获取最新视频"));
    expect(embeddedUrl()).toBe("https://space.bilibili.com/32724316/video");
    vi.setSystemTime(new Date("2026-12-17T16:00:00Z"));
    act(() => { document.dispatchEvent(new Event("visibilitychange")); });
    expect(icon.textContent).not.toContain("点它");
  });

  it("未点击时跨午夜与次日白天持续提醒，18:00 隐藏一分钟", () => {
    const icon = mountAt("2026-12-20T23:59:59");
    act(() => icon.focus());
    act(() => { vi.advanceTimersByTime(1000); });
    expect(icon.textContent).toContain("点它");
    vi.setSystemTime(new Date("2026-12-21T17:59:59+08:00"));
    act(() => { window.dispatchEvent(new Event("focus")); });
    expect(icon.textContent).toContain("点它");
    act(() => { vi.advanceTimersByTime(1000); });
    expect(icon.textContent).not.toContain("点它");
    expect(icon.disabled).toBe(false);
    act(() => { vi.advanceTimersByTime(60_000); });
    expect(icon.textContent).toContain("点它");
    expect(localStorage.getItem(key)).toBeNull();
  });

  it("点击后立即隐藏，跨午夜重新打开仍记得点击，下一轮恢复", async () => {
    const icon = mountAt("2026-12-31T20:00:00");
    expect(icon.textContent).toContain("点它");
    await act(async () => icon.querySelector("span")!.click());
    expect(icon.textContent).not.toContain("点它");
    expect(localStorage.getItem(key)).toBe(String(Date.parse("2026-12-31T18:01:00+08:00")));
    act(() => root.render(null));
    vi.setSystemTime(new Date("2027-01-01T12:00:00+08:00"));
    act(() => root.render(<Support notify={notify} />));
    const reopened = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(reopened.textContent).not.toContain("点它");
    await act(async () => reopened.click());
    expect(embeddedUrl()).toBe("https://www.bilibili.com/video/BV1234567890/");
    expect(api.openUrl).not.toHaveBeenCalled();
    vi.setSystemTime(new Date("2027-01-01T18:01:00+08:00"));
    act(() => { document.dispatchEvent(new Event("visibilitychange")); });
    expect(reopened.textContent).toContain("点它");
  });

  it("次日上午的点击计入前一天开始的提醒，其他窗口点击也会同步", () => {
    const icon = mountAt("2027-01-04T08:30:00");
    expect(icon.textContent).toContain("点它");
    const start = String(Date.parse("2027-01-03T18:01:00+08:00"));
    localStorage.setItem(key, start);
    act(() => { window.dispatchEvent(new StorageEvent("storage", { key, newValue: start })); });
    expect(icon.textContent).not.toContain("点它");
  });

  it("无法访问本地存储时，同一次启动内切换页面仍不重复提示", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => { throw new Error("blocked"); });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("blocked"); });
    const icon = mountAt("2027-01-05T12:00:00");
    await act(async () => icon.click());
    act(() => root.render(null));
    act(() => root.render(<Support notify={notify} />));
    expect(document.querySelector<HTMLButtonElement>(".support-latest")!.textContent).not.toContain("点它");
    vi.setSystemTime(new Date("2027-01-05T18:01:00+08:00"));
    act(() => { window.dispatchEvent(new Event("focus")); });
    expect(document.querySelector<HTMLButtonElement>(".support-latest")!.textContent).toContain("点它");
  });

  it("关闭定时器后不自动查询、不显示提醒，点击仍打开投稿页", async () => {
    localStorage.setItem("miyin.supportTimer", "0");
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:05:00Z"));
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(icon.textContent).toContain("SC2绝迹最新视频");
    expect(icon.textContent).not.toContain("点它");
    expect(api.latestSc2Video).not.toHaveBeenCalled();
    act(() => icon.focus());
    act(() => { vi.advanceTimersByTime(120000); });
    expect(api.latestSc2Video).not.toHaveBeenCalled();
    await act(async () => icon.click());
    expect(embeddedUrl()).toBe("https://space.bilibili.com/32724316/video");
    expect(api.openUrl).not.toHaveBeenCalled();
    expect(notify).not.toHaveBeenCalled();
  });

  it("投稿查询被拒绝时不影响使用，点击回退到投稿页", async () => {
    vi.mocked(api.latestSc2Video).mockRejectedValue(new Error("offline"));
    act(() => root.render(<Support notify={notify} />));
    const icon = document.querySelector<HTMLButtonElement>(".support-latest")!;
    expect(api.latestSc2Video).toHaveBeenCalledTimes(1);
    await act(async () => icon.click());
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("无法获取最新视频"));
    expect(embeddedUrl()).toBe("https://space.bilibili.com/32724316/video");
  });

  it("小窗播放按钮直接把最新视频交给弹幕小窗", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2027-02-01T10:00:00+08:00"));
    vi.mocked(api.latestSc2Video).mockResolvedValue("https://www.bilibili.com/video/BV1234567890/");
    act(() => root.render(<Support notify={notify} />));
    const mini = document.querySelector<HTMLButtonElement>(".support-mini")!;
    await act(async () => mini.click());
    expect(api.openBilibiliMini).toHaveBeenCalledWith(
      "https://www.bilibili.com/video/BV1234567890/",
      "SC2绝迹最新视频",
    );
  });

  it("星标按钮仍指向 NeoBot 仓库", async () => {
    act(() => root.render(<Support notify={notify} />));
    const star = document.querySelector<HTMLButtonElement>(".support-author")!;
    expect(star.textContent).toContain("添加星标支持作者");
    await act(async () => star.click());
    expect(api.openUrl).toHaveBeenCalledWith("https://github.com/SuperQuail/NeoBot/");
  });
});
