import catalog from "./catalog.json";

export type Entry = (typeof catalog)[number];
export const categories = ["全部战役", "自由之翼", "虫群之心", "虚空之遗", "诺娃的隐秘行动", "自制战役", "其它"];
const shortNames = ["", "WoL 鸡翅", "HotS", "LotV", "NCO 诺娃隐秘行动 Nova", "自定义战役", "跨战役与合集 其他"];

function normalize(text: string) {
  return text.normalize("NFKC").toLowerCase()
    .replace(/[\p{P}\p{Z}\p{S}\s]+/gu, "")
    .replace(/諾/g, "诺").replace(/诺瓦/g, "诺娃")
    .replace(/蟲/g, "虫").replace(/虛/g, "虚").replace(/遺/g, "遗")
    .replace(/戰/g, "战").replace(/隱/g, "隐").replace(/動/g, "动")
    .replace(/虫心/g, "虫群之心").replace(/虚遗/g, "虚空之遗")
    .replace(/amiths/g, "amith").replace(/roguelike|roguelite/g, "肉鸽");
}

export type Filter = { label: string; accepts: (entry: Entry) => boolean };
export const campaigns = categories.map((label, i) => ({
  label, accepts: (x: Entry) => !i || x.category === i,
}));

// 联合作品在每位署名作者下各出现一次，详情保留原始署名和汉化说明。
export function authorsOf({ author }: Entry) {
  return author.replace(/(?: 等| \(based on .+\)|（汉化整合）)$/, "").split(/、| & /).filter(Boolean);
}

// 同一作品可以兼具两种玩法，例如 AI 盟友版的起义狂潮。
const familyTags: Record<string, string> = {
  起义狂潮: "狂潮", 尤摩扬狂潮: "狂潮", 星际一复刻: "星际一复刻", 净化者纪元: "纪元",
};
function seriesOf({ series, family }: Entry) {
  return [series, familyTags[family]].filter(Boolean);
}

function collectFilters(names: (item: Entry) => string[], featured: string[] = []): Filter[] {
  const groups = new Map<string, Set<Entry>>();
  for (const item of catalog) {
    for (const label of names(item)) {
      if (!groups.has(label)) groups.set(label, new Set());
      groups.get(label)!.add(item);
    }
  }
  const order = (label: string) => featured.includes(label) ? featured.indexOf(label) : featured.length;
  return [...groups]
    .sort(([a, x], [b, y]) => order(a) - order(b) || y.size - x.size || a.localeCompare(b, "zh-CN"))
    .map(([label, items]) => ({ label, accepts: entry => items.has(entry) }));
}

export const filterSections = [
  { name: "种族", filters: campaigns },
  { name: "作者", filters: collectFilters(authorsOf, ["梅莉", "Amith", "Kit"]) },
  { name: "系列", filters: collectFilters(seriesOf, ["肉鸽", "真实比例", "换族", "AI 盟友"]) },
];

// 索引只建一次。描述和视频标题可以补充别名，但作品名、作者和系列优先。
const index = catalog.map(item => {
  const { name, author, series, family, category, description, aliases, videoTitle } = item;
  const fields = [name, author, ...seriesOf(item), family, categories[category], aliases, shortNames[category],
    author && author + "的战役", author && series && author + "的" + series + "战役",
    author && series && author + series + "战役", family && family + "及其改版"];
  const core = fields.flatMap(s => s ? [normalize(s)] : []);
  return { item, core, text: [...core, normalize(videoTitle || ""), normalize(description)].join(" ") };
});

export function searchLibrary(query: string): Entry[] {
  // 下载器的重名编号、依赖和解压附注不属于作品名，也无需存进别名索引。
  const title = query.normalize("NFKC").trim()
    .replace(/(?:\s*\(\d+\))?\.(?:zip|7z|rar|sc2map|sc2mod|txt|docx?)$/i, "")
    .replace(/^.*\(by\s*([^{}()]+)\{[^}]*\}.*更新\)$/i, "$1")
    .replace(/[-_\s]*(?:需\s*\d+(?:\.\d+)*\s*版本|解压(?:密码|码)|提取码|主体版本下载|更新日志|(?:网盘|下载)?链接|文件夹).*$/, "")
    .trim();
  const exact = normalize(title);
  if (!exact) return catalog;
  // “真实比例虫心”和“虫心 真实比例”都可以命中，名称与资料片也能跨字段匹配。
  const tokens = title.split(/\s+/).flatMap(word =>
    normalize(word).split(/(自由之翼|虫群之心|虚空之遗|诺娃|换族|wol|hots|lotv|nco)/)
  ).filter(Boolean);
  const results = [];
  for (const { item, core, text } of index) {
    const rank = core[0] === exact ? 0 : core[0].includes(exact) ? 1
      : core.some(field => field.includes(exact)) ? 2
      : tokens.every(word => core[0].includes(word)) ? 3
      : tokens.every(word => core.some(field => field.includes(word))) ? 4
      : tokens.every(word => text.includes(word)) ? 5 : -1;
    if (rank === -1) continue;
    results.push({ item, rank });
  }
  return results.sort((a, b) => a.rank - b.rank).map(x => x.item);
}

export function groupEntries(entries: Entry[], preferBase = false) {
  const groups = new Map<string, Entry[]>();
  for (const entry of entries) {
    const name = entry.family || entry.name;
    if (!groups.has(name)) groups.set(name, []);
    const group = groups.get(name)!;
    if (preferBase && entry.name === name) group.unshift(entry);
    else group.push(entry);
  }
  return [...groups];
}
