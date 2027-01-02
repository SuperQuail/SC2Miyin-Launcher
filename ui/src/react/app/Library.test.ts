import { describe, expect, it } from "vitest";

import { reminder } from "../views/campaigns/Support";
import catalog from "./catalog.json";
import { filterSections, groupEntries, searchLibrary } from "./librarySearch";

describe("战役库与投稿提醒", () => {
  it("北京时间 18:01 至次日 18:00 前持续提醒，跨年与午夜不重置", () => {
    for (const [time, on] of [
      ["2026-12-31T18:00:59.999", false], ["2026-12-31T18:01:00", true],
      ["2026-12-31T23:59:59", true], ["2027-01-01T00:00:00", true],
      ["2027-01-01T12:00:00", true], ["2027-01-01T17:59:59.999", true],
      ["2027-01-01T18:00:00", false], ["2027-01-01T18:01:00", true],
    ] as const) {
      expect(reminder(Date.parse(time + "+08:00")), time).toBe(on);
    }
  });

  it("各版本有独立介绍，实况与资源是两条分别核对的链接", () => {
    expect(catalog).toHaveLength(341);
    expect(catalog.filter(x => x.videoUrl)).toHaveLength(289);
    expect(new Set(catalog.map(x => x.videoUrl).filter(Boolean)).size).toBe(270);
    expect(new Set(catalog.map(x => x.id)).size).toBe(catalog.length);
    expect(new Set(catalog.map(x => x.description)).size).toBe(catalog.length);
    for (const x of catalog) {
      expect(x.description.length, x.name).toBeGreaterThan(35);
      expect([x.name, x.aliases, x.description, x.note, x.shareNote, x.videoTitle].join(" ")).not.toMatch(/https?:\/\/|[A-Z]:[\\/]|提取码|解压密码/i);
      if (x.videoUrl) {
        expect(x.videoUrl).toMatch(/^https:\/\/www\.bilibili\.com\/video\/BV[a-zA-Z0-9]{10}\/$/);
        expect(x.videoTitle).toBeTruthy();
      }
      expect(x.shareUrl, x.name).toBeTruthy();
      expect(x.shareNote || "").not.toMatch(/尚未找到|暂不对外公开/);
      if (x.extraUrl) {
        expect(x.extraLabel).toBeTruthy();
        expect(x.extraUrl).not.toBe(x.shareUrl);
      }
      for (const url of [x.shareUrl, x.extraUrl, x.translationUrl].filter(Boolean)) {
        const page = new URL(url!);
        expect(page.protocol).toBe("https:");
        expect(page.username || page.password).toBe("");
        expect(["www.curseforge.com", "drive.google.com", "pan.baidu.com", "pan.quark.cn", "cloud.189.cn", "wwawu.lanzouu.com"])
          .toContain(page.hostname);
      }
    }
  });

  it("圣诞系列按战役归类，火蝠版与原版分列，强化版和 UED 计划可按包名查找", () => {
    const christmas = catalog.filter(x => x.series === "圣诞快乐");
    expect(christmas.map(x => x.category)).toEqual([1, 2, 3, 1]);
    expect(groupEntries(christmas).map(([name, entries]) => [name, entries.length])).toEqual([
      ["圣诞快乐之翼", 2], ["圣诞快乐之心", 1], ["圣诞快乐之遗", 1],
    ]);
    expect(searchLibrary("猫灯 圣诞快乐")[0]?.name).toBe("火蝠爷爷祝你圣诞快乐之翼");
    const empire = searchLibrary("战斗爽强化版帝国之翼皇家兵工厂.zip")[0];
    expect(empire).toMatchObject({ name: "帝国之翼战斗爽版", family: "帝国之翼", category: 1 });
    expect(empire.shareUrl).toContain("9340d34fb986");
    const ued = searchLibrary("UED计划（自由之翼）3.0.4.rar")[0];
    expect(ued).toMatchObject({ category: 1, author: "米哈伊尔同志" });
    expect(ued.note).toContain("2.59");
    expect(new Set([...christmas, empire, ued].map(x => x.shareUrl)).size).toBe(6);
  });

  it("实况按作品和分支匹配，合集中的同名资源分开选择", () => {
    const entry = (name: string) => catalog.find(x => x.name === name)!;
    expect(searchLibrary("感染人之翼")[0]?.id).toBe(185);
    expect(searchLibrary("感染之翼·新生")[0]?.id).toBe(56);
    expect(entry("扎针之遗").videoUrl).toContain("BV1wuhnzdEpT");
    expect(entry("扎针之遗").shareUrl).toContain("23347101ce74");
    expect(entry("合体之翼").shareNote).toContain("Jogress wol.zip");
    expect(entry("合体之遗").shareNote).toContain("Jogress lotv.zip");
    expect(entry("合体之翼").videoUrl).not.toBe(entry("合体之遗").videoUrl);
    expect(entry("扎加拉之心 2.55").shareNote).toContain("扎心2.55.zip");
    expect(entry("原始泽鲁斯之心 3.6").shareUrl).not.toBe(entry("原始泽鲁斯之心重制版 0.9").shareUrl);
    expect(entry("星际一复刻战役 · 7.2").videoUrl).not.toBe(entry("星际一复刻战役 · 8.0.1").videoUrl);
    expect(searchLibrary("清道夫之翼")).toEqual([]);
  });

  it("Synergy 的四部换族战役各有两版，可按群文件名、别名或作者和系列搜索", () => {
    const swaps = catalog.filter(x => x.series === "换族" && x.author === "Synergy" && x.category <= 4);
    expect(groupEntries(swaps).map(([, items]) => items.map(x => x.name))).toEqual([
      ["自由之翼虫族版", "自由之翼神族版"],
      ["虫群之心人族版", "虫群之心神族版"],
      ["虚空之遗人族版", "虚空之遗虫族版"],
      ["诺娃的隐秘行动虫族版", "诺娃的隐秘行动神族版"],
    ]);
    for (const term of ["Synergy换族战役", "Synergy 的换族", "换族战役"]) {
      expect(searchLibrary(term), term).toEqual(expect.arrayContaining(swaps));
    }
    expect(searchLibrary("Synergy自由之翼换族虫族版")[0]?.id).toBe(5007);
    expect(searchLibrary("虫心星灵版")[0]?.id).toBe(5010);
    expect(searchLibrary("虚遗人族版")[0]?.id).toBe(5011);
    expect(searchLibrary("Kerrigan Covert Ops")[0]?.id).toBe(5013);
    expect(searchLibrary("诺瓦神族版")[0]?.id).toBe(5014);
    expect(searchLibrary("凯瑞甘的不隐秘行动")[0]?.id).toBe(5013);
    expect(searchLibrary("达拉姆的隐秘集结行动")[0]?.id).toBe(5014);
    for (const entry of swaps) {
      expect(searchLibrary(entry.name.replace("诺娃的", "") + ".txt")[0]?.id).toBe(entry.id);
      expect(entry.note).toMatch(/手动安装.*Maps.*Mods.*Launcher.*CCM/);
    }
    const slay = searchLibrary("杀戮际霸1.3.8.docx")[0];
    expect(slay).toMatchObject({ author: "Lammy", category: 6, series: "肉鸽" });
    expect(slay.note).toContain("独立启动器");
    expect(slay.videoUrl).toContain("BV1kQ1ezvESt");
    const links = [...swaps, slay].map(entry => entry.shareUrl);
    expect(new Set(links).size).toBe(9);
    const videos = [...swaps, slay].map(entry => entry.videoUrl).filter(Boolean);
    expect(new Set(videos).size).toBe(9);
    for (const link of links) expect(link).toMatch(/^https:\/\/pan\.quark\.cn\/s\/[a-f0-9]{12}$/);
  });

  it("星际尖塔的正式版、包内名称和聚合补丁都指向王枫的自制战役", () => {
    const spire = searchLibrary("星际尖塔")[0];
    expect(spire).toMatchObject({
      id: 5171, name: "星际尖塔", author: "王枫", category: 5, series: "肉鸽",
      shareUrl: "https://pan.quark.cn/s/6edf507d1ddf",
      videoUrl: "https://www.bilibili.com/video/BV19E2Vz8ESA/",
    });
    for (const term of [
      "星际尖塔v2.2正式版.docx", "Star Spire", "杀戮尖塔", "王枫 肉鸽",
      "星际尖塔.7z.001", "星际尖塔.7z.002", "星际尖塔.7z.003", "星际尖塔.7z.004",
      "2.2.2聚合补丁_首日补丁.zip", "patch-aggregate-2.2.6.zip", "patch-aggregate-2.2.7.zip",
    ]) {
      expect(searchLibrary(term)[0], term).toBe(spire);
    }
    expect(spire.note).toContain("杀戮尖塔");
    expect(spire.note).toMatch(/版本管理.*导入更新包.*2\.2\.7/);
    expect(spire.shareNote).toContain("补丁链接.txt");
  });

  it("按作品名或下载文件名找到对应版本，夸克链接不携带提取码", () => {
    const urls = new Set<string>();
    for (const [term, id] of [
      ["AcionMod.zip", 0], ["AI盟友自由之翼DLC1.zip", 1], ["战术军械库（普残）汉化V1.zip", 15],
      ["自由之翼噩梦难度.rar", 17], ["帝国之翼军械库版v1.2.zip", 170], ["联军之翼", 50],
      ["苏联之翼1.9正式版", 5004], ["苏联之翼5倍血", 5005], ["苏联之翼1.8挑战版（普残敌人2倍血）", 5006],
      ["融合之翼", 64], ["噩梦虫心", 77], ["起义狂潮3.0", 67], ["精英虫心v1.9", 91],
      ["净化者纪元", 107], ["定制兵种诺娃", 128], ["平衡版诺娃（Violet版诺娃）", 129],
      ["Real-Scale Mass Recall.zip", 192],
    ] as const) {
      const entry = searchLibrary(term)[0];
      expect(entry?.id, term).toBe(id);
      expect(entry.shareUrl, term).toMatch(/^https:\/\/pan\.quark\.cn\/s\/[a-f0-9]{12}$/);
      expect(entry.code, term).toBeUndefined();
      urls.add(entry.shareUrl);
    }
    expect(urls.size).toBe(17);
    expect(searchLibrary("苏联之翼")[0].id).toBe(5004);
    expect(searchLibrary("苏联之翼1.8 2倍血")[0].id).toBe(5006);
    expect(searchLibrary("苏联之翼1.8 5倍血")[0].id).toBe(5005);
    const find = (id: number) => catalog.find(x => x.id === id)!;
    expect(find(161).extraUrl).toBe(find(77).shareUrl);
    expect(find(161).extraCode).toBeUndefined();
    for (const id of [15, 170]) {
      expect(new URL(find(id).extraUrl!).hostname).toBe("pan.baidu.com");
      expect(find(id).extraCode).toBeTruthy();
    }
  });

  it("允许原作和汉化版共存，收录版、原作入口和实况互不覆盖", () => {
    const find = (id: number) => catalog.find(x => x.id === id)!;
    const versions = [2, 11, 27, 42, 47, 81, 87, 90, 91, 109, 125, 156, 161, 193, 194];
    for (const id of versions) {
      const entry = find(id);
      expect(new URL(entry.shareUrl).hostname).toBe("pan.quark.cn");
      expect(entry.linkLabel, entry.name).toBeTruthy();
      expect(entry.extraUrl, entry.name).toBeTruthy();
      expect(entry.shareNote, entry.name).toBeTruthy();
    }
    for (const id of [4, 8, 22, 23, 38, 168]) {
      expect(find(id).videoUrl, find(id).name).toBeTruthy();
    }
    expect(find(23).shareUrl).not.toBe(find(168).shareUrl);
    expect(find(160).shareUrl).toBe(find(158).shareUrl);
    for (const id of [137, 214, 215]) {
      expect(find(id).shareUrl).toBe(find(137).shareUrl);
      expect(find(id).note).toContain("Deep Dark Fantasies UPL.SC2Mod");
    }
    const nova = find(125);
    expect(nova.translationUrl).toBeTruthy();
    expect(new Set([nova.shareUrl, nova.extraUrl, nova.translationUrl, nova.videoUrl]).size).toBe(4);
  });

  it("所有展示名都能搜到自己且排在首位，所有筛选都有内容", () => {
    for (const item of catalog) {
      expect(searchLibrary(item.name)[0]?.id, item.name).toBe(item.id);
    }
    for (const { filters } of filterSections) {
      for (const filter of filters) {
        const accepted = catalog.filter(filter.accepts);
        expect(accepted.length, filter.label).toBeGreaterThan(0);
        expect(groupEntries(accepted).flatMap(([, entries]) => entries).length).toBe(accepted.length);
      }
    }
  });

  it("猫灯统一归入银河猫灯，简称和全名都能搜到全部作品", () => {
    const authors = filterSections.find(section => section.name === "作者")!.filters;
    expect(authors.some(f => f.label === "猫灯")).toBe(false);
    const works = catalog.filter(authors.find(f => f.label === "银河猫灯")!.accepts);
    expect(works.map(x => x.id)).toEqual(expect.arrayContaining([66, 142, 203, 207, 212, 5101, 5105, 5168]));
    for (const name of ["猫灯", "银河猫灯"]) {
      expect(searchLibrary(name)).toEqual(expect.arrayContaining(works));
    }
    expect(searchLibrary("Falcon2142").map(x => x.id)).toEqual(expect.arrayContaining([203, 5168]));
    expect(catalog.filter(authors.find(f => f.label === "SquinMas")!.accepts).map(x => x.id)).toContain(5168);
  });

  it("作者和系列各只有一个入口，联合作品可按署名查询，分类别名可搜", () => {
    const [races, authors, series] = filterSections.map(section => section.filters);
    for (const filters of [authors, series]) {
      expect(new Set(filters.map(f => f.label)).size).toBe(filters.length);
      expect(filters.some(f => / 的|的战役$/.test(f.label))).toBe(false);
    }
    for (const label of ["扯淡虾米", "gasnek"]) {
      expect(catalog.filter(authors.find(f => f.label === label)!.accepts).map(x => x.id)).toContain(93);
    }
    for (const entry of catalog.filter(x => x.author)) expect(authors.some(f => f.accepts(entry))).toBe(true);
    expect(catalog.filter(series.find(f => f.label === "肉鸽")!.accepts).map(x => x.id))
      .toEqual(expect.arrayContaining([5, 51, 52, 92, 93, 115, 189, 4960]));
    expect(searchLibrary("跨战役与合集")).toEqual(expect.arrayContaining(catalog.filter(races[6].accepts)));
  });

  it("简称、全角、空格、作者、视频别名、英文名与原始包名都可检索", () => {
    for (const [term, ids] of [
      ["真实比例虫心", [90, 194]], ["虫心 真实比例", [90, 194]], ["真实比例虚遗", [112]],
      ["AI盟友虫心", [72, 86]], ["ＡＩ虫心", [72, 86]], ["全员纸糊", [71]],
      ["F２ 船员", [4]], ["阿米什不存在的名字", []], ["Hags50", [5]], ["诺瓦", [125, 126]],
      ["Synergy 的换族", [235, 236]], ["Kit", [19, 202]], ["空地互换", [43]],
      ["真实比例 wOl", [42]], ["SCV", [172]], ["Violet", [9]],
      ["WarcraftWoL-RELEASE-1.1.3.zip", [10]], ["噩梦鸡翅", [17]], ["地堡之遗汉化版0.13RB5.7z", [109]],
      ["x2mod+喵遗缝合版", [139]], ["战役x2强化mod系列", [173, 5001, 5002, 5003]],
      ["尤摩扬之翼0.7.1更新布丁-需0.7版本-解压密码示例.zip", [167]],
      ["叛逃皇卫 文件夹.txt", [153]], ["三族狂潮V7.7更新日志.docx", [140]],
      ["jdddhsn的乱七八糟mod链接.txt", [136]], ["人类纪元2.09.3-平衡WorkWork-主体版本下载及更新日志.txt", [142]],
      ["合集（BY乐子人{作者别名}5月3日更新）.txt", [195]],
      ["让跳虫跑得飞快之心_手动安装_V3早先体验版 (1).zip", [204]],
      ["Act II Mission 12 - Untamed, Unbroken, Unleashed.SC2Map", [216]],
      ["UPL之翼 1.15（整理版）.zip", [8]], ["合作虫群之心 1.0 中文版V0.1（整理版）.zip", [156]],
      ["UPL终章 三张独立地图（需配套模组）.zip", [137, 214, 215]],
      ["尤摩扬之翼 3.1 手动安装.zip", [168]],
    ] as const) {
      const found = searchLibrary(term).map(x => x.id);
      if (ids.length) expect(found, term).toEqual(expect.arrayContaining([...ids]));
      else expect(found, term).toEqual([]);
    }
    expect(searchLibrary("Amiths")).toEqual(searchLibrary("Amith"));
    expect(searchLibrary("Amiths").length).toBeGreaterThanOrEqual(6);
    expect(searchLibrary(" ")).toEqual(catalog);
  });
});
