import { useEffect, useMemo, useRef, useState } from "react";
import { useHotkeys } from "react-hotkeys-hook";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { useAppState } from "../../state/AppState";
import { Select } from "../../ui";
import { CampaignTabView, type CampaignTab } from "./CampaignTabView";
import type { CampaignTool } from "./CampaignTools";
import { CommandCard } from "./CommandCard";
import { CommandEditor } from "./CommandEditor";
import { GameHotkeySheet } from "./GameHotkeySheet";
import { GlobalBoard } from "./GlobalBoard";
import { FunctionIcon, globalGroup } from "./FunctionIcon";
import { HotkeyArtProvider, StatusMark, UnitLabel } from "./HotkeyArt";
import { HotkeysHeader } from "./HotkeysHeader";
import { HotkeysToolbar } from "./HotkeysToolbar";

import { QuickCastPanel } from "./QuickCastPanel";
import { type RaceTab } from "./data";
import { campaignChanges, campaignConflicts, campaignIssues, layoutUnits, newConflicts, unitLabel, unitScope } from "./campaignBindings";
import { groupConflicts } from "./conflictGraph";
import { verifyDraft } from "./verifyDraft";
import type { HotkeyEntry } from "../../../api/types";
import { joinCombos, normalizeCombo, primaryCombo, replaceCombo, splitCombos } from "./format";
import { toggleQuickCastKey } from "./presets";
import { observedCommands, useCampaignBindings } from "./useCampaignBindings";
import { useGameHotkeys } from "./useGameHotkeys";
import { useKeyCapture } from "./useKeyCapture";
import "./hotkeys.css";
import "./hotkeys-board.css";
import "./hotkeys-presets.css";
import "./hotkey-art.css";

/** 快捷键设置。基础命令即时写回，战役命令由用户主动保存。 */
export function HotkeysView() {
  const app = useAppState();
  const [pending, setPending] = useState<{ path: string; changes: HotkeyEntry[] }>();
  const lib = useGameHotkeys(app.notify, pending);
  const [verifying, setVerifying] = useState(false);
  const saving = lib.saving || verifying;
  const [race, setRace] = useState<RaceTab>("terran");
  const initialUnit = lib.units.find((u) => u.race === "terran");
  const [unitId, setUnitId] = useState(() => initialUnit?.id ?? "");
  const [selectedId, setSelectedId] = useState<string | null>(
    () => initialUnit?.commands[0]?.id ?? null,
  );
  const [selectedGlobalId, setSelectedGlobalId] = useState<string | null>(
    () => lib.globals[0]?.id ?? null,
  );
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editIndex, setEditIndex] = useState<number | null>(null);
  const [appendMode, setAppendMode] = useState(false);
  const [keyword, setKeyword] = useState("");
  const [gameOpen, setGameOpen] = useState(false);
  const [campaignKey, setCampaignKey] = useState("");
  const [campaignEditor, setCampaignEditor] = useState<CampaignTab | null>(null);
  const [campaignTool, setCampaignTool] = useState<CampaignTool | null>(null);
  const campaignRequest = useRef(0);
  const ready = lib.ready && !gameOpen && !verifying && lib.defaultsReady;
  const layer = useCampaignBindings(campaignEditor, lib.active?.path, lib.entries, lib.overrides);
  const campaignOverrides = layer.overrides;
  const searchRef = useRef<HTMLInputElement>(null);

  function findCommand(id: string) {
    if (race === "global") return lib.globals.find((item) => item.id === id);
    return lib.units.flatMap((item) => item.commands).find((item) => item.id === id);
  }

  function writeHotkey(id: string, value: string): void {
    if (!ready) return;
    if (race === "global") {
      void lib.setGlobalHotkey(id, value);
    } else {
      void lib.setHotkey(id, value);
    }
  }

  const capture = useKeyCapture(
    (combo) => {
      if (race === "quickcast") {
        if (combo.includes("+")) {
          app.notify("info", "快捷施法仅支持单键，请重新录入。");
        } else if (lib.quickCast.keys.some((key) => normalizeCombo(key) === normalizeCombo(combo))) {
          app.notify("info", combo + " 已在快捷施法列表中。");
        } else {
          void toggleKeyQuickCast(combo);
        }
        return;
      }
      if (editingId) {
        const command = findCommand(editingId);
        const existing = splitCombos(command?.hotkey ?? "");
        if (appendMode) {
          if (!existing.some((item) => normalizeCombo(item) === normalizeCombo(combo))) {
            writeHotkey(editingId, joinCombos([...existing, combo]));
          }
        } else if (editIndex !== null) {
          writeHotkey(editingId, joinCombos(replaceCombo(existing, editIndex, combo)));
        } else {
          writeHotkey(editingId, combo);
        }
        setEditingId(null);
        setEditIndex(null);
        setAppendMode(false);
        return;
      }
    },
    () => {
      setEditingId(null);
      setEditIndex(null);
      setAppendMode(false);
    },
  );

  const needle = keyword.trim().toLowerCase();
  const shown = useMemo(() => {
    const matches = lib.units.filter(
      (unit) =>
        unit.race === race &&
        (!needle ||
          unit.name.toLowerCase().includes(needle) ||
          unit.id.toLowerCase().includes(needle) ||
          unit.role.toLowerCase().includes(needle) ||
          unit.commands.some((command) => command.name.toLowerCase().includes(needle))),
    );
    if (!needle) return matches;
    return matches.sort(
      (left, right) =>
        Number(right.name.toLowerCase().includes(needle)) -
        Number(left.name.toLowerCase().includes(needle)),
    );
  }, [lib.units, race, needle]);
  const unit = shown.find((item) => item.id === unitId) ?? shown[0] ?? null;
  const selectedCommand = unit?.commands.find((command) => command.id === selectedId) ?? null;
  const selectedGlobal = lib.globals.find((command) => command.id === selectedGlobalId) ?? null;
  useEffect(() => {
    if (!lib.globals.some((command) => command.id === selectedGlobalId)) {
      setSelectedGlobalId(lib.globals[0]?.id ?? null);
    }
  }, [lib.globals, selectedGlobalId]);

  const view = useMemo(() => campaignEditor && {
    ...campaignEditor, units: layoutUnits(campaignEditor.units, lib.protection.suffix),
    loading: campaignEditor.loading || layer.loading,
    error: campaignEditor.error ?? layer.error ?? null,
  }, [campaignEditor, lib.protection.suffix, layer.loading, layer.error]);
  const { conflicts: issues, review } = useMemo(() =>
    view && !view.loading && !view.error
      ? campaignIssues(view.units, campaignOverrides, view.draft, lib.protection)
      : { conflicts: [], review: [] }, [view, campaignOverrides, lib.protection]);
  const markedUnits = useMemo(() => new Set(lib.conflicts.map((c) => c.scope)), [lib.conflicts]);
  const scopeConflicts = useMemo(() => {
    if (race === "global") return [...lib.conflicts, ...issues].filter((c) => c.scope === "全局" || c.b.global);
    if (race === "parsed") return issues;
    if (race === "quickcast") {
      const keys = new Set(lib.quickCast.keys.map(normalizeCombo));
      return [...lib.conflicts, ...issues].filter((c) => c.scope !== "全局" && keys.has(normalizeCombo(c.hotkey)));
    }
    return lib.conflicts.filter((c) => c.scope === unit?.id);
  }, [lib.conflicts, lib.quickCast.keys, race, unit, issues]);
  const conflictIds = useMemo(() => new Set(scopeConflicts.flatMap((c) =>
    c.b.global ? [race === "global" ? c.b.id : c.a.id] : [c.a.id, c.b.id])), [scopeConflicts, race]);
  const globalGroups = useMemo(() => {
    const groups = new Map<string, typeof lib.globals>();
    for (const command of lib.globals) {
      const name = globalGroup(command.id);
      if (!groups.has(name)) groups.set(name, []);
      groups.get(name)!.push(command);
    }
    return groups;
  }, [lib.globals]);
  const globalTab = globalGroup(selectedGlobal?.id ?? "");
  const raceIssues = lib.units.filter((u) => u.race === race && markedUnits.has(u.id)).length;
  const activeId = race === "global" ? selectedGlobalId : selectedId;
  const warnings = scopeConflicts.flatMap(({ a, b, scope, hotkey }) => {
    if (race === "global" && b.global) {
      const label = lib.units.find((u) => u.id === scope)?.name ??
        campaignEditor?.units.find((u) => unitScope(u) === scope)?.name ?? scope;
      return b.id === activeId ? [hotkey + " 与「" + label + " · " + a.name + "」冲突"] : [];
    }
    if (a.id !== activeId && (b.global || b.id !== activeId)) return [];
    return [hotkey + " 与「" + (b.global ? "全局 · " : "") + (a.id === activeId ? b.name : a.name) + "」冲突"];
  });

  const campaigns = useMemo(
    () =>
      app.library.slots.flatMap((slot) =>
        slot.variants.map((variant) => {
          const same = slot.variants.filter((v) => v.name === variant.name);
          const version = variant.version && same.filter((v) => v.version === variant.version).length === 1
            ? variant.version : variant.id;
          const label = same.length === 1 ? variant.name
            : version.startsWith(variant.name) ? version : variant.name + " · " + version;
          return { value: slot.slug + "/" + variant.id, label: slot.display_name + " · " + label };
        }),
      ),
    [app.library.slots],
  );

  function beginKeyEdit(id: string, index: number): void {
    if (!ready) return;
    setEditingId(id);
    setEditIndex(index);
    setAppendMode(false);
    capture.begin();
  }

  function appendKey(id: string): void {
    if (!ready) return;
    setEditingId(id);
    setEditIndex(null);
    setAppendMode(true);
    capture.begin();
  }

  function beginPrimaryEdit(id: string): void {
    const combos = splitCombos(findCommand(id)?.hotkey ?? "");
    if (combos.length === 0) {
      appendKey(id);
      return;
    }
    beginKeyEdit(id, 0);
  }

  function cancelEdit(): void {
    setEditingId(null);
    setEditIndex(null);
    setAppendMode(false);
    capture.cancel();
  }

  function pickRace(next: RaceTab): void {
    cancelEdit();
    setCampaignTool(null);
    setRace(next);
    const first = lib.units.find((item) => item.race === next);
    setSelectedId(first?.commands[0]?.id ?? null);
    if (first) setUnitId(first.id);
  }

  function pickUnit(id: string): void {
    if (editingId) cancelEdit();
    setUnitId(id);
    const next = lib.units.find((item) => item.id === id);
    setSelectedId(next?.commands[0]?.id ?? null);
  }

  function allowDiscard(): boolean {
    if (saving) return false;
    if (!view) return true;
    const { units, draft } = view;
    return !campaignChanges(units, draft, campaignOverrides).length ||
      window.confirm("当前战役有未保存的按键修改，确定放弃这些修改？");
  }

  function changeProfile(action: () => void): void {
    if (!allowDiscard()) return;
    cancelEdit();
    setCampaignTool(null);
    setCampaignEditor((current) => current ? { ...current, draft: {}, planned: undefined, priorDraft: undefined } : null);
    action();
  }

  function pickCampaign(key: string): void {
    if (key === campaignEditor?.key || !allowDiscard()) return;
    cancelEdit();
    setCampaignTool(null);
    campaignRequest.current++;
    if (key) setRace("parsed");
    setCampaignKey(key);
    if (!key) {
      setCampaignEditor(null);
      return;
    }
    const at = key.indexOf("/");
    const slot = key.slice(0, at);
    const variantId = key.slice(at + 1);
    const label = campaigns.find((item) => item.value === key)?.label ?? key;
    const editor: CampaignTab = {
      key,
      slot,
      variantId,
      label,
      units: [],
      loading: true,
      error: null,
      draft: {},
    };
    setCampaignEditor(editor);
    void loadCampaignUnits(editor);
  }

  async function loadCampaignUnits(editor: CampaignTab, mode?: "refresh"): Promise<void> {
    const request = ++campaignRequest.current;
    try {
      const units = await api.listCampaignUnits(editor.slot, editor.variantId, mode);
      if (request !== campaignRequest.current) return;
      setCampaignEditor((current) =>
        current?.key === editor.key ? { ...current, units, loading: false, error: null } : current,
      );
    } catch (error) {
      if (request !== campaignRequest.current) return;
      const message = errorText(error);
      setCampaignEditor((current) =>
        current?.key === editor.key ? { ...current, loading: false, error: message } : current,
      );
      app.notify("error", message);
    }
  }

  function refreshPage(): void {
    changeProfile(() => {
      void lib.refresh();
      if (race === "parsed" && campaignEditor) {
        const editor = { ...campaignEditor, draft: {}, planned: undefined, priorDraft: undefined, loading: true, error: null };
        setCampaignEditor(editor);
        void loadCampaignUnits(editor, "refresh");
      }
    });
  }

  function retryCampaign(): void {
    if (!campaignEditor) return;
    if (layer.error) {
      layer.reload();
      return;
    }
    const editor = { ...campaignEditor, loading: true, error: null };
    setCampaignEditor(editor);
    void loadCampaignUnits(editor);
  }

  function updateCampaignDraft(id: string, combo: string): void {
    if (!ready) return;
    setCampaignEditor((current) =>
      current && current.key === campaignEditor?.key
        ? { ...current, draft: { ...current.draft, [id]: combo },
          planned: current.planned?.filter((key) => key !== id), priorDraft: undefined } : current,
    );
  }

  function applyCampaignPlan(draft?: CampaignTab["draft"]): void {
    if (!ready || !campaignEditor) return;
    setCampaignEditor((current) => {
      if (!current || current !== campaignEditor) return current;
      if (!draft) return { ...current, ...current.priorDraft, priorDraft: undefined };
      const added = Object.keys(draft).filter((id) => !Object.hasOwn(current.draft, id));
      return { ...current, draft, planned: [...(current.planned ?? []), ...added],
        priorDraft: { draft: current.draft, planned: current.planned } };
    });
    setCampaignTool(null);
  }

  const profileLabel = lib.active ? [lib.active.account ?? "离线", lib.active.name].join(" · ") : "";
  async function restoreCampaignProfile(): Promise<void> {
    if (!ready || !campaignEditor || !view || !lib.active || !layer.target || !layer.settings?.can_restore ||
        campaignChanges(view.units, view.draft, campaignOverrides).length) return;
    if (!window.confirm("将恢复「" + profileLabel + "」中「" + view.label + "」上次保存前的专有按键。"
      + "\n全局按键和其他战役的设置保持不变。确定继续？")) return;
    if (!await lib.restore(layer.target)) return;
    setCampaignEditor((current) => current === campaignEditor ? { ...current, draft: {}, planned: undefined, priorDraft: undefined } : current);
    app.notify("success", "已恢复本战役上次保存前的专有按键");
  }

  async function saveCampaignTab(): Promise<boolean> {
    const editor = campaignEditor;
    if (!editor || !view || !ready || !layer.target || view.error || view.loading) return false;
    // 预览之后仍可切到全局页和快捷施法页改键。保存前用最新档案复核自动分配的部分。
    for (const id of editor.planned ?? []) {
      const key = splitCombos(editor.draft[id]).find((k) => lib.protection.reserved.has(normalizeCombo(k)));
      if (key) {
        app.notify("error", "全局键或快捷施法已变更，" + id + " 的 " + key + " 已受保护。请撤销方案或手动改键。");
        return false;
      }
    }
    const changes = campaignChanges(view.units, editor.draft, campaignOverrides);
    if (scopeConflicts.length) {
      const added = newConflicts(scopeConflicts, campaignConflicts(editor.units, campaignOverrides, undefined, lib.protection));
      if (added.length) {
        const name = (id: string) => {
          const row = editor.units.find((u) => unitScope(u) === id);
          return row ? unitLabel(row) : id;
        };
        const groups = groupConflicts(added, editor.units);
        const examples = groups.slice(0, 3).map(({ first: { scope, otherScope, hotkey, a, b }, members }) => {
          if (members.length > 2) return name(scope) + " · " + hotkey + " · " + members.map((m) => m.name).join("、");
          if (otherScope) return "混编同屏 · " + hotkey + " · " + name(scope) + " · " + a.name + " 与 " + name(otherScope) + " · " + b.name;
          return name(scope) + " · " + hotkey + " · " + a.name + " 与 " + (b.global ? "全局 · " : "") + b.name;
        });
        if (!window.confirm("本次修改新增 " + groups.length + " 组按键冲突\n" +
          examples.join("\n") + "\n仍要保存这些修改吗？")) return false;
      }
    }
    if (editor.planned?.length) {
      setVerifying(true);
      try {
        await verifyDraft(editor, campaignOverrides, lib.protection);
      } catch (error) {
        app.notify("error", "保存前复检未通过。" + errorText(error));
        return false;
      } finally {
        setVerifying(false);
      }
    }
    if (!await lib.writeChanges(changes, { ...layer.target, ...observedCommands(editor) })) return false;
    setCampaignEditor((current) =>
      current === editor ? { ...current, draft: {}, planned: undefined, priorDraft: undefined } : current,
    );
    app.notify("success", "本战役的专有按键已独立保存，启用或从弥音启动时自动加载");
    return true;
  }

  function removeCommandKey(id: string, combo: string): void {
    const command = findCommand(id);
    const remaining = splitCombos(command?.hotkey ?? "").filter((item) => item !== combo);
    writeHotkey(id, joinCombos(remaining));
  }

  function toggleCommandQuickCast(id: string): void {
    const command = lib.units.flatMap((item) => item.commands).find((item) => item.id === id);
    const key = primaryCombo(command?.hotkey ?? "");
    if (!command || !key || key.includes("+")) return;
    void toggleKeyQuickCast(key);
  }

  async function toggleKeyQuickCast(key: string): Promise<void> {
    if (!ready || !key || key.includes("+")) return;
    const removing = lib.quickCast.keys.includes(key);
    if (await lib.setQuickCast(toggleQuickCastKey(lib.quickCast, key))) {
      app.notify("success", removing ? "已取消快捷施法：" + key : "已加入快捷施法：" + key);
    }
  }

  function removeQuickCastKey(key: string): void {
    const keys = lib.quickCast.keys.filter((item) => item !== key);
    void lib.setQuickCast({ enabled: keys.length > 0, keys });
  }

  function clearQuickCast(): void {
    void lib.setQuickCast({ enabled: false, keys: [] });
  }

  useHotkeys(
    "mod+k",
    () => {
      if (editingId) return;
      searchRef.current?.focus();
    },
    { preventDefault: true },
    [editingId],
  );

  return (
    <HotkeyArtProvider tab={campaignEditor}>
    <div className="page hotkeys">
      <HotkeysHeader
        onRefresh={refreshPage}
        onGame={() => changeProfile(() => setGameOpen(true))}
        loading={lib.loading}
        saving={saving}
      />

      <div className="campaignbar">
        <span className="campaignbar__label">战役</span>
        <div className="campaignbar__field">
          <Select
            disabled={saving}
            value={campaignKey}
            options={[{ value: "", label: "未选择" }, ...campaigns]}
            placeholder="选择战役"
            onChange={pickCampaign}
            ariaLabel="已安装战役"
          />
        </div>
      </div>

      <div className="campaignbar">
        <span className="campaignbar__label">热键档</span>
        <div className="campaignbar__field">
          <Select
            disabled={saving}
            value={lib.target?.path ?? ""}
            options={lib.profiles.map((profile) => ({
              value: profile.path,
              label: (profile.account ?? "离线") + " · " + profile.name +
                (profile.current ? lib.profiles.filter((p) => p.current).length === 1 ? " · 游戏当前" : profile.preferred ? " · 同名档 · 自动加载" : " · 同名档" : ""),
            }))}
            placeholder={lib.loading ? "读取中" : lib.profiles.length ? "选择热键档" : "未找到游戏热键档"}
            onChange={(path) => {
              if (path !== lib.active?.path) changeProfile(() => lib.selectProfile(path));
            }}
            ariaLabel="游戏热键档"
          />
        </div>
      </div>

      <HotkeysToolbar
        race={race}
        keyword={keyword}
        edited={lib.edited}
        conflicts={!lib.defaultsReady || lib.loading || race === "parsed" && (!view?.units.length || view.loading || view.error)
          ? null : race === "parsed" || race === "quickcast" || race === "global" ? groupConflicts(scopeConflicts, view?.units).length : raceIssues}
        showSearch={race !== "global" && race !== "quickcast" && race !== "parsed"}
        searchRef={searchRef}
        onRace={pickRace}
        onCampaignConflicts={() => setCampaignTool("conflicts")}
        onKeyword={(value) => { if (editingId) cancelEdit(); setKeyword(value); }}
      />

      <>
      {race === "global" && (
        <div className="ct">
          <div className="ct__body">
            <aside className="ct__rail">
              <span className="ct__rail-title">分组</span>
              <div className="ct__units">
                {[...globalGroups].map(([name, items]) => {
                  const conflict = items.some((item) => conflictIds.has(item.id));
                  return <button key={name} type="button" aria-pressed={globalTab === name}
                    className={"ct__unit" + (globalTab === name ? " ct__unit--on" : "")}
                    data-conflict={conflict} onClick={() => {
                      if (editingId) cancelEdit();
                      setSelectedGlobalId(items[0].id);
                    }}>
                    <span className="hk-art"><FunctionIcon id={items[0].id} /></span>
                    <span className="ct__unit-name">{name}</span>
                    <span className="ct__unit-meta">{items.length}</span>
                    <StatusMark conflict={conflict} />
                  </button>;
                })}
              </div>
            </aside>

            <CommandEditor
              warnings={warnings}
              name={selectedGlobal?.name}
              id={selectedGlobal?.id}
              combos={splitCombos(selectedGlobal?.hotkey ?? "")}
              quickCastKeys={lib.quickCast.keys}
              showQuickCast={false}
              showAppend={false}
              disabled={!ready}
              editing={editingId !== null}
              live={capture.live}
              onEditKey={(index) => {
                if (selectedGlobal) beginKeyEdit(selectedGlobal.id, index);
              }}
              onAppend={() => undefined}
              onRemove={(combo) => {
                if (selectedGlobal) removeCommandKey(selectedGlobal.id, combo);
              }}
              onClear={() => {
                if (selectedGlobal) writeHotkey(selectedGlobal.id, "");
              }}
              onQuickCast={() => undefined}
              onCancel={cancelEdit}
            />

            <div className="ct__room">
              <GlobalBoard
                commands={globalGroups.get(globalTab) ?? []}
                group={globalTab}
                selectedId={selectedGlobalId}
                conflictIds={conflictIds}
                onSelect={(id) => { if (editingId) cancelEdit(); setSelectedGlobalId(id); }}
                onEdit={(id) => { setSelectedGlobalId(id); beginPrimaryEdit(id); }}
              />
            </div>
          </div>
        </div>
      )}

      {race === "quickcast" && (
        <section className="hotkeys__stage">
          <QuickCastPanel
            units={lib.units}
            tab={view}
            overrides={campaignOverrides}
            conflicts={scopeConflicts}
            keys={lib.quickCast.keys}
            disabled={!ready}
            capture={capture}
            onRemove={removeQuickCastKey}
            onClear={clearQuickCast}
          />
        </section>
      )}

      {race === "parsed" && (
        <section className="hotkeys__stage">
          {view ? (
            <CampaignTabView
              key={view.key}
              tab={view}
              review={review}
              conflicts={scopeConflicts}
              protection={lib.protection}
              ready={ready && !!layer.target}
              settings={layer.settings}
              canPlan={lib.canPlan}
              verifying={verifying}
              profilePath={lib.active?.path}
              profileLabel={profileLabel}
              tool={campaignTool}
              onTool={setCampaignTool}
              onPlan={applyCampaignPlan}
              onRestore={restoreCampaignProfile}
              onDraft={updateCampaignDraft}
              onSave={saveCampaignTab}
              onRetry={retryCampaign}
              quickCastKeys={lib.quickCast.keys}
              onQuickCast={toggleKeyQuickCast}
              overrides={campaignOverrides}
            />
          ) : (
            <div className="ct">
              <div className="ct__card ct__card--empty">
                选择战役后可查看或修改其专有快捷键。
              </div>
            </div>
          )}
        </section>
      )}

      {race !== "global" && race !== "quickcast" && race !== "parsed" && (
        <>
          <div className="ct">
            <div className="ct__body">
              <aside className="ct__rail">
                <span className="ct__rail-title">单位</span>
                <div className="ct__units">
                  {shown.length === 0 ? (
                    <p className="ct__empty">无匹配单位</p>
                  ) : (
                    shown.map((item) => (
                      <button
                        key={item.id}
                        type="button"
                        className={"ct__unit" + (item.id === unit?.id ? " ct__unit--on" : "")}
                        data-conflict={markedUnits.has(item.id)}
                        aria-pressed={item.id === unit?.id}
                        onClick={() => pickUnit(item.id)}
                      >
                        <UnitLabel id={item.id} name={item.name} count={item.commands.length}
                          conflict={markedUnits.has(item.id)} />
                      </button>
                    ))
                  )}
                </div>
              </aside>

              <CommandEditor
                warnings={warnings}
                name={selectedCommand?.name}
                id={selectedCommand?.id}
                combos={splitCombos(selectedCommand?.hotkey ?? "")}
                quickCastKeys={lib.quickCast.keys}
                showQuickCast
                disabled={!ready}
                editing={editingId !== null}
                live={capture.live}
                onEditKey={(index) => {
                  if (selectedCommand) beginKeyEdit(selectedCommand.id, index);
                }}
                onAppend={() => {
                  if (selectedCommand) appendKey(selectedCommand.id);
                }}
                onRemove={(combo) => {
                  if (selectedCommand) removeCommandKey(selectedCommand.id, combo);
                }}
                onClear={() => {
                  if (selectedCommand) writeHotkey(selectedCommand.id, "");
                }}
                onQuickCast={() => {
                  if (selectedCommand) toggleCommandQuickCast(selectedCommand.id);
                }}
                onCancel={cancelEdit}
              />

              <div className="ct__room">
                {unit ? (
                  <CommandCard
                    unit={unit}
                    selectedId={selectedId}
                    conflictIds={conflictIds}
                    onEdit={(id) => { setSelectedId(id); beginPrimaryEdit(id); }}
                    onSelect={(id) => {
                      if (editingId) cancelEdit();
                      setSelectedId(id);
                    }}
                  />
                ) : (
                  <section className="ct__card ct__card--empty">无匹配单位</section>
                )}
              </div>
            </div>
          </div>
        </>
      )}
        </>

      {gameOpen && (
        <GameHotkeySheet
          notify={app.notify}
          onPending={setPending}
          onClose={() => {
            setGameOpen(false);
            setPending(undefined);
            void lib.refresh();
          }}
        />
      )}
    </div>
    </HotkeyArtProvider>
  );
}
