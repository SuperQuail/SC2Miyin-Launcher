import { useEffect, useRef, type RefObject } from "react";

import { RACES, type RaceTab } from "./data";

/** 种族切换 / 搜索 / 档位状态。 */
export function HotkeysToolbar({
  race,
  keyword,
  edited,
  conflicts,
  showSearch,
  searchRef,
  onRace,
  onKeyword,
}: {
  race: RaceTab;
  keyword: string;
  edited: number;
  conflicts: number | null;
  showSearch: boolean;
  searchRef: RefObject<HTMLInputElement>;
  onRace: (race: RaceTab) => void;
  onKeyword: (value: string) => void;
}) {
  const racesRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const active = racesRef.current?.querySelector('[aria-selected="true"]');
    active?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [race]);

  return (
    <div className="hotkeys__bar card">
      <div ref={racesRef} className="hotkeys__races" role="tablist" aria-label="分类">
        {RACES.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={race === item.id}
            className={"hotkeys__race" + (race === item.id ? " hotkeys__race--on" : "")}
            onClick={() => onRace(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>
      {showSearch ? (
        <input
          ref={searchRef}
          className="hotkeys__search"
          type="search"
          value={keyword}
          placeholder="搜索单位或命令（Ctrl+K）"
          onChange={(event) => onKeyword(event.target.value)}
        />
      ) : (
        <span className="hotkeys__grow" />
      )}
      <div className="hotkeys__meta">
        {edited > 0 && <span className="hotkeys__chip hotkeys__chip--muted">已改 {edited} 键</span>}
        {conflicts !== null && (
          <span
            className={"hotkeys__conflict" + (conflicts ? " hotkeys__conflict--bad" : "")}
            title={race === "parsed" ? "检查全战役各单位同一张命令卡上的已知按键，包括备用键" : undefined}
            aria-live="polite"
          >
            {conflicts ? (race === "parsed" ? "战役冲突 " : "冲突 ") + conflicts
              : race === "parsed" ? "已知按键无冲突" : "无冲突"}
          </span>
        )}
      </div>
    </div>
  );
}
