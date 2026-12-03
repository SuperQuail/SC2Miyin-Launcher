import type { HotkeyUnit } from "./data";
import { splitCombos } from "./format";
import { KeyCaps } from "./KeyCaps";
import { quickCastLine } from "./presets";

/** 快捷施法页：TargetChoose 里的键与使用这些键的命令。 */
export function QuickCastPanel({
  units,
  keys,
  onRemove,
  onClear,
}: {
  units: HotkeyUnit[];
  keys: string[];
  onRemove: (key: string) => void;
  onClear: () => void;
}) {
  const commands = units.flatMap((unit) =>
    unit.commands.map((command) => ({ unit: unit.name, command })),
  );
  const users = (key: string): string[] =>
    commands
      .filter((item) => splitCombos(item.command.hotkey).includes(key))
      .map((item) => item.command.name + "（" + item.unit + "）");
  const line = quickCastLine({ enabled: keys.length > 0, keys });

  return (
    <div className="card quickcast">
      <div className="quickcast__head">
        <h2 className="quickcast__title">快捷施法</h2>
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
            const names = users(key);
            return (
              <div className="qc-row" key={key}>
                <KeyCaps combo={key} />
                <span className="qc-row__users">
                  {names.length ? names.join(" · ") : "无单键命令"}
                </span>
                <button className="qc-row__remove" type="button" onClick={() => onRemove(key)}>
                  取消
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
