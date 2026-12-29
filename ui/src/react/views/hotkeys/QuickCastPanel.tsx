import type { CampaignTab } from "./CampaignTabView";
import { binding, unitLabel, unitScope } from "./campaignBindings";
import { type HotkeyUnit, translateUnitName } from "./data";
import { type Conflict, normalizeCombo, splitCombos } from "./format";
import { FunctionIcon } from "./FunctionIcon";
import { HotkeyArt, StatusMark } from "./HotkeyArt";
import { KeyCaps } from "./KeyCaps";
import { quickCastLine } from "./presets";

/** 快捷施法页：TargetChoose 里的键与使用这些键的命令。 */
export function QuickCastPanel({
  units,
  tab,
  overrides,
  conflicts,
  keys,
  onRemove,
  onClear,
}: {
  units: HotkeyUnit[];
  tab: CampaignTab | null;
  overrides: Record<string, string>;
  conflicts: Conflict[];
  keys: string[];
  onRemove: (key: string) => void;
  onClear: () => void;
}) {
  const commands = [
    ...(tab?.units.flatMap((u) => u.commands.map((c) => ({
      unit: unitScope(u), icon: u.id, name: translateUnitName(unitLabel(u)), group: u.group, command: c.name,
      id: c.button, hotkey: binding(u.id, c, overrides, tab.draft),
    }))) ?? []),
    ...units.flatMap((u) => u.commands.map((c) => ({
      unit: u.id, icon: u.id, name: u.name, group: undefined, command: c.name, id: c.id, hotkey: c.hotkey,
    }))),
  ];
  const line = quickCastLine({ enabled: keys.length > 0, keys });

  return (
    <div className="card quickcast">
      <div className="quickcast__head">
        <h2 className="quickcast__title"><FunctionIcon id="TargetChoose" />快捷施法</h2>
        {keys.length > 0 && (
          <button className="quickcast__clear" type="button" onClick={onClear}>
            全部清除
          </button>
        )}
      </div>

      {keys.length === 0 ? (
        <p className="quickcast__empty">未设置</p>
      ) : (
        <div className="qc-rows">
          {keys.map((key) => {
            const normalized = normalizeCombo(key);
            const items = commands.filter((c) => splitCombos(c.hotkey).some((k) => normalizeCombo(k) === normalized));
            const clashes = conflicts.filter((c) => normalizeCombo(c.hotkey) === normalized);
            return (
              <div className="qc-row" key={key}>
                <KeyCaps combo={key} />
                <span className="qc-row__users">
                  {items.length === 0 && "无对应命令"}
                  {items.map((item) => {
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
                </span>
                <button className="qc-row__remove" type="button" onClick={() => onRemove(key)}>
                  移除
                </button>
              </div>
            );
          })}
        </div>
      )}

      <div className="quickcast__line">
        <code>{line ? "TargetChoose=" + line : "TargetChoose=LeftMouseButton"}</code>
      </div>
    </div>
  );
}
