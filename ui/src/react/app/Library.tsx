import { Fragment, useEffect, useMemo, useRef, useState } from "react";

import { MIYIN, slotArt } from "../../api/art";
import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";
import { comboOf } from "../../api/webview";
import { copyText } from "../lib/clipboard";
import type { Notify } from "../state/useNotify";
import { campaigns, categories, filterSections, groupEntries, searchLibrary, type Entry } from "./librarySearch";
import "./library.css";

const artwork = ["", "wol", "hots", "lotv", "nova", "custom", "collection"];
const providers: Record<string, string> = {
  "pan.quark.cn": "夸克网盘",
  "pan.baidu.com": "百度网盘",
  "cloud.189.cn": "天翼云盘",
  "wwawu.lanzouu.com": "蓝奏云",
  "drive.google.com": "Google 云端硬盘",
  "www.curseforge.com": "CurseForge",
};

function Detail({ item, notify }: { item: Entry; notify: Notify }) {
  const { category, series, name, author, description, note, videoUrl, videoTitle, shareUrl, code, extraUrl } = item;
  const art = slotArt(artwork[category]);
  function visit(link: string) {
    void api.openUrl(link).catch(e => notify("error", errorText(e)));
  }

  function copyButton(value: string | undefined, label: string) {
    if (!value) return null;
    return (
      <button className="btn btn-text" aria-label={"复制" + label + "提取码"} onClick={async () => {
        if (await copyText(value)) notify("success", "已复制提取码");
        else notify("error", "无法复制提取码，请检查剪贴板权限");
      }}>复制提取码</button>
    );
  }

  function resource(link: string, label: string | undefined, primary: boolean) {
    const provider = providers[new URL(link).hostname] || "资源分享";
    return (
      <button className={"btn " + (primary ? "btn-primary" : "btn-outline")} title={provider} onClick={() => visit(link)}>
        <svg width="16" height="16" viewBox="0 0 20 20" aria-hidden="true" fill="none"
          stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M10 2v10m-4-4 4 4 4-4M3 12v4a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-4" />
        </svg>
        {label || provider}
      </button>
    );
  }
  return (
    <article className="card" aria-label="战役详情">
      <div className="atlas-cover">
        {art && <img src={art} alt="" />}
        <div>{categories[category]}{series && " · " + series}</div>
        <h2>{name}</h2>
        {author && <div>作者　{author}</div>}
      </div>
      <div className="atlas-info">
        <h3>作品介绍</h3>
        {description.split("\n").map((line, i) => line && <p key={i}>{line}</p>)}
        {note && <p className="atlas-note">{note}</p>}
        <div className="atlas-resource">
          <h3>{videoUrl ? "资源与实况" : "资源分享"}</h3>
          <div className="atlas-links">
            {resource(shareUrl, item.linkLabel, true)}
            {videoUrl && <button className="btn btn-outline" onClick={() => visit(videoUrl)}>
              <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
                <path d="M3 2.5q0-1.4 1.2-.7l9.2 5.5q1.2.7 0 1.4l-9.2 5.5Q3 15 3 13.5Z" fill="currentColor" />
              </svg>
              观看实况
            </button>}
            {copyButton(code, item.linkLabel || name)}
          </div>
          {extraUrl && <div className="atlas-links">
            {resource(extraUrl, item.extraLabel, false)}
            {copyButton(item.extraCode, item.extraLabel || "附加资源")}
            {item.translationUrl && resource(item.translationUrl, "机翻汉化版", false)}
          </div>}
          {item.shareNote && <p>{item.shareNote}</p>}
          {videoTitle && <>
            <p><b>SC2绝迹</b>　{videoTitle.split("²").map((s, i) =>
              <Fragment key={i}>{i > 0 && <sup>2</sup>}{s}</Fragment>)}</p>
            <small>实况供了解玩法，录制版本可能与所选版本不同。</small>
          </>}
        </div>
      </div>
    </article>
  );
}

export function Library({ notify }: { notify: Notify }) {
  const [scope, select] = useState(campaigns[0]);
  const [query, search] = useState("");
  const [chosen, choose] = useState<Entry>();
  const [expanded, expand] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const sidebar = useRef<HTMLElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const all = useMemo(() => searchLibrary(query), [query]);
  const matches = all.filter(scope.accepts);
  const current = chosen && matches.includes(chosen) ? chosen : matches[0];
  const searching = !!query.trim();

  useEffect(() => {
    const focusSearch = (e: KeyboardEvent) => {
      if (comboOf(e) !== "ctrl+f" || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      input.current?.focus();
      input.current?.select();
    };
    window.addEventListener("keydown", focusSearch, true);
    return () => window.removeEventListener("keydown", focusSearch, true);
  }, []);

  function changeScope(next: typeof scope) {
    select(next);
    choose(undefined);
    expand("");
    if (results.current) results.current.scrollTop = 0;
  }

  // 输入时始终查全库。用户还可以保留搜索词，点左侧分类缩小范围。
  function update(text: string) {
    search(text);
    if (sidebar.current) sidebar.current.scrollTop = 0;
    changeScope(campaigns[0]);
  }

  function clear() {
    update("");
    input.current?.focus();
  }

  function row(item: Entry) {
    const hint = [categories[item.category], item.author].filter(Boolean).join(" · ");
    return (
      <button key={item.id} aria-pressed={item === current} onClick={() => choose(item)}>
        <span>{item.name}{searching && <small>{hint}</small>}</span>
      </button>
    );
  }

  return (
    <div className="atlas">
      <aside ref={sidebar} className="card" aria-label="筛选战役">
        {filterSections.map(({ name, filters }) => (
          <div key={name}>
            <h3>{name}</h3>
            {filters.map(filter => {
              const count = all.filter(filter.accepts).length;
              if (!count && filter !== campaigns[0]) return null;
              return (
                <button key={filter.label} aria-pressed={scope === filter} onClick={() => changeScope(filter)}>
                  <span>{filter.label}</span><small>{count}</small>
                </button>
              );
            })}
          </div>
        ))}
      </aside>
      <section className="card" aria-label="战役列表">
        <header>
          <h2>战役库 <small role="status">{searching ? "找到 " : ""}{matches.length} 项</small></h2>
          <div className="atlas-search">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"
              strokeLinecap="round" aria-hidden="true"><circle cx="10.5" cy="10.5" r="7"/><path d="m16 16 5 5"/></svg>
            <input ref={input} type="search" placeholder="搜索名称、作者、玩法或版本" aria-label="搜索战役" value={query}
              onInput={e => update(e.currentTarget.value)}
              onKeyDown={e => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Escape") clear();
                if (e.key === "ArrowDown" || e.key === "Enter") {
                  e.preventDefault();
                  results.current?.querySelector("button")?.focus();
                }
              }} />
            {query ? <button onClick={clear} aria-label="清空搜索">×</button> : <kbd>Ctrl F</kbd>}
          </div>
        </header>
        <div className="atlas-list" ref={results} onKeyDown={e => {
          if (!["ArrowDown", "ArrowUp"].includes(e.key)) return;
          e.preventDefault();
          const buttons = [...e.currentTarget.querySelectorAll("button")];
          const next = buttons.indexOf(e.target as HTMLButtonElement) + (e.key === "ArrowDown" ? 1 : -1);
          if (next < 0) input.current?.focus();
          else buttons[next]?.focus();
        }}>
          {!current && <div className="atlas-empty">
            <b>没有找到匹配的战役</b>
            <p>可尝试「肉鸽」「Kit」或「虫心 真实比例」。</p>
            <button className="btn btn-outline" onClick={clear}>清空搜索</button>
          </div>}
          {searching ? matches.map(row) : groupEntries(matches).map(([name, items]) => {
            if (items.length === 1) return row(items[0]);
            const open = expanded === name;
            const active = items.includes(current);
            return (
              <div key={name}>
                <button aria-current={active} aria-expanded={open} onClick={() => {
                  expand(open ? "" : name);
                  if (!active) choose(items[0]);
                }}>
                  <span>{name}及其改版</span>
                  <small>{items.length} 版 <span aria-hidden="true">{open ? "⌃" : "⌄"}</span></small>
                </button>
                {open && <div className="versions">{items.map(row)}</div>}
              </div>
            );
          })}
        </div>
      </section>
      {current ? <Detail item={current} key={current.id} notify={notify} /> :
        <article className="card atlas-empty"><img src={MIYIN.cry} alt="" />选中战役后可查看玩法和来源</article>}
    </div>
  );
}
