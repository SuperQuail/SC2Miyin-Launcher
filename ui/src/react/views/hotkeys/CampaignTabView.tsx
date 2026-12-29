import { useEffect, useMemo, useRef, useState } from "react";

import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import { Button } from "../../ui";
import { CampaignTools, type CampaignTool } from "./CampaignTools";
import { KeyCaps } from "./KeyCaps";
import { Recorder } from "./Recorder";
import { binding, bindingState, campaignChanges, commandId, needsInspection, overrideValue, unitLabel, unitScope } from "./campaignBindings";
import { groupConflicts } from "./conflictGraph";
import { type Conflict, joinCombos, primaryCombo, replaceCombo, splitCombos } from "./format";
import { useKeyCapture } from "./useKeyCapture";
import type { KeyProtection } from "./globalKeys";
import type { CampaignChoice } from "./useRelatedCampaigns";
import { HotkeyArt, UnitLabel } from "./HotkeyArt";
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
  /** 未保存的键，按实际热键档条目区分。 */
  draft: Record<string, string>;
  /** 已由智能方案分配的条目，手动改过后由玩家决定。 */
  planned?: string[];
  priorDraft?: Pick<CampaignTab, "draft" | "planned">;
}

type EditTarget = { profilePath?: string; unitId: string; button: string; mode: "replace" | "append"; index?: number };

/** 一个战役选项卡：单位列表 / 中间命令编辑器 / 右侧命令卡。 */
export function CampaignTabView({
  tab,
  campaigns,
  conflicts,
  review,
  protection,
  onDraft,
  onSave,
  onRetry,
  quickCastKeys,
  onQuickCast,
  overrides,
  ready,
  canPlan,
  verifying,
  profilePath,
  profileLabel,
  tool,
  onTool,
  onPlan,
  onRestore,
}: {
  tab: CampaignTab;
  campaigns: CampaignChoice[];
  conflicts: Conflict[];
  review: Conflict[];
  protection: KeyProtection;
  onDraft: (id: string, combo: string) => void;
  onSave: () => Promise<boolean>;
  onRetry: () => void;
  quickCastKeys: string[];
  onQuickCast: (key: string) => void;
  overrides: Record<string, string>;
  ready: boolean;
  canPlan: boolean;
  verifying: boolean;
  profilePath?: string;
  profileLabel: string;
  tool: CampaignTool | null;
  onTool: (tool: CampaignTool | null) => void;
  onPlan: (draft?: CampaignTab["draft"]) => void;
  onRestore: () => Promise<void>;
}) {
  const root = useRef<HTMLDivElement>(null);
  const [unitId, setUnitId] = useState(() => tab.units[0] ? unitScope(tab.units[0]) : "");
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("全部");
  const [selected, setSelected] = useState<string | null>(null);
  const [editing, setEditing] = useState<EditTarget | null>(null);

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
          unitLabel(item).toLowerCase().includes(needle) ||
          item.maps?.some((m) => m.toLowerCase().includes(needle)) ||
          translateUnitName(item.name).toLowerCase().includes(needle) ||
          item.id.toLowerCase().includes(needle)),
    );
  }, [tab.units, query, group]);

  const unit = filtered.find((item) => unitScope(item) === unitId) ?? filtered[0] ?? null;
  const scope = unit ? unitScope(unit) : "";
  const grouped = useMemo(() => groupConflicts(conflicts, tab.units), [conflicts, tab.units]);
  const canReview = useMemo(() => review.length > 0 ||
    tab.units.some((u) => u.commands.some(needsInspection)), [review, tab.units]);
  const selectedCommand = unit?.commands.find((command) => command.button === selected) ?? null;
  const markedUnits = useMemo(() => new Set(conflicts.flatMap((c) =>
    c.otherScope ? [c.scope, c.otherScope] : [c.scope])), [conflicts]);
  // 混编冲突只统计一对。在任一单位中查看时，把自己的按钮放在左边。
  const localConflicts = conflicts.flatMap<Conflict>((c) => {
    if (c.scope === scope) return [c];
    if (!c.otherScope || c.otherScope !== scope) return [];
    return [{ ...c, scope: c.otherScope, otherScope: c.scope, a: c.b, b: c.a }];
  });
  const marked = new Set(localConflicts.flatMap((c) =>
    c.b.global || c.otherScope ? [c.a.id] : [c.a.id, c.b.id]));
  const slots = useMemo(() => {
    if (!unit) return Array.from({ length: 15 }, () => null);
    return Array.from(
      { length: 15 },
      (_, slot) => unit.commands.find((command) => command.slot === slot) ?? null,
    );
  }, [unit]);

  const selectedIssues = localConflicts.filter((c) =>
    c.a.id === selected || (!c.b.global && !c.otherScope && c.b.id === selected));
  const warnings = groupConflicts(selectedIssues)
    .map(({ first: { hotkey, a, b, otherScope, missing }, members }) => {
      if (members.length > 2) {
        const names = members.filter((m) => m.id !== selected || m.global).map((m) => (m.global ? "全局 · " : "") + m.name);
        return hotkey + " 与「" + names.slice(0, 2).join("」「") + "」" +
          (names.length > 2 ? "等 " + names.length + " 项" : "") + "冲突";
      }
      if (missing) return "主动技能缺少默认快捷键";
      if (otherScope) {
        const other = tab.units.find((item) => unitScope(item) === otherScope);
        return "混编同屏时，" + hotkey + " 与「" + translateUnitName(other?.name ?? otherScope) + " · " + b.name + "」冲突";
      }
      if (b.global) return hotkey + " 与「全局 · " + b.name + "」冲突";
      const other = a.id === selected ? b : a;
      if (a.name !== b.name) return hotkey + " 与「" + other.name + "」冲突";
      // 同名变体容易让人误以为按钮与自己冲突。只给实际显示在卡上的按钮标位置。
      const slot = slots.findIndex((command) => command?.button === other.id);
      const where = slot >= 0 ? "第 " + (Math.floor(slot / 5) + 1) + " 行第 " + (slot % 5 + 1) + " 列" : other.id;
      return hotkey + " 与另一项「" + other.name + "」（" + where + "）冲突";
    });
  const unknownDefault = unit && selectedCommand?.missing_default &&
    overrideValue(unit.id, selectedCommand, overrides, tab.draft) === undefined;
  const state = unit && selectedCommand && bindingState(unit.id, selectedCommand, overrides, tab.draft);
  const editable = ready && !selectedCommand?.uncertain_binding;
  const selectedDisplay = selectedCommand && unit
    ? binding(unit.id, selectedCommand, overrides, tab.draft)
    : "";
  const selectedCombos = splitCombos(selectedDisplay);
  const quickKey = primaryCombo(selectedDisplay);
  const inQuickCast = quickKey !== "" && quickCastKeys.includes(quickKey);

  const capture = useKeyCapture(
    (combo) => {
      if (!ready || !editing || !unit || !selectedCommand || editing.profilePath !== profilePath ||
          editing.unitId !== scope || editing.button !== selectedCommand.button) {
        setEditing(null);
        return;
      }
      const index = editing.mode === "append" ? selectedCombos.length : editing.index ?? 0;
      const next = joinCombos(replaceCombo(selectedCombos, index, combo));
      onDraft(commandId(unit.id, selectedCommand), next);
      setEditing(null);
    },
    () => setEditing(null),
  );

  function cancelEdit(): void {
    setEditing(null);
    capture.cancel();
  }

  useEffect(() => {
    if (editing && (tool || !ready || editing.profilePath !== profilePath)) cancelEdit();
  }, [editing, ready, profilePath, tool]);

  function locate(id: string, button: string): void {
    setGroup("全部");
    setQuery("");
    setUnitId(id);
    selectCommand(button);
    onTool(null);
    requestAnimationFrame(() => {
      root.current?.querySelector(".ct__unit--on")?.scrollIntoView({ block: "nearest" });
      root.current?.querySelector<HTMLButtonElement>(".ct__cell--on, .ct__cards-tab--on")?.focus();
    });
  }

  function selectCommand(button: string): void {
    if (editing) cancelEdit();
    setSelected(button);
  }

  useEffect(() => {
    if (!unit?.commands.some((command) => command.button === selected)) {
      setSelected(unit?.commands[0]?.button ?? null);
    }
  }, [unit, selected]);

  const additional = unit?.commands.filter((command) => slots[command.slot] !== command) ?? [];
  const total = useMemo(
    () => tab.units.reduce((n, item) => n + item.commands.length, 0),
    [tab.units],
  );
  const dirty = useMemo(
    () => campaignChanges(tab.units, tab.draft, overrides).length,
    [tab.units, tab.draft, overrides],
  );

  function edit(mode: "replace" | "append", index?: number, command: CampaignUnitCommand | null = selectedCommand): void {
    if (!ready || !command || !unit || command.uncertain_binding) return;
    setSelected(command.button);
    setEditing({ profilePath, unitId: scope, button: command.button, mode, index });
    capture.begin();
  }

  return (
    <>
    <div className="ct" ref={root}>
      <div className="ct__head">
        <div className="ct__title-group">
          <h2 className="ct__title">{tab.label}</h2>
          <span className="ct__sub">
            {tab.loading ? "读取中" : tab.units.length + " 个单位 · " + total + " 条命令"}{!profilePath ? " · 选择可用的热键档后即可改键" : ""}
          </span>
        </div>
        <input
          className="ct__search"
          type="search"
          value={query}
          placeholder="搜索单位"
          onChange={(event) => { if (editing) cancelEdit(); setQuery(event.target.value); }}
        />
        <Button
          variant="primary"
          disabled={!ready || !!editing || tab.loading || tab.error !== null || dirty === 0}
          onClick={() => void onSave()}
        >
          {verifying ? "复检中" : "保存"}{dirty > 0 ? "（" + dirty + "）" : ""}
        </Button>
      </div>

      {!tab.loading && !tab.error && tab.units.length > 0 && (
        <div className="ct__tools">
          <Button variant="outline" disabled={!conflicts.length} onClick={() => onTool("conflicts")}>
            查看冲突{grouped.length ? "（" + grouped.length + "）" : ""}
          </Button>
          <Button variant="tonal" disabled={!ready || !canPlan || !!editing || !conflicts.length} onClick={() => onTool("smart")}>
            智能解决
          </Button>
          {!canPlan && <span className="ct__sub">未能确认当前布局和全局键，暂停智能解决</span>}
          {canReview && <Button variant="text" onClick={() => onTool("review")}>待核对</Button>}
          {tab.priorDraft && (
            <Button disabled={!ready || !!editing} onClick={() => onPlan()}>撤销批量修改</Button>
          )}
          <Button
            disabled={!ready || !!editing || dirty > 0}
            title={dirty ? "请先保存或撤销草稿" : "恢复该账号上次在弥音保存前的整份热键档"}
            onClick={() => void onRestore()}
          >
            恢复上次保存
          </Button>
        </div>
      )}

      {editing ? (
        <Recorder
          live={capture.live}
          onCancel={cancelEdit}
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
                onChange={(event) => { if (editing) cancelEdit(); setGroup(event.target.value); }}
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
                    key={unitScope(item)}
                    title={item.maps?.join("、") || item.name}
                    type="button"
                    className={"ct__unit" + (unitScope(item) === scope ? " ct__unit--on" : "")}
                    aria-pressed={unitScope(item) === scope}
                    data-conflict={markedUnits.has(unitScope(item))}
                    onClick={() => { if (editing) cancelEdit(); setUnitId(unitScope(item)); }}
                  >
                    <UnitLabel name={translateUnitName(unitLabel(item))} id={item.id} group={item.group}
                      count={item.commands.length} conflict={markedUnits.has(unitScope(item))} />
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
                  <HotkeyArt kind="button" id={selectedCommand.button} group={unit.group} name={selectedCommand.name} />
                  <span className="ct__editor-name">{selectedCommand.name}</span>
                  <span className="ct__editor-id">{selectedCommand.button}</span>
                  {selectedCommand.positions?.some((p) => p.submenu) && (
                    <span className="ct__binding-note">所在卡页 {Array.from(new Set(
                      selectedCommand.positions.map((p) => p.submenu ? p.card : "主卡"))).join("、")}</span>
                  )}
                  {selectedCommand.uncertain_binding && <span className="ct__binding-note">无法确认写档条目，仅供核对</span>}
                  {state === "inherited" && <span className="ct__binding-note">继承默认键</span>}
                  {state === "cleared" && <span className="ct__binding-note">玩家已清空</span>}
                  {state === "unbound" && <span className="ct__binding-note">作者未指定按键</span>}
                  {selectedCommand.declared_key !== undefined && (
                    <span className="ct__binding-note">原按钮键表为 {selectedCommand.declared_key || "空"}，与别名不同</span>
                  )}
                  {selectedCommand.positions?.find((p) => p.review)?.review && (
                    <span className="ct__binding-note">{selectedCommand.positions.find((p) => p.review)?.review}</span>
                  )}
                  {selectedCommand.binding_id && (
                    <span className="ct__binding-note">
                      {selectedCommand.binding_id.includes("/") ? "按键别名" : "跨单位共用按键"}
                      {" · " + selectedCommand.binding_id}
                    </span>
                  )}
                </div>
                {warnings.length > 0 && <div className="ct__conflict-hint" role="status">{warnings.join("，")}</div>}
                <div className="ct__editor-keys">
                  {selectedCombos.length === 0 ? (
                    <span className="ct__unbound">{unknownDefault ? "默认键未知" : "未绑定"}</span>
                  ) : (
                    selectedCombos.map((combo, index) => (
                      <span className="ct__combo" key={combo}>
                        <button
                          className="ct__key-hit"
                          disabled={!editable}
                          type="button"
                          title="重新设定此按键"
                          onClick={() => edit("replace", index)}
                        >
                          <KeyCaps combo={combo} />
                        </button>
                        <button
                          className="ct__key-remove"
                          disabled={!editable || !!editing}
                          type="button"
                          title="删除此按键"
                          aria-label="删除此按键"
                          onClick={() => {
                            const remaining = selectedCombos.filter((item) => item !== combo);
                            onDraft(commandId(unit.id, selectedCommand), joinCombos(remaining));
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
                  <Button variant="outline" disabled={!editable} onClick={() => edit("replace", 0)}>
                    修改按键
                  </Button>
                  <Button variant="outline" disabled={!editable} onClick={() => edit("append")}>
                    添加按键
                  </Button>
                  <Button
                    variant={inQuickCast ? "text" : "outline"}
                    disabled={!editable || !!editing || quickKey === "" || quickKey.includes("+")}
                    onClick={() => onQuickCast(quickKey)}
                  >
                    {inQuickCast ? "取消快捷施法" : "设置快捷施法"}
                  </Button>
                  <Button
                    variant="text"
                    disabled={!editable || !!editing}
                    onClick={() => onDraft(commandId(unit.id, selectedCommand), "")}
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
                  <HotkeyArt kind="unit" id={unit.id} group={unit.group} name={unit.name} />
                  <div className="ct__card-title">
                    <h3 title={unit.maps?.join("、")}>{translateUnitName(unitLabel(unit))}</h3>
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
                          (marked.has(command.button) ? " ct__cell--conflict" : "") +
                          (command.button === selected ? " ct__cell--on" : "") +
                          (editing?.button === command.button && editing.unitId === scope
                            ? " ct__cell--editing"
                            : "")
                        }
                        aria-pressed={command.button === selected}
                        title={command.name + " · " + command.button}
                        onClick={() => selectCommand(command.button)}
                        onDoubleClick={() => edit("replace", 0, command)}
                      >
                        <span className="ct__cell-key">
                          {binding(unit.id, command, overrides, tab.draft) || "—"}
                        </span>
                        <HotkeyArt kind="button" id={command.button} group={unit.group} name={command.name} />
                        <span className="ct__cell-name">{command.name}</span>
                        {marked.has(command.button) && <span className="ct__cell-flag" title="按键冲突">!</span>}
                      </button>
                    ) : (
                      <div key={slot} className="ct__cell ct__cell--empty" aria-hidden="true" />
                    ),
                  )}
                </div>
                {additional.length > 0 && (
                  <div className="ct__additional">
                    <span>{additional.some((c) => c.positions?.[0]?.inherit) ? "其他命令" : "同格其他命令"}</span>
                    {additional.map((command) => (
                      <button
                        key={command.button}
                        type="button"
                        className={"ct__cards-tab" + (selected === command.button ? " ct__cards-tab--on" : "")
                          + (marked.has(command.button) ? " ct__cards-tab--conflict" : "")}
                        aria-pressed={command.button === selected}
                        title={command.name + " · " + command.button}
                        onClick={() => selectCommand(command.button)}
                        onDoubleClick={() => edit("replace", 0, command)}
                      >
                        <HotkeyArt kind="button" id={command.button} group={unit.group} name={command.name} />
                        {marked.has(command.button) && "! "}
                        {command.name} · {binding(unit.id, command, overrides, tab.draft) ||
                          (command.missing_default && overrideValue(unit.id, command, overrides, tab.draft) === undefined
                            ? "默认键未知" : "未绑定")}
                      </button>
                    ))}
                  </div>
                )}
              </section>
            ) : null}
          </div>
        </div>
      )}
    </div>
    {tool && !tab.loading && !tab.error && (
      <CampaignTools
        key={tool + JSON.stringify(campaigns.map((c) => c.value))}
        tool={tool}
        tab={tab}
        campaigns={campaigns}
        conflicts={conflicts}
        review={review}
        protection={protection}
        overrides={overrides}
        ready={ready && canPlan}
        profileLabel={profileLabel}
        onTool={onTool}
        onPlan={onPlan}
        onLocate={locate}
      />
    )}
    </>
  );
}
