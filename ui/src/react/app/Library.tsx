import { useEffect, useMemo, useRef, useState } from "react";

import { MIYIN } from "../../api/art";
import { comboOf } from "../../api/webview";
import type { Notify } from "../state/useNotify";
import { Choice } from "../ui/Choice";
import { LibraryDetail } from "./LibraryDetail";
import { LibraryResults } from "./LibraryResults";
import { campaigns, filterSections, groupEntries, searchLibrary, type Entry, type Filter } from "./librarySearch";
import "./library.css";

const modes = filterSections.map(({ name }) => ({ value: name, label: name }));
const categoryIcons = [
  "m12 3 10 5-10 5L2 8zM2 12l10 5 10-5M2 16l10 5 10-5",
  "M12 7l3 4-3 8-3-8z M8 9 1.8 6l1.8 5 4.7 1.5M16 9l6.2-3-1.8 5-4.7 1.5M5.5 14.5l3.2 1.4M18.5 14.5l-3.2 1.4",
  "M12 2c3.4 1.1 5.3 4.3 4.6 7.5C15.8 13 11.9 14 10 12a3 3 0 0 1 2-5M22 10c-1 6-6 9-10 7-4-2-3.8-7-.5-8M16 22c-7.2.8-11-4.2-9.2-9.1M2 15C0 8 6 3 10 4",
  "m12 2 4 10-4 10-4-10zM5.5 8 2 13l6 5M18.5 8l3.5 5-6 5",
  "M12 2v4m0 12v4M2 12h4m12 0h4M20 12a8 8 0 1 1-16 0 8 8 0 1 1 16 0M14 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  "M14.5 4.6A5.4 5.4 0 0 0 12 11L3 19l2 2 9-8a5.2 5.2 0 0 0 7-6l-4.1 3L14 7l3-4z",
  "m12 2 5 3-5 3-5-3zM7 5v6l5 3 5-3V5M12 8v6m-5-3-5 3v5l5 3 5-3v-5m0 6v-6l5-3 5 3v5l-5 3-5-3",
];

function CategoryIcon({ index, size = 19 }: { index: number; size?: number }) {
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.75" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">
    <path d={categoryIcons[index]} />
  </svg>;
}

export function Library({ notify }: { notify: Notify }) {
  const [section, setSection] = useState(filterSections[0]);
  const [scope, select] = useState<Filter>(campaigns[0]);
  const [query, search] = useState("");
  const [chosen, choose] = useState<Entry>();
  const input = useRef<HTMLInputElement>(null);
  const sidebar = useRef<HTMLDivElement>(null);
  const all = useMemo(() => searchLibrary(query), [query]);
  const matches = useMemo(() => all.filter(scope.accepts), [all, scope]);
  const searching = !!query.trim();
  const groups = useMemo(() => groupEntries(matches, !searching), [matches, searching]);
  const current = chosen && matches.includes(chosen) ? chosen : groups[0]?.[1][0];
  const filters = useMemo(() => section.filters.map(filter => ({
    filter, count: all.filter(filter.accepts).length,
  })).filter(row => row.count || section.filters === campaigns), [all, section]);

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

  function changeScope(next: Filter) {
    select(next);
    choose(undefined);
  }

  // 输入时查全库，保留当前筛选方式，方便在搜索结果中按作者或系列继续收窄。
  function update(text: string) {
    search(text);
    if (sidebar.current) sidebar.current.scrollTop = 0;
    changeScope(campaigns[0]);
  }

  function clear() {
    update("");
    input.current?.focus();
  }

  return (
    <div className="atlas">
      <header className="atlas-head">
        <CategoryIcon index={0} size={28} />
        <h1>战役库</h1>
        <small role="status">{searching ? "找到 " : ""}{matches.length} 项</small>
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
                e.currentTarget.closest(".atlas")?.querySelector<HTMLButtonElement>(".atlas-list button")?.focus();
              }
            }} />
          {query ? <button onClick={clear} aria-label="清空搜索">×</button> : <kbd>Ctrl F</kbd>}
        </div>
      </header>
      <div className="atlas-glass">
        <aside aria-label="筛选战役">
          <Choice name="atlas-section" label="筛选方式" options={modes} value={section.name} onChange={name => {
            setSection(filterSections.find(group => group.name === name)!);
            if (sidebar.current) sidebar.current.scrollTop = 0;
            if (scope !== campaigns[0]) changeScope(campaigns[0]);
          }} />
          <div className="atlas-filters" ref={sidebar}>
            {filters.map(({ filter, count }, i) => (
              <button key={filter.label} aria-pressed={scope === filter} disabled={!count && filter !== campaigns[0]}
                onClick={() => changeScope(scope === filter ? campaigns[0] : filter)}>
                {section.filters === campaigns && <CategoryIcon index={i} />}
                <span>{filter.label}</span>
                <small>{count}</small>
              </button>
            ))}
            {!filters.length && <p>未找到匹配的{section.name}</p>}
          </div>
        </aside>
        <section className="atlas-catalog" aria-label="战役列表">
          <div className="atlas-heading">
            <h2>{searching && scope === campaigns[0] ? "搜索结果" : scope.label}</h2>
            {scope !== campaigns[0] &&
              <button onClick={() => changeScope(campaigns[0])} aria-label="清除分类筛选" title="清除分类筛选">×</button>}
          </div>
          <LibraryResults key={scope.label + query} groups={groups} current={current} choose={choose}
            searching={searching} clear={clear} focusSearch={() => input.current?.focus()} />
        </section>
        {current ? <LibraryDetail item={current} notify={notify} /> :
          <article className="atlas-empty"><img src={MIYIN.cry} alt="" />没有匹配的战役</article>}
      </div>
    </div>
  );
}
