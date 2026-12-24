import { useLayoutEffect, useRef, useState } from "react";

import { authorsOf, categories, type Entry } from "./librarySearch";

const editionLabels: Record<number, string> = {
  87: "2.1 难度下降", 156: "1.0 中文版 V0.1",
  92: "原版", 93: "二次重制版 1.45",
  170: "军械库版 1.2", 171: "轻享版 1.6", 25: "皇家兵工厂",
  42: "1.004 基础版", 193: "1.004 翻译补全",
  90: "2.1.1 新版", 194: "1.8 翻译补全",
  5: "Hags50 版", 51: "原版", 52: "黑障",
  189: "疯狂星期四 V4", 198: "联动更新 1.115", 199: "进阶版 0.657",
  5004: "1.9 正式版", 5006: "1.8 挑战版", 5005: "1.8 高血量版",
  109: "炮塔之遗 0.13RB5", 110: "地堡之遗", 4668: "炮塔之遗 0.13RB7",
};

function edition(item: Entry) {
  const { name, family } = item;
  const suffix = name.startsWith(family) ? name.slice(family.length).replace(/^[ ·：]+/, "").replace(/^（(.+)）$/, "$1") : "";
  return editionLabels[item.id] ?? (suffix.length > 2 ? suffix : name);
}

type Props = {
  groups: [string, Entry[]][];
  current: Entry | undefined;
  choose: (entry: Entry) => void;
  searching: boolean;
  clear: () => void;
  focusSearch: () => void;
};

export function LibraryResults({ groups, current, choose, searching, clear, focusSearch }: Props) {
  const [folded, fold] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const activeGroup = groups.find(([, items]) => current && items.includes(current));
  const expanded = !folded && activeGroup && activeGroup[1].length > 1 ? activeGroup[0] : "";

  // 在列表底部展开时露出子项。选择同组的其它版本不应改变滚动位置。
  useLayoutEffect(() => {
    const container = list.current;
    const group = container?.querySelector<HTMLElement>(".atlas-group.is-open");
    if (!group || !container) return;
    group.scrollIntoView?.({ block: group.clientHeight > container.clientHeight ? "start" : "nearest" });
  }, [expanded]);

  return (
    <div className="atlas-list" ref={list} onKeyDown={e => {
      if (!["ArrowDown", "ArrowUp"].includes(e.key)) return;
      e.preventDefault();
      const buttons = [...e.currentTarget.querySelectorAll("button")];
      const next = buttons.indexOf(e.target as HTMLButtonElement) + (e.key === "ArrowDown" ? 1 : -1);
      if (next < 0) focusSearch();
      else buttons[next]?.focus();
    }}>
      {!current && <div className="atlas-empty">
        <b>没有找到匹配的战役</b>
        <button className="btn btn-outline" onClick={clear}>清空搜索</button>
      </div>}
      {groups.map(([name, items]) => {
        const active = activeGroup?.[0] === name;
        const item = active && current ? current : items[0];
        const multiple = items.length > 1;
        const open = expanded === name;
        const hint = [categories[item.category], item.author].filter(Boolean).join(" · ");
        return (
          <div key={name} className={"atlas-group" + (open ? " is-open" : "")}>
            <button className="atlas-row" aria-pressed={active} aria-expanded={multiple ? open : undefined}
              onClick={() => {
                choose(item);
                fold(open);
              }}>
              <span>
                {multiple ? name : item.name}
                {multiple && active && !open && <small>{edition(item)}</small>}
                {!multiple && searching && <small>{hint}</small>}
              </span>
              {multiple && <small>{items.length} 版 <svg width="14" height="14" viewBox="0 0 16 16"
                fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
                <path d="m5 3 5 5-5 5" />
              </svg></small>}
            </button>
            {open && (
              <div className="atlas-versions" role="group" aria-label={name + "版本"}>
                {items.map(version => (
                  <button key={version.id} title={version.name} aria-pressed={current === version} onClick={() => choose(version)}>
                    <span>{edition(version)}{version.author && <small>{authorsOf(version).join("、")}</small>}</span>
                    <span className="atlas-check" aria-hidden="true" />
                  </button>
                ))}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
