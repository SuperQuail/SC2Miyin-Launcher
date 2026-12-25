import { navigate } from "./router";

/** 哔哩哔哩站内常用地址与视频链接解析。 */
export const BILIBILI_HOME = "https://www.bilibili.com/";
export const BILIBILI_LOGIN = "https://passport.bilibili.com/login";
export const SC2_SPACE_VIDEO = "https://space.bilibili.com/32724316/video";

export interface BilibiliLoginInfo {
  isLogin: boolean;
  uname: string;
  mid: number;
  face: string;
  error?: string | null;
}

/** 解码内嵌页探回来的登录信息（`encodeURIComponent(JSON)`）。 */
export function parseBilibiliLogin(raw: string | null): BilibiliLoginInfo | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(decodeURIComponent(raw)) as Partial<BilibiliLoginInfo>;
    return {
      isLogin: Boolean(value.isLogin),
      uname: typeof value.uname === "string" ? value.uname : "",
      mid: typeof value.mid === "number" ? value.mid : 0,
      face: typeof value.face === "string" ? value.face : "",
      error: typeof value.error === "string" ? value.error : null,
    };
  } catch {
    return null;
  }
}

/** 把地址栏输入整理成可打开的地址：BV 号、av 号、域名或搜索词。 */
export function normalizeBilibiliInput(input: string): string {
  const trimmed = input.trim();
  if (!trimmed) return BILIBILI_HOME;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  if (/^BV[0-9A-Za-z]{10}$/i.test(trimmed)) return "https://www.bilibili.com/video/" + trimmed + "/";
  if (/^av\d+$/i.test(trimmed)) return "https://www.bilibili.com/video/" + trimmed + "/";
  if (/^(?:[\w-]+\.)+[a-z]{2,}(?::\d+)?(?:\/.*)?$/i.test(trimmed)) return "https://" + trimmed;
  return "https://search.bilibili.com/all?keyword=" + encodeURIComponent(trimmed);
}

/** 从视频地址中取出 BV 号；不是视频页时返回 null。 */
export function bvidFromUrl(url: string): string | null {
  return url.match(/BV[0-9A-Za-z]{10}/)?.[0] ?? null;
}

/** 生成带弹幕的 B 站内嵌播放器地址。 */
export function embeddedPlayerUrl(url: string): string | null {
  const bvid = bvidFromUrl(url);
  if (!bvid) return null;
  let page = 1;
  try {
    const parsed = new URL(url);
    const raw = parsed.searchParams.get("p") ?? parsed.searchParams.get("page");
    if (raw && /^\d+$/.test(raw)) page = Math.max(1, Number(raw));
  } catch {
    // 不是完整地址时按第一 P 处理
  }
  return (
    "https://player.bilibili.com/player.html?bvid=" +
    bvid +
    "&page=" +
    page +
    "&danmaku=1&high_quality=1&autoplay=1"
  );
}

/** 在启动器内的哔哩哔哩页打开链接。 */
export function openBilibiliPage(url: string): void {
  navigate({ view: "bilibili", url });
}
