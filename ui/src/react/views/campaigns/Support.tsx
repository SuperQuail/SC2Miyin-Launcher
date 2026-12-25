import { useEffect, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { openBilibiliPage } from "../../lib/bilibili";
import { useSupportTimer } from "../../lib/supportTimer";
import type { CampaignsHost } from "./host";
import "./support.css";

/** 项目图标库没有点赞图标；这里用 Material 的 thumb_up 路径。 */
function ThumbUpIcon() {
  return (
    <svg className="h-4 w-4" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M1 21h4V9H1v12zm22-11c0-1.1-.9-2-2-2h-6.31l.95-4.57.03-.32c0-.41-.17-.79-.44-1.06L14.17 1 7.59 7.59C7.22 7.95 7 8.45 7 9v10c0 1.1.9 2 2 2h9c.83 0 1.54-.5 1.84-1.22l3.02-7.05c.09-.23.14-.47.14-.73v-2z" />
    </svg>
  );
}

const minute = 60_000;
const day = 1440 * minute;
const startOffset = ((18 - 8) * 60 + 1) * minute; // 北京时间 18:01，即 UTC 10:01。
const clickedKey = "miyin.support.clickedCycle";
let clickedInSession: number | undefined;

// 同一轮跨过午夜，按最近一次 18:01 的时间戳识别，不受系统时区影响。
function cycleStart(now: number) {
  return Math.floor((now - startOffset) / day) * day + startOffset;
}

export function reminder(now: number) {
  const start = cycleStart(now);
  if (now >= start + day - minute || start === clickedInSession) return false;
  try {
    return localStorage.getItem(clickedKey) !== String(start);
  } catch {
    return true;
  }
}

function rememberClick(now: number) {
  if (!reminder(now)) return;
  const start = cycleStart(now);
  try {
    localStorage.setItem(clickedKey, String(start));
  } catch {
    // 本地存储不可用时，切换战役页仍记住本轮点击。
    clickedInSession = start;
  }
}

// 只在内存中短暂复用结果。预取、悬停和点击共享同一次查询，18:01 不沿用之前的投稿。
let cached: { at: number; expires: number; request: Promise<string | null> } | undefined;
function latestVideo() {
  const now = Date.now();
  if (cached && now >= cached.at && now < cached.expires) return cached.request;
  const request = api.latestSc2Video().catch(() => null);
  cached = { at: now, expires: Math.min(cycleStart(now) + day, now + 5 * minute), request };
  void request.then(url => {
    if (!url && cached?.request === request) {
      cached.expires = Math.min(cached.expires, Date.now() + 10000);
    }
  });
  return request;
}

const NEOBOT_URL = "https://github.com/SuperQuail/NeoBot/";
const SUBMISSIONS_URL = "https://space.bilibili.com/32724316/video";

export function Support({ notify }: Pick<CampaignsHost, "notify">) {
  const [enabled] = useSupportTimer();
  const [active, setActive] = useState(() => enabled && reminder(Date.now()));
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!enabled) {
      setActive(false);
      return;
    }
    let timer: number;
    const tick = () => {
      window.clearTimeout(timer);
      const now = Date.now();
      setActive(reminder(now));
      if (!document.hidden) void latestVideo();
      timer = window.setTimeout(tick, minute - now % minute);
    };
    const syncClick = (event: StorageEvent) => {
      if (event.key === clickedKey) setActive(reminder(Date.now()));
    };
    tick();
    window.addEventListener("focus", tick);
    window.addEventListener("storage", syncClick);
    document.addEventListener("visibilitychange", tick);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", tick);
      window.removeEventListener("storage", syncClick);
      document.removeEventListener("visibilitychange", tick);
    };
  }, [enabled]);
  async function visit() {
    setBusy(true);
    try {
      if (!enabled) {
        openBilibiliPage(SUBMISSIONS_URL);
        return;
      }
      rememberClick(Date.now());
      setActive(false);
      const url = await latestVideo();
      if (!url) notify("info", "无法获取最新视频，请在 SC2绝迹 的投稿页查看最新发布；离线时需联网后重试。");
      openBilibiliPage(url ?? SUBMISSIONS_URL);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setBusy(false);
    }
  }

  async function visitMini() {
    setBusy(true);
    try {
      const url = await latestVideo();
      if (!url) {
        notify("info", "无法获取最新视频，请稍后重试。");
        return;
      }
      rememberClick(Date.now());
      setActive(false);
      await api.openBilibiliMini(url, "SC2绝迹最新视频");
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="support-links">
      <button
        className="support-author"
        type="button"
        title="在 GitHub 上为 NeoBot 加星标"
        onClick={() => {
          void api.openUrl(NEOBOT_URL).catch((error) => notify("error", errorText(error)));
        }}
      >
        <ThumbUpIcon />
        添加星标支持作者
      </button>
      <button
        className="support-latest"
        type="button"
        disabled={busy}
        onClick={() => void visit()}
        onPointerEnter={enabled ? () => { void latestVideo(); } : undefined}
        onFocus={enabled ? () => { void latestVideo(); } : undefined}
        aria-label="观看 SC2绝迹 最新视频"
        title="在哔哩哔哩观看 SC2绝迹 最新视频"
      >
        {busy ? "查询中…" : (
          <>
            <span>SC2绝迹最新视频</span>
            {enabled && active && <span className="support-latest__hint">点它</span>}
          </>
        )}
      </button>
      <button
        className="support-mini"
        type="button"
        disabled={busy}
        title="用带弹幕的小窗播放 SC2绝迹 最新视频"
        onClick={() => void visitMini()}
      >
        小窗播放
      </button>
    </div>
  );
}
