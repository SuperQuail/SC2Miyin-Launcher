import type { HotkeyCard, HotkeyUnit } from "./data";
import { glyphFor, iconForKind } from "./commandArt";
import { primaryCombo, splitCombos } from "./format";
import "./command-board.css";

/** 右侧命令卡：按单位的命令卡分组显示 5 x 3 技能块。 */
export function CommandCard({
  unit,
  selectedId,
  conflictIds,
  onSelect,
}: {
  unit: HotkeyUnit;
  selectedId: string | null;
  conflictIds: Set<string>;
  onSelect: (id: string) => void;
}) {
  const cards: HotkeyCard[] =
    unit.cards && unit.cards.length > 0
      ? unit.cards
      : [{ name: "命令", commands: unit.commands }];
  const activeIndex = Math.max(
    0,
    cards.findIndex((card) => card.commands.some((command) => command.id === selectedId)),
  );
  const active = cards[activeIndex];
  const slots = Array.from(
    { length: 15 },
    (_, slot) => active.commands.find((command) => command.slot === slot) ?? null,
  );

  return (
    <section className="ct__card">
      <header className="ct__card-head">
        <span className="ct__unit-badge">{glyphFor(unit.name)}</span>
        <div className="ct__card-title">
          <h3>{unit.name}</h3>
          <span>
            {unit.role} · {cards.length} 张命令卡 · {unit.commands.length} 个命令
          </span>
        </div>
      </header>

      {cards.length > 1 && (
        <div className="ct__cards" role="tablist" aria-label="命令卡">
          {cards.map((card, index) => (
            <button
              key={card.name}
              type="button"
              role="tab"
              aria-selected={index === activeIndex}
              className={"ct__cards-tab" + (index === activeIndex ? " ct__cards-tab--on" : "")}
              onClick={() => onSelect(card.commands[0]?.id ?? "")}
            >
              {card.name}
            </button>
          ))}
        </div>
      )}

      <div className="ct__grid">
        {slots.map((command, slot) =>
          command ? (
            <button
              key={slot}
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
              {iconForKind(command.kind) ? (
                <img className="ct__cell-icon" src={iconForKind(command.kind) ?? undefined} alt="" />
              ) : (
                <span className="ct__cell-glyph">{glyphFor(command.name)}</span>
              )}
              <span className="ct__cell-name">{command.name}</span>
              {splitCombos(command.hotkey).length > 1 && (
                <span className="ct__cell-more">+{splitCombos(command.hotkey).length - 1}</span>
              )}
              {conflictIds.has(command.id) && (
                <span className="ct__cell-flag" title="同一张命令卡里的重复键">!</span>
              )}
            </button>
          ) : (
            <div key={slot} className="ct__cell ct__cell--empty" aria-hidden="true" />
          ),
        )}
      </div>
    </section>
  );
}
