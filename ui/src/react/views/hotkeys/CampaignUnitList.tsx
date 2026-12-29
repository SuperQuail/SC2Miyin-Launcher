import { useCallback, useLayoutEffect, useRef } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { CampaignUnit } from "../../../api/types";
import { unitLabel, unitScope } from "./campaignBindings";
import { translateUnitName } from "./data";
import { UnitLabel } from "./HotkeyArt";

/** 多关卡战役可能出现上千张不同的命令卡。只挂载视窗附近的头像和状态标记。 */
export function CampaignUnitList({ units, scope, marked, visible, onSelect }: {
  units: CampaignUnit[];
  scope: string;
  marked: ReadonlySet<string>;
  visible: boolean;
  onSelect: (scope: string) => void;
}) {
  const scroll = useRef<HTMLDivElement>(null);
  const virtual = units.length > 40;
  const getItemKey = useCallback((index: number) => unitScope(units[index]), [units]);
  const list = useVirtualizer({
    enabled: virtual, count: units.length, getScrollElement: () => scroll.current, getItemKey,
    // 28px 头像加上下内边距和边框，行间距与原单位列表一致。
    estimateSize: () => 38, gap: 4, overscan: 5, initialRect: { width: 220, height: 340 },
  });

  // 冲突定位或筛选后，目标可能尚未挂载。先滚到它，再由命令卡接收焦点。
  useLayoutEffect(() => {
    if (!visible) return;
    const index = units.findIndex((u) => unitScope(u) === scope);
    if (virtual && index !== -1) list.scrollToIndex(index, { align: "auto" });
    else if (scroll.current && index <= 0) scroll.current.scrollTop = 0;
  }, [units, scope, visible, list, virtual]);

  function button(item: CampaignUnit, offset?: number) {
    const id = unitScope(item);
    const active = id === scope;
    return (
      <button key={id} type="button" title={item.maps?.join("、") || item.name}
        style={offset === undefined ? undefined : { position: "absolute", top: offset, left: 0, width: "100%" }}
        className={"ct__unit" + (active ? " ct__unit--on" : "")}
        aria-pressed={active} data-conflict={marked.has(id)} onClick={() => onSelect(id)}>
        <UnitLabel name={translateUnitName(unitLabel(item))} id={item.id} group={item.group}
          count={item.commands.length} conflict={marked.has(id)} />
      </button>
    );
  }

  return (
    <div ref={scroll} className="ct__units">
      {!units.length ? <p className="ct__empty">无匹配单位</p>
        : virtual ? (
          <div style={{ position: "relative", flexShrink: 0, height: list.getTotalSize() }}>
            {list.getVirtualItems().map(({ index, start }) => button(units[index], start))}
          </div>
        ) : units.map((item) => button(item))}
    </div>
  );
}
