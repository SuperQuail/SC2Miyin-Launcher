import type { GlobalCommand } from "./data";
import { FunctionIcon } from "./FunctionIcon";
import { primaryCombo, splitCombos } from "./format";

/** 右侧全局热键卡：与单位命令卡同一套 5 x 3 技能块。 */
export function GlobalBoard({
  commands,
  group,
  selectedId,
  conflictIds,
  onSelect,
  onEdit,
}: {
  commands: GlobalCommand[];
  group: string;
  selectedId: string | null;
  conflictIds: Set<string>;
  onSelect: (id: string) => void;
  onEdit: (id: string) => void;
}) {
  const cells = Array.from({ length: Math.max(15, commands.length) }, (_, index) => commands[index] ?? null);
  return (
    <section className="ct__card ct__card--global">
      <header className="ct__card-head">
        <span className="ct__unit-badge"><FunctionIcon id={commands[0]?.id ?? ""} /></span>
        <div className="ct__card-title">
          <h3>{group}</h3>
          <span>{commands.length} 条 · 全局热键</span>
        </div>
      </header>
      <div className="ct__grid">
        {cells.map((command, index) =>
          command ? (
            <button
              key={command.id}
              type="button"
              className={
                "ct__cell" +
                (command.id === selectedId ? " ct__cell--on" : "") +
                (conflictIds.has(command.id) ? " ct__cell--conflict" : "")
              }
              title={command.name + " · " + command.id + " · " + (command.hotkey || "未绑定")}
              aria-pressed={command.id === selectedId}
              onClick={() => onSelect(command.id)}
              onDoubleClick={() => onEdit(command.id)}
            >
              <span className="ct__cell-key">{primaryCombo(command.hotkey) || "—"}</span>
              <span className="hk-art"><FunctionIcon id={command.id} /></span>
              <span className="ct__cell-name">{command.name}</span>
              {splitCombos(command.hotkey).length > 1 && (
                <span className="ct__cell-more">+{splitCombos(command.hotkey).length - 1}</span>
              )}
              {conflictIds.has(command.id) && (
                <span className="ct__cell-flag" title="按键冲突">!</span>
              )}
            </button>
          ) : (
            <div key={"empty-" + index} className="ct__cell ct__cell--empty" aria-hidden="true" />
          ),
        )}
      </div>
    </section>
  );
}
