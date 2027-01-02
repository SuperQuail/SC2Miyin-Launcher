import { FunctionIcon } from "./FunctionIcon";
import { HotkeyArt } from "./HotkeyArt";
import { Button } from "../../ui";
import { KeyCaps } from "./KeyCaps";
import { Recorder } from "./Recorder";

/** 中间命令编辑器：改键、加键、快捷施法、清除；单位与全局共用。 */
export function CommandEditor({
  name,
  warnings,
  id,
  combos,
  quickCastKeys,
  showQuickCast,
  showAppend = true,
  editing,
  disabled,
  live,
  onEditKey,
  onAppend,
  onRemove,
  onClear,
  onQuickCast,
  onCancel,
}: {
  name?: string;
  warnings: string[];
  id?: string;
  combos: string[];
  quickCastKeys: string[];
  showQuickCast: boolean;
  showAppend?: boolean;
  editing: boolean;
  disabled: boolean;
  live: string;
  onEditKey: (index: number) => void;
  onAppend: () => void;
  onRemove: (combo: string) => void;
  onClear: () => void;
  onQuickCast: () => void;
  onCancel: () => void;
}) {
  const quickKey = combos[0] ?? "";
  const inQuickCast = quickKey !== "" && quickCastKeys.includes(quickKey);
  const canQuickCast = quickKey !== "" && !quickKey.includes("+");

  if (!name) {
    return (
      <div className="ct__editor-panel">
        <span className="ct__editor-title">命令编辑</span>
        <span className="ct__editor-empty">选择一个命令后可修改按键、添加按键或设置快捷施法。</span>
      </div>
    );
  }

  return (
    <div className="ct__editor-panel">
      <span className="ct__editor-title">命令编辑</span>
      {editing ? <Recorder live={live} onCancel={onCancel} /> : null}
      <div className="ct__editor-head">
        {id && (showQuickCast ? <HotkeyArt kind="button" id={id} name={name} />
          : <span className="hk-art"><FunctionIcon id={id} /></span>)}
        <span className="ct__editor-name">{name}</span>
        <span className="ct__editor-id">{id}</span>
      </div>
      {warnings.length > 0 && <div className="ct__conflict-hint" role="status">{warnings.join("，")}</div>}
      <div className="ct__editor-keys">
        {combos.length === 0 ? (
          <span className="ct__unbound">未绑定</span>
        ) : (
          combos.map((combo, index) => (
            <span className="ct__combo" key={combo}>
              <button
                className="ct__key-hit"
                disabled={disabled}
                type="button"
                title="重新设定此按键"
                onClick={() => onEditKey(index)}
              >
                <KeyCaps combo={combo} />
              </button>
              <button
                className="ct__key-remove"
                disabled={disabled || editing}
                type="button"
                title="删除此按键"
                aria-label="删除此按键"
                onClick={() => onRemove(combo)}
              >
                <svg viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M2.5 4.5h11" />
                  <path d="M6 2.5h4" />
                  <path d="M5 4.5l.55 9h4.9l.55-9" />
                  <path d="M6.5 7v4.5M9.5 7v4.5" />
                </svg>
              </button>
            </span>
          ))
        )}
      </div>
      <div className="ct__editor-actions">
        <Button variant="outline" disabled={disabled} onClick={() => onEditKey(0)}>
          修改按键
        </Button>
        {showAppend && (
          <Button variant="outline" disabled={disabled} onClick={onAppend}>
            添加按键
          </Button>
        )}
        {showQuickCast && (
          <Button
            variant={inQuickCast ? "text" : "outline"}
            disabled={disabled || editing || !canQuickCast}
            onClick={onQuickCast}
          >
            {inQuickCast ? "取消快捷施法" : "设置快捷施法"}
          </Button>
        )}
        <Button variant="text" disabled={disabled || editing} onClick={onClear}>
          清除按键
        </Button>
      </div>
    </div>
  );
}
