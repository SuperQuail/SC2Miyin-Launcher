import { useEffect, useMemo, useState } from "react";

import type { CampaignUnit } from "../../../api/types";
import { Button } from "../../ui";
import { KeyCaps } from "./KeyCaps";
import { Recorder } from "./Recorder";
import { fromSc2Combo, joinCombos, primaryCombo, replaceCombo, splitCombos } from "./format";
import { useKeyCapture } from "./useKeyCapture";
import { glyphFor, iconForText } from "./commandArt";
import { translateUnitName } from "./data";
import "./campaign-tab.css";

export interface CampaignTab {
  key: string;
  slot: string;
  variantId: string;
  label: string;
  units: CampaignUnit[];
  loading: boolean;
  error: string | null;
  /** 未保存的键：单位id/按钮 -> 显示串。 */
  draft: Record<string, string>;
}

const keyOf = (unit: string, button: string): string => unit + "/" + button;
type EditTarget = { unitId: string; button: string; mode: "replace" | "append"; index?: number };

/** 一个战役选项卡：单位列表 / 中间命令编辑器 / 右侧命令卡。 */
export function CampaignTabView({
  tab,
  onDraft,
  onSave,
  onRetry,
  quickCastKeys,
  onQuickCast,
  overrides,
}: {
  tab: CampaignTab;
  onDraft: (unitId: string, button: string, combo: string) => void;
  onSave: () => Promise<boolean>;
  onRetry: () => void;
  quickCastKeys: string[];
  onQuickCast: (key: string) => void;
  overrides: Record<string, string>;
}) {
  const [unitId, setUnitId] = useState(() => tab.units[0]?.id ?? "");
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("全部");
  const [selected, setSelected] = useState<string | null>(null);
  const [editing, setEditing] = useState<EditTarget | null>(null);
  const [saving, setSaving] = useState(false);

  const unit = tab.units.find((item) => item.id === unitId) ?? tab.units[0] ?? null;
  const selectedCommand = unit?.commands.find((command) => command.button === selected) ?? null;
  const selectedKeyId = unit && selectedCommand ? keyOf(unit.id, selectedCommand.button) : "";
  const selectedDisplay = selectedCommand && unit
    ? tab.draft[selectedKeyId] ??
      (overrides[selectedCommand.button + "/" + unit.id] ??
        overrides[selectedCommand.button] ??
        fromSc2Combo(selectedCommand.key))
    : "";
  const selectedCombos = splitCombos(selectedDisplay);
  const quickKey = primaryCombo(selectedDisplay);
  const inQuickCast = quickKey !== "" && quickCastKeys.includes(quickKey);

  const capture = useKeyCapture(
    (combo) => {
      if (!editing) return;
      const target = tab.units
        .flatMap((item) => item.commands.map((command) => ({ unit: item, command })))
        .find((item) => item.command.button === editing.button && item.unit.id === editing.unitId);
      if (!target) {
        setEditing(null);
        return;
      }
      const id = keyOf(editing.unitId, editing.button);
      const current = tab.draft[id] ?? fromSc2Combo(target.command.key);
      const combos = splitCombos(current);
      const next =
        editing.mode === "append"
          ? joinCombos([...combos, combo])
          : editing.index !== undefined
            ? joinCombos(replaceCombo(combos, editing.index, combo))
            : combo;
      onDraft(editing.unitId, editing.button, next);
      setEditing(null);
    },
    () => setEditing(null),
  );

  useEffect(() => {
    setGroup("全部");
    setQuery("");
    setSelected(null);
    setEditing(null);
    setUnitId(tab.units[0]?.id ?? "");
  }, [tab.key]);

  useEffect(() => {
    if (!tab.units.some((item) => item.id === unitId)) setUnitId(tab.units[0]?.id ?? "");
  }, [tab.units, unitId]);

  useEffect(() => {
    if (!unit?.commands.some((command) => command.button === selected)) {
      setSelected(unit?.commands[0]?.button ?? null);
    }
  }, [unit, selected]);

  const groups = useMemo(
    () => ["全部", ...Array.from(new Set(tab.units.map((item) => item.group)))],
    [tab.units],
  );
  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return tab.units.filter(
      (item) =>
        (group === "全部" || item.group === group) &&
        (!needle ||
          item.name.toLowerCase().includes(needle) ||
          translateUnitName(item.name).toLowerCase().includes(needle) ||
          item.id.toLowerCase().includes(needle)),
    );
  }, [tab.units, query, group]);

  useEffect(() => {
    if (!filtered.some((item) => item.id === unitId)) setUnitId(filtered[0]?.id ?? "");
  }, [filtered, unitId]);

  const slots = useMemo(() => {
    if (!unit) return Array.from({ length: 15 }, () => null);
    return Array.from(
      { length: 15 },
      (_, slot) => unit.commands.find((command) => command.slot === slot) ?? null,
    );
  }, [unit]);

  const dirty = useMemo(() => {
    let count = 0;
    for (const item of tab.units) {
      for (const command of item.commands) {
        const id = keyOf(item.id, command.button);
        const base =
          overrides[command.button + "/" + item.id] ??
          overrides[command.button] ??
          fromSc2Combo(command.key);
        if (tab.draft[id] !== undefined && tab.draft[id] !== base) count += 1;
      }
    }
    return count;
  }, [tab.units, tab.draft, overrides]);

  async function save(): Promise<void> {
    if (dirty === 0) return;
    setSaving(true);
    await onSave();
    setSaving(false);
  }

  function edit(mode: "replace" | "append", index?: number): void {
    if (!selectedCommand || !unit) return;
    setEditing({ unitId: unit.id, button: selectedCommand.button, mode, index });
    capture.begin();
  }

  return (
    <div className="ct">
      <div className="ct__head">
        <div className="ct__title-group">
          <h2 className="ct__title">{tab.label}</h2>
          <span className="ct__sub">
            {tab.loading ? "读取中" : tab.units.length + " 个单位"} · 选择命令后在中间修改按键
          </span>
        </div>
        <input
          className="ct__search"
          type="search"
          value={query}
          placeholder="搜索单位"
          onChange={(event) => setQuery(event.target.value)}
        />
        <Button
          variant="primary"
          loading={saving}
          disabled={tab.loading || tab.error !== null || dirty === 0}
          onClick={() => void save()}
        >
          保存{dirty > 0 ? "（" + dirty + "）" : ""}
        </Button>
      </div>

      {editing ? (
        <Recorder
          live={capture.live}
          onCancel={() => {
            setEditing(null);
            capture.cancel();
          }}
        />
      ) : null}

      {tab.loading ? (
        <p className="ct__empty">读取中</p>
      ) : tab.error ? (
        <div className="ct__empty">
          <p>{tab.error}</p>
          <Button variant="outline" onClick={onRetry}>
            重试
          </Button>
        </div>
      ) : tab.units.length === 0 ? (
        <p className="ct__empty">没有可显示的单位</p>
      ) : (
        <div className="ct__body">
          <aside className="ct__rail">
            <div className="ct__rail-head">
              <span className="ct__rail-title">单位</span>
              <select
                className="ct__group"
                value={group}
                onChange={(event) => setGroup(event.target.value)}
                aria-label="按分组筛选单位"
              >
                {groups.map((item) => (
                  <option key={item} value={item}>
                    {item}
                  </option>
                ))}
              </select>
            </div>
            <div className="ct__units">
              {filtered.length === 0 ? (
                <p className="ct__empty">无匹配单位</p>
              ) : (
                filtered.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className={"ct__unit" + (item.id === unit?.id ? " ct__unit--on" : "")}
                    onClick={() => setUnitId(item.id)}
                  >
                    <span className="ct__unit-name">{translateUnitName(item.name)}</span>
                    <span className="ct__unit-meta">{item.commands.length}</span>
                  </button>
                ))
              )}
            </div>
          </aside>

          <div className="ct__editor-panel">
            <span className="ct__editor-title">命令编辑</span>
            {selectedCommand && unit ? (
              <>
                <div className="ct__editor-head">
                  <span className="ct__editor-name">{selectedCommand.name}</span>
                  <span className="ct__editor-id">{selectedCommand.button}</span>
                </div>
                <div className="ct__editor-keys">
                  {selectedCombos.length === 0 ? (
                    <span className="ct__unbound">未绑定</span>
                  ) : (
                    selectedCombos.map((combo, index) => (
                      <span className="ct__combo" key={combo}>
                        <button
                          className="ct__key-hit"
                          type="button"
                          title="点击重新设定这个按键"
                          onClick={() => edit("replace", index)}
                        >
                          <KeyCaps combo={combo} />
                        </button>
                        <button
                          className="ct__key-remove"
                          type="button"
                          title="删除这个按键"
                          aria-label="删除这个按键"
                          onClick={() => {
                            const remaining = selectedCombos.filter((item) => item !== combo);
                            onDraft(unit.id, selectedCommand.button, joinCombos(remaining));
                          }}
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
                  <Button variant="outline" onClick={() => edit("replace", 0)}>
                    修改按键
                  </Button>
                  <Button variant="outline" onClick={() => edit("append")}>
                    添加按键
                  </Button>
                  <Button
                    variant={inQuickCast ? "text" : "outline"}
                    disabled={quickKey === "" || quickKey.includes("+")}
                    onClick={() => onQuickCast(quickKey)}
                  >
                    {inQuickCast ? "取消快捷施法" : "设置快捷施法"}
                  </Button>
                  <Button
                    variant="text"
                    onClick={() => onDraft(unit.id, selectedCommand.button, "")}
                  >
                    清除按键
                  </Button>
                </div>
              </>
            ) : (
              <span className="ct__editor-empty">
                选择一个命令，在这里改键、添加按键或设置快捷施法。
              </span>
            )}
          </div>

          <div className="ct__room">
            {unit ? (
              <section className="ct__card">
                <header className="ct__card-head">
                  <span className="ct__unit-badge">{glyphFor(unit.name)}</span>
                  <div className="ct__card-title">
                    <h3>{translateUnitName(unit.name)}</h3>
                    <span>{unit.id}</span>
                  </div>
                </header>
                <div className="ct__grid">
                  {slots.map((command, slot) =>
                    command ? (
                      <button
                        key={slot}
                        type="button"
                        className={
                          "ct__cell" +
                          (command.button === selected ? " ct__cell--on" : "") +
                          (editing?.button === command.button && editing.unitId === unit.id
                            ? " ct__cell--editing"
                            : "")
                        }
                        title={command.name + " · " + command.button}
                        onClick={() => setSelected(command.button)}
                      >
                        <span className="ct__cell-key">
                          {tab.draft[keyOf(unit.id, command.button)] ??
                            overrides[command.button + "/" + unit.id] ??
                            overrides[command.button] ??
                            fromSc2Combo(command.key)}
                        </span>
                        {iconForText(command.button + " " + command.name) ? (
                          <img
                            className="ct__cell-icon"
                            src={iconForText(command.button + " " + command.name) ?? undefined}
                            alt=""
                          />
                        ) : (
                          <span className="ct__cell-glyph">{glyphFor(command.name)}</span>
                        )}
                        <span className="ct__cell-name">{command.name}</span>
                      </button>
                    ) : (
                      <div key={slot} className="ct__cell ct__cell--empty" aria-hidden="true" />
                    ),
                  )}
                </div>
              </section>
            ) : null}
          </div>
        </div>
      )}
    </div>
  );
}
