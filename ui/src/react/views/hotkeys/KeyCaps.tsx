import { splitCombos } from "./format";

/** 一条命令的键位：多个组合用 "/" 分隔。 */
export function KeyCaps({ combo, compact = false }: { combo: string; compact?: boolean }) {
  const combos = splitCombos(combo);
  if (combos.length === 0) return <span className="hk-unbound">未绑定</span>;
  return (
    <span className={"hk-keys" + (compact ? " hk-keys--compact" : "")}>
      {combos.map((item, comboIndex) => (
        <span className="hk-combo" key={comboIndex}>
          {comboIndex > 0 && <span className="hk-keys__sep">/</span>}
          {item.split("+").map((part, index) => (
            <span className="hk-keys__part" key={index}>
              {index > 0 && <span className="hk-keys__plus">+</span>}
              <kbd className="hk-key">{part}</kbd>
            </span>
          ))}
        </span>
      ))}
    </span>
  );
}
