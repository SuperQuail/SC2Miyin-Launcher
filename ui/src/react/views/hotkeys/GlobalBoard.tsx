import type { GlobalCommand } from "./data";
import { glyphFor } from "./commandArt";
import { primaryCombo, splitCombos } from "./format";

/** 右侧全局热键卡：与单位命令卡同一套 5 x 3 技能块。 */
export function GlobalBoard({
  commands,
  selectedId,
  conflictIds,
  onSelect,
}: {
  commands: GlobalCommand[];
  selectedId: string | null;
  conflictIds: Set<string>;
  onSelect: (id: string) => void;
}) {
  const cells = Array.from({ length: Math.max(15, commands.length) }, (_, index) => commands[index] ?? null);
  return (
    <section className="ct__card">
      <header className="ct__card-head">
        <span className="ct__unit-badge">G</span>
        <div className="ct__card-title">
          <h3>全局热键</h3>
          <span>{commands.length} 条 · 编队、镜头、菜单</span>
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
              title={command.name}
              onClick={() => onSelect(command.id)}
            >
              <span className="ct__cell-key">{primaryCombo(command.hotkey) || "—"}</span>
              <span className="ct__cell-glyph">{glyphFor(command.name)}</span>
              <span className="ct__cell-name">{command.name}</span>
              {splitCombos(command.hotkey).length > 1 && (
                <span className="ct__cell-more">+{splitCombos(command.hotkey).length - 1}</span>
              )}
              {conflictIds.has(command.id) && (
                <span className="ct__cell-flag" title="与另一条全局热键使用同一按键">!</span>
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
