import { useEffect, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { useSupportTimer } from "../../lib/supportTimer";
import type { CampaignsHost } from "./host";
import "./support.css";

/** 弥音的星星袖扣与白手套。 */
function ThumbUpIcon() {
  return (
    <svg viewBox="0 0 64 64" aria-hidden="true" fill="none" strokeLinecap="round" strokeLinejoin="round">
      <defs>
        <linearGradient id="glove" x1="0" y1="0" x2=".4" y2="1">
          <stop stopColor="#fff"/><stop offset=".63" stopColor="#fffafd"/><stop offset="1" stopColor="#d5defd"/>
        </linearGradient>
        <linearGradient id="cuff" x1="0" y1="0" x2="1" y2=".8">
          <stop stopColor="#bddfff"/><stop offset=".55" stopColor="#839cf6"/><stop offset="1" stopColor="#8277cf"/>
        </linearGradient>
      </defs>
      <g transform="rotate(-10 31 35)">
        <path fill="url(#glove)" stroke="#505682" strokeWidth="2.4"
          d="M14 29C22 27 26 22 29 14L30 9C31 3 39 4 41 11Q43 17 38 25L50 26C57 27 58 34 53 37C57 40 55 45 51 46C54 50 50 54 47 54C46 59 41 60 34 59Q24 58 14 53Z"/>
        <path fill="#e3e8ff" d="M16 32Q29 28 33 16Q33 28 24 34L23 52Q34 58 46 54Q44 60 33 58L16 52Z"/>
        <path fill="#ffd5e1" d="M33 9Q39 6 40 14Q37 11 33 12Z"/>
        <path stroke="#8285af" strokeWidth="1.9" d="M53 37L44 36Q39 36 40 31M51 46L43 45Q39 44 40 40M47 54L41 53Q37 52 38 49M37 25Q35 28 31 30Q36 32 35 37"/>
        <path stroke="#ffabc3" strokeWidth="2.5" d="M27 39L25 42M31 40L29 43"/>
        <rect x="5" y="27" width="16" height="29" rx="5" fill="url(#cuff)" stroke="#4f588b" strokeWidth="2.5"/>
        <path stroke="#e9f5ff" strokeWidth="2.4" d="M9 33Q9 31 12 31H17M9 50V48"/>
        <path fill="#ff87a4" stroke="#fff4fc" strokeWidth="1.6" d="M13 34L15 38.5L20 39L16.3 42.5L17.4 47.6L13 45L8.6 47.6L9.7 42.5L6 39L11 38.5Z"/>
      </g>
      <path d="M52 4Q53 12 60 13Q53 15 52 22Q50 15 44 13Q51 11 52 4Z" fill="#ff92ab" stroke="#fff1fa" strokeWidth="1.7"/>
    </svg>
  );
}
export function reminder(now: number) {
  const minutes = (Math.floor(now / 60000) + 8 * 60) % 1440;
  return minutes >= 18 * 60 + 1;
}

// 只在内存中短暂复用结果。预取、悬停和点击共享同一次查询，18:01 不沿用之前的投稿。
let cached: { at: number; expires: number; request: Promise<string | null> } | undefined;
function latestVideo() {
  const now = Date.now();
  if (cached && now >= cached.at && now < cached.expires) return cached.request;
  const day = 86400000;
  const untilReminder = day - ((now - (10 * 60 + 1) * 60000) % day);
  const request = api.latestSc2Video().catch(() => null);
  cached = { at: now, expires: now + Math.min(untilReminder, 5 * 60000), request };
  void request.then(url => {
    if (!url && cached?.request === request) {
      cached.expires = Math.min(cached.expires, Date.now() + 10000);
    }
  });
  return request;
}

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
      timer = window.setTimeout(tick, 60000 - now % 60000);
    };
    tick();
    window.addEventListener("focus", tick);
    document.addEventListener("visibilitychange", tick);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", tick);
      document.removeEventListener("visibilitychange", tick);
    };
  }, [enabled]);
  async function visit() {
    setBusy(true);
    try {
      if (!enabled) {
        await api.openUrl(SUBMISSIONS_URL);
        return;
      }
      const url = await latestVideo();
      if (!url) notify("info", "无法获取最新视频，请在 SC2绝迹 的投稿页查看最新发布；离线时需联网后重试。");
      await api.openUrl(url ?? SUBMISSIONS_URL);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setBusy(false);
    }
  }
  return <button type="button" className="support-author" disabled={busy} onClick={visit}
    onPointerEnter={enabled ? () => { void latestVideo(); } : undefined}
    onFocus={enabled ? () => { void latestVideo(); } : undefined}
    aria-label="观看 SC2绝迹 最新投稿" title="在哔哩哔哩观看 SC2绝迹 最新投稿">
    <ThumbUpIcon />{busy ? "查询中…" : enabled && active && <span>观看投稿</span>}
  </button>;
}
