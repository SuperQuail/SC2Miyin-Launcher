import { Fragment } from "react";

import { BACKDROP, campaignArt } from "../../api/art";
import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";
import { bvidFromUrl, openBilibiliPage } from "../lib/bilibili";
import { copyText } from "../lib/clipboard";
import type { Notify } from "../state/useNotify";
import { Button } from "../ui/Button";
import { categories, type Entry } from "./librarySearch";
import "./library.css";

const providers: Record<string, string> = {
  "pan.quark.cn": "夸克网盘",
  "pan.baidu.com": "百度网盘",
  "cloud.189.cn": "天翼云盘",
  "wwawu.lanzouu.com": "蓝奏云",
  "drive.google.com": "Google 云端硬盘",
  "www.curseforge.com": "CurseForge",
};

function provider(link: string) {
  return providers[new URL(link).hostname] || "资源分享";
}

// 四个官方战役分类使用与改版页面相同的美术，其余分类使用默认背景图。
const categoryArt: (string | null)[] = [
  BACKDROP,
  campaignArt("wol"),
  campaignArt("hots"),
  campaignArt("lotv"),
  campaignArt("nova"),
  BACKDROP,
  BACKDROP,
];

export function LibraryDetail({ item, notify }: { item: Entry; notify: Notify }) {
  const { category, series, name, author, description, note, videoUrl, videoTitle, shareUrl, code, extraUrl, translationUrl } = item;
  const art = categoryArt[category] ?? BACKDROP;
  function visit(link: string) {
    void api.openUrl(link).catch(e => notify("error", errorText(e)));
  }

  function download(link: string, label: string, value?: string, primary = false) {
    const variant = primary ? "primary" : "outline";
    const action = (
      <Button variant={variant} title={provider(link)} onClick={() => visit(link)}>
        {primary && <svg width="17" height="17" viewBox="0 0 20 20" aria-hidden="true" fill="none"
          stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M10 2v10m-4-4 4 4 4-4M3 12v4a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-4" />
        </svg>}
        {primary && !/^(?:下载|打开|获取|作者发布页)/.test(label) ? "下载 " + label : label}
      </Button>
    );
    if (!value) return action;
    const copyLabel = "复制" + (primary ? item.linkLabel || name : label) + "提取码";
    return (
      <div className="atlas-download" role="group" aria-label={label}>
        {action}
        <button type="button" className={"btn btn-" + variant + " atlas-copy"} title={copyLabel} aria-label={copyLabel}
          onClick={async () => {
            if (await copyText(value)) notify("success", "已复制提取码");
            else notify("error", "无法复制提取码，请检查剪贴板权限");
          }}>
          <svg width="16" height="16" viewBox="0 0 20 20" aria-hidden="true" fill="none"
            stroke="currentColor" strokeWidth="1.7" strokeLinecap="round">
            <rect x="7" y="7" width="10" height="11" rx="2" />
            <path d="M4 13h-.5A1.5 1.5 0 0 1 2 11.5v-8A1.5 1.5 0 0 1 3.5 2H11a2 2 0 0 1 2 2" />
          </svg>
        </button>
      </div>
    );
  }

  return (
    <article key={item.id} className="atlas-detail" aria-label="战役详情">
      <div className="atlas-story">
        <div className="atlas-cover">
          <div className="atlas-art" aria-hidden="true" style={{ backgroundImage: "url(" + art + ")" }} />
          <div>{categories[category]}{series && " · " + series}</div>
          <h2>{name}</h2>
          {author && <div>{author}</div>}
        </div>
        <section className="atlas-info">
          <h3>战役详情</h3>
          {description.split("\n").map((line, i) => line && <p key={i}>{line}</p>)}
          {note && <p className="atlas-note">{note}</p>}
        </section>
      </div>
      <footer className="atlas-resource">
        <div className="atlas-links">
          {download(shareUrl, item.linkLabel || "下载资源", code, true)}
          {extraUrl && download(extraUrl, item.extraLabel || "附加资源", item.extraCode)}
          {translationUrl && download(translationUrl, "机翻汉化版")}
          {videoUrl && <Button variant="outline" title={videoTitle} onClick={() => openBilibiliPage(videoUrl)}>
            <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M3 2.5q0-1.4 1.2-.7l9.2 5.5q1.2.7 0 1.4l-9.2 5.5Q3 15 3 13.5Z" fill="currentColor" />
            </svg>
            观看实况
          </Button>}
          {videoUrl && bvidFromUrl(videoUrl) && (
            <Button
              variant="outline"
              title="用带弹幕的小窗播放实况"
              onClick={() => {
                void api.openBilibiliMini(videoUrl, videoTitle || name).catch((error) =>
                  notify("error", errorText(error)),
                );
              }}
            >
              <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.4">
                <rect x="2.5" y="4" width="8" height="6.5" rx="1.2" />
                <path d="M10.5 6.5l3-1.8v5.1l-3-1.8z" />
              </svg>
              小窗播放
            </Button>
          )}
        </div>
        {item.shareNote && <p>{item.shareNote}</p>}
        {videoTitle && <p title="实况供了解玩法，录制版本可能与所选版本不同。">
          <b>SC2绝迹</b>　{videoTitle.split("²").map((s, i) =>
            <Fragment key={i}>{i > 0 && <sup>2</sup>}{s}</Fragment>)}
        </p>}
      </footer>
    </article>
  );
}
