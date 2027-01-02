import { useMemo, useState } from "react";

import { Button, Disclosure, Field } from "../../ui";
import type { CampaignTab } from "./CampaignTabView";
import { binding, unitLabel, unitScope } from "./campaignBindings";
import { type HotkeyUnit, translateUnitName } from "./data";
import { type Conflict, normalizeCombo, splitCombos } from "./format";
import { FunctionIcon } from "./FunctionIcon";
import { HotkeyArt, StatusMark } from "./HotkeyArt";
import { KeyCaps } from "./KeyCaps";
import { quickCastLine } from "./presets";
import { Recorder } from "./Recorder";
import type { useKeyCapture } from "./useKeyCapture";
import "./campaign-tools.css";

type Source = {
  units: HotkeyUnit[];
  tab: CampaignTab | null;
  overrides: Record<string, string>;
  conflicts: Conflict[];
};

const PAGE_SIZE = 30;

function QuickCastGroup({ combo, units, tab, overrides, conflicts, disabled }: Source & {
  combo: string;
  disabled: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [page, setPage] = useState(0);
  const key = normalizeCombo(combo);
  const clashes = conflicts.filter((c) => normalizeCombo(c.hotkey) === key);

  // 大型战役一个键可对应上万条命令。展开时才查找，翻页、搜索和录制不重复扫描。
  const items = useMemo(() => {
    if (!open) return [];
    const matches = (value: string) => splitCombos(value).some((k) => normalizeCombo(k) === key);
    const campaign = tab?.units.flatMap((u) => u.commands
      .filter((c) => matches(binding(u.id, c, overrides, tab.draft)))
      .map((c) => ({
        unit: unitScope(u), icon: u.id, name: translateUnitName(unitLabel(u)), group: u.group,
        command: c.name, id: c.button,
      }))) ?? [];
    return [...campaign, ...units.flatMap((u) => u.commands.filter((c) => matches(c.hotkey)).map((c) => ({
      unit: u.id, icon: u.id, name: u.name, group: undefined, command: c.name, id: c.id,
    })))];
  }, [open, key, tab, units, overrides]);

  const needle = items.length > PAGE_SIZE ? query.trim().toLowerCase() : "";
  const rows = needle ? items.filter((item) => [item.name, item.icon, item.command, item.id]
    .some((text) => text.toLowerCase().includes(needle))) : items;
  const last = Math.max(0, Math.ceil(rows.length / PAGE_SIZE) - 1);
  const current = Math.min(page, last);

  return (
    <Disclosure onToggle={setOpen} title={<>
      <KeyCaps combo={combo} />
      <span className="qc-row__hint">单位与技能</span>
      {!!clashes.length && <StatusMark conflict />}
    </>}>
      {open && <>
        {items.length > PAGE_SIZE && (
          <Field>
            <input type="search" aria-label={combo + " 搜索单位或技能"} placeholder="搜索单位或技能"
              disabled={disabled} value={query} onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
          </Field>
        )}
        <div className="qc-row__users">
          {!rows.length && (needle ? "没有匹配项" : "无对应命令")}
          {rows.slice(current * PAGE_SIZE, (current + 1) * PAGE_SIZE).map((item) => {
            const conflict = clashes.some((c) =>
              (c.scope === item.unit && c.a.id === item.id) ||
              (!c.b.global && (c.otherScope ?? c.scope) === item.unit && c.b.id === item.id));
            return <span className="qc-entry" key={JSON.stringify([item.group, item.unit, item.id])}
              data-conflict={conflict} title={[item.group, item.name, item.command].filter(Boolean).join(" · ")}>
              <HotkeyArt kind="unit" id={item.icon} group={item.group} />
              <span>{item.name}</span>
              <HotkeyArt kind="button" id={item.id} group={item.group} />
              <span>{item.command}</span>
              <StatusMark conflict={conflict} />
            </span>;
          })}
        </div>
        {last > 0 && (
          <div className="ct-plan__pages">
            <Button disabled={!current} onClick={() => setPage(current - 1)}>上一页</Button>
            <span>{current + 1} / {last + 1} · 共 {rows.length} 条</span>
            <Button disabled={current === last} onClick={() => setPage(current + 1)}>下一页</Button>
          </div>
        )}
      </>}
    </Disclosure>
  );
}

/** 快捷施法页：TargetChoose 里的键与使用这些键的命令。 */
export function QuickCastPanel({
  keys, disabled, capture, onRemove, onClear, ...source
}: Source & {
  keys: string[];
  disabled: boolean;
  capture: ReturnType<typeof useKeyCapture>;
  onRemove: (key: string) => void;
  onClear: () => void;
}) {
  const line = quickCastLine({ enabled: keys.length > 0, keys });
  const busy = disabled || capture.isRecording;
  return (
    <div className="card quickcast">
      <div className="quickcast__head">
        <h2 className="quickcast__title"><FunctionIcon id="TargetChoose" />快捷施法</h2>
        {keys.length > 0 && (
          <button className="quickcast__clear" type="button" disabled={busy} onClick={onClear}>
            全部清除
          </button>
        )}
      </div>

      {keys.length === 0 ? (
        <p className="quickcast__empty">未设置</p>
      ) : (
        <div className="qc-rows">
          {keys.map((key) => (
            <div className="qc-row" key={key}>
              <QuickCastGroup {...source} combo={key} disabled={busy} />
              <button className="qc-row__remove" type="button" disabled={busy}
                aria-label={"移除 " + key} onClick={() => onRemove(key)}>
                移除
              </button>
            </div>
          ))}
        </div>
      )}

      <div className="quickcast__line">
        <code>{line ? "TargetChoose=" + line : "TargetChoose=LeftMouseButton"}</code>
        {capture.isRecording ? (
          <Recorder live={capture.live} onCancel={capture.cancel} />
        ) : (
          <Button variant="outline" disabled={disabled} onClick={capture.begin}>添加按键</Button>
        )}
      </div>
    </div>
  );
}
