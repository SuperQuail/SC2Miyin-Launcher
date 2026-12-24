import type { CampaignType } from "./types";

/**
 * 各资料片的官方美术（随应用打包，见 ui/public/campaigns/）。
 *
 * 这些是 Blizzard 版权素材，仅用于让用户一眼认出战役归属，不可再许可。
 */
const ART: Record<string, string> = {
  wol: "/campaigns/wol.jpg",
  hots: "/campaigns/hots.jpg",
  hotsevolution: "/campaigns/hots.jpg",
  lotv: "/campaigns/lotv.jpg",
  lotvprologue: "/campaigns/lotv-prologue.jpg",
  nova: "/campaigns/nco.jpg",
};

export const BACKDROP = "/backdrop.jpg";

/** 随机壁纸默认值。 */
export const WALLPAPER_RANDOM = "random";
/** 用户导入的自定义壁纸标识。 */
export const WALLPAPER_CUSTOM = "custom";

/** 壁纸池里的一张内置图片。 */
export interface WallpaperOption {
  id: string;
  url: string;
}

/** 内置壁纸池：原背景图与 9 张随机壁纸。 */
export const WALLPAPER_POOL: WallpaperOption[] = [
  { id: "backdrop", url: BACKDROP },
  ...Array.from({ length: 9 }, (_, index) => ({
    id: `wallpaper-${index + 1}`,
    url: `/wallpapers/wallpaper-${index + 1}.jpg`,
  })),
];

/** 壁纸标识 → 图片地址；不在池里返回 null。 */
export function wallpaperUrl(id: string): string | null {
  return WALLPAPER_POOL.find((item) => item.id === id)?.url ?? null;
}

/** 壁纸标识 → 显示名。 */
export function wallpaperLabel(id: string): string {
  if (id === "backdrop") return "默认壁纸";
  const index = /^wallpaper-(\d+)$/.exec(id);
  return index ? `壁纸 ${index[1]}` : id;
}

/** 从内置壁纸池随机选取一张；可通过 exclude 避开当前显示的一张。 */
export function pickRandomWallpaperId(
  exclude?: string,
  random: () => number = Math.random,
): string {
  const candidates = exclude
    ? WALLPAPER_POOL.filter((item) => item.id !== exclude)
    : WALLPAPER_POOL;
  const list = candidates.length > 0 ? candidates : WALLPAPER_POOL;
  const index = Math.min(list.length - 1, Math.max(0, Math.floor(random() * list.length)));
  return list[index].id;
}

/** 弥音立绘（本项目的看板娘）。 */
export const MIYIN = {
  /** 眨眼比心 —— 封面看板娘。 */
  wink: "/miyin/wink.png",
  /** Q 版握拳 —— 小尺寸吉祥物。 */
  chibi: "/miyin/chibi.png",
  /** 特写 —— 关于页立绘。 */
  portrait: "/miyin/portrait.png",
  /** 哭脸 —— 空状态与错误提示。 */
  cry: "/miyin/cry.png",
} as const;

/** 把 CampaignType 归一化成字符串键（Other 变体统一为 other）。 */
export function campaignTypeKey(type: CampaignType): string {
  return typeof type === "string" ? type : "other";
}

/**
 * 没有对应素材时的兜底。
 *
 * 自制战役（custom）没有官方美术 —— 而它的卡片与横幅原来会因此**整块空着**，
 * 只剩 CSS 里那块深色底。兜底到背景图，至少让人看出这是"一个战役"，
 * 而不是"图没加载出来"。
 */
const FALLBACK = BACKDROP;

/** 该资料片对应的官方美术；没有对应素材时兜底到背景图。 */
export function campaignArt(type: CampaignType): string | null {
  return ART[campaignTypeKey(type)] ?? FALLBACK;
}

/** 按槽位标识取官方美术；没有对应素材时兜底到背景图。 */
export function slotArt(slug: string): string | null {
  return ART[slug] ?? FALLBACK;
}

/** 资料片中文名。 */
export function campaignTypeName(type: CampaignType): string {
  switch (campaignTypeKey(type)) {
    case "wol":
      return "自由之翼";
    case "hots":
      return "虫群之心";
    case "hotsevolution":
      return "虫群之心 · 进化";
    case "lotv":
      return "虚空之遗";
    case "lotvprologue":
      return "虚空之遗 · 序章";
    case "nova":
      return "诺娃隐秘行动";
    default:
      return "未标注资料片";
  }
}

/** 人类可读的时间（Unix 秒）。 */
export function formatDate(seconds: number | null): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate());
}

/** 人类可读的体积。 */
export function formatBytes(bytes: number | null): string {
  if (bytes === null || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return (unit === 0 ? value.toFixed(0) : value.toFixed(1)) + " " + units[unit];
}
