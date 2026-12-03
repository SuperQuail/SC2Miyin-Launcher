import { useEffect, useMemo, useRef, useState } from "react";
import { useHotkeys } from "react-hotkeys-hook";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { useAppState } from "../../state/AppState";
import { Select } from "../../ui";
import { CampaignTabView, type CampaignTab } from "./CampaignTabView";
import { CommandCard } from "./CommandCard";
import { CommandEditor } from "./CommandEditor";
import { GameHotkeySheet } from "./GameHotkeySheet";
import { GlobalBoard } from "./GlobalBoard";
import { HotkeysHeader } from "./HotkeysHeader";
import { HotkeysToolbar } from "./HotkeysToolbar";

import { QuickCastPanel } from "./QuickCastPanel";
import { type RaceTab } from "./data";
import { fromSc2Combo, joinCombos, normalizeCombo, primaryCombo, replaceCombo, splitCombos, toSc2Combo } from "./format";
import { toggleQuickCastKey } from "./presets";
import { useGameHotkeys } from "./useGameHotkeys";
import { useKeyCapture } from "./useKeyCapture";
import "./hotkeys.css";
import "./hotkeys-board.css";
import "./hotkeys-presets.css";

/** 快捷键设置。预设存 localStorage；导入 / 导出为 .SC2Hotkeys 文本。 */
export function HotkeysView() {
  const app = useAppState();
  const lib = useGameHotkeys(app.notify);
  const [race, setRace] = useState<RaceTab>("terran");
  const [unitId, setUnitId] = useState(() => lib.units[0]?.id ?? "");
  const [selectedId, setSelectedId] = useState<string | null>(
    () => lib.units[0]?.commands[0]?.id ?? null,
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
  const searchRef = useRef<HTMLInputElement>(null);

  function findCommand(id: string) {
    return [...lib.units.flatMap((item) => item.commands), ...lib.globals].find(
      (item) => item.id === id,
    );
  }

  function writeHotkey(id: string, value: string): void {
    if (lib.globals.some((command) => command.id === id)) {
      void lib.setGlobalHotkey(id, value);
    } else {
      void lib.setHotkey(id, value);
    }
  }

  const capture = useKeyCapture(
    (combo) => {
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

  useEffect(() => {
    setCampaignEditor((current) => (current ? { ...current, draft: {} } : current));
  }, [lib.active?.path]);
  const scopeConflicts = useMemo(() => {
    if (race === "global") return lib.conflicts.filter((conflict) => conflict.scope === "全局");
    if (race === "quickcast" || race === "parsed") return [];
    return unit ? lib.conflicts.filter((conflict) => conflict.scope === unit.name) : [];
  }, [lib.conflicts, race, unit]);
  const conflictIds = useMemo(
    () => new Set(scopeConflicts.flatMap((conflict) => [conflict.a.id, conflict.b.id])),
    [scopeConflicts],
  );
  const campaigns = useMemo(
    () =>
      app.library.slots.flatMap((slot) =>
        slot.variants.map((variant) => ({
          value: slot.slug + "/" + variant.id,
          label: slot.display_name + " · " + variant.name,
        })),
      ),
    [app.library.slots],
  );

  function beginKeyEdit(id: string, index: number): void {
    setEditingId(id);
    setEditIndex(index);
    setAppendMode(false);
    capture.begin();
  }

  function appendKey(id: string): void {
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

  function campaignDirty(tab: CampaignTab): boolean {
    return tab.units.some((unit) =>
      unit.commands.some((command) => {
        const display = tab.draft[unit.id + "/" + command.button];
        return display !== undefined && display !== fromSc2Combo(command.key);
      }),
    );
  }

  function pickCampaign(key: string): void {
    if (key === campaignEditor?.key) return;
    if (campaignEditor && campaignDirty(campaignEditor)) {
      if (!window.confirm("当前战役有未保存的按键修改，切换后会丢失。继续？")) return;
    }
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

  async function loadCampaignUnits(editor: CampaignTab): Promise<void> {
    try {
      const units = await api.listCampaignUnits(editor.slot, editor.variantId);
      setCampaignEditor((current) =>
        current?.key === editor.key ? { ...current, units, loading: false, error: null } : current,
      );
    } catch (error) {
      const message = errorText(error);
      setCampaignEditor((current) =>
        current?.key === editor.key ? { ...current, loading: false, error: message } : current,
      );
      app.notify("error", message);
    }
  }

  function retryCampaign(): void {
    if (!campaignEditor) return;
    const editor = { ...campaignEditor, loading: true, error: null };
    setCampaignEditor(editor);
    void loadCampaignUnits(editor);
  }

  function updateCampaignDraft(unitId: string, button: string, combo: string): void {
    const id = unitId + "/" + button;
    setCampaignEditor((current) =>
      current ? { ...current, draft: { ...current.draft, [id]: combo } } : current,
    );
  }

  async function saveCampaignTab(): Promise<boolean> {
    const editor = campaignEditor;
    if (!editor) return false;
    if (!lib.active) {
      app.notify("error", "未找到游戏热键档，无法写入");
      return false;
    }
    const changes = [];
    for (const unit of editor.units) {
      for (const command of unit.commands) {
        const id = command.button + "/" + unit.id;
        const base = lib.overrides[id] ?? lib.overrides[command.button] ?? fromSc2Combo(command.key);
        const display = editor.draft[unit.id + "/" + command.button];
        if (display === undefined || display === base) continue;
        changes.push({ section: "commands" as const, id, value: toSc2Combo(display) });
      }
    }
    if (changes.length === 0) {
      setCampaignEditor((current) => (current ? { ...current, draft: {} } : current));
      return true;
    }
    try {
      await api.updateHotkeyProfile(lib.active.path, changes);
      await lib.refresh();
      setCampaignEditor((current) =>
        current?.key === editor.key ? { ...current, draft: {}, error: null } : current,
      );
      app.notify("success", "已写回游戏热键档");
      return true;
    } catch (error) {
      app.notify("error", errorText(error));
      return false;
    }
  }

  function removeCommandKey(id: string, combo: string): void {
    const command = [...lib.units.flatMap((item) => item.commands), ...lib.globals].find(
      (item) => item.id === id,
    );
    const remaining = splitCombos(command?.hotkey ?? "").filter((item) => item !== combo);
    writeHotkey(id, joinCombos(remaining));
  }

  function toggleCommandQuickCast(id: string): void {
    const command = lib.units.flatMap((item) => item.commands).find((item) => item.id === id);
    const key = primaryCombo(command?.hotkey ?? "");
    if (!command || !key || key.includes("+")) return;
    const removing = lib.quickCast.keys.includes(key);
    void lib.setQuickCast(toggleQuickCastKey(lib.quickCast, key));
    app.notify("success", removing ? "已取消快捷施法：" + key : "已加入快捷施法：" + key);
  }

  function toggleKeyQuickCast(key: string): void {
    if (!key || key.includes("+")) return;
    const removing = lib.quickCast.keys.includes(key);
    void lib.setQuickCast(toggleQuickCastKey(lib.quickCast, key));
    app.notify("success", removing ? "已取消快捷施法：" + key : "已加入快捷施法：" + key);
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
  useHotkeys(
    "f2",
    () => {
      if (selectedId && !editingId) beginPrimaryEdit(selectedId);
    },
    { preventDefault: true },
    [selectedId, editingId],
  );

  return (
    <div className="page hotkeys">
      <HotkeysHeader
        onRefresh={() => void lib.refresh()}
        onGame={() => setGameOpen(true)}
        loading={lib.loading}
      />

      <div className="campaignbar">
        <span className="campaignbar__label">战役</span>
        <div className="campaignbar__field">
          <Select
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
            value={lib.active?.path ?? ""}
            options={lib.profiles.map((profile) => ({
              value: profile.path,
              label: (profile.account ? profile.account + " · " : "") + profile.name,
            }))}
            placeholder={lib.loading ? "读取中" : "未找到游戏热键档"}
            onChange={lib.selectProfile}
            ariaLabel="游戏热键档"
          />
        </div>
      </div>

      <HotkeysToolbar
        race={race}
        keyword={keyword}
        edited={lib.edited}
        conflicts={scopeConflicts.length}
        showSearch={race !== "global" && race !== "quickcast" && race !== "parsed"}
        searchRef={searchRef}
        onRace={pickRace}
        onKeyword={setKeyword}
      />

      <>
      {race === "global" && (
        <div className="ct">
          <div className="ct__body">
            <aside className="ct__rail">
              <span className="ct__rail-title">分组</span>
              <div className="ct__units">
                <button type="button" className="ct__unit ct__unit--on">
                  <span className="ct__unit-name">全局热键</span>
                  <span className="ct__unit-meta">{lib.globals.length}</span>
                </button>
              </div>
            </aside>

            <CommandEditor
              name={selectedGlobal?.name}
              id={selectedGlobal?.id}
              combos={splitCombos(selectedGlobal?.hotkey ?? "")}
              quickCastKeys={lib.quickCast.keys}
              showQuickCast={false}
              showAppend={false}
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
                commands={lib.globals}
                selectedId={selectedGlobalId}
                conflictIds={conflictIds}
                onSelect={setSelectedGlobalId}
              />
            </div>
          </div>
        </div>
      )}

      {race === "quickcast" && (
        <section className="hotkeys__stage">
          <QuickCastPanel
            units={lib.units}
            keys={lib.quickCast.keys}
            onRemove={removeQuickCastKey}
            onClear={clearQuickCast}
          />
        </section>
      )}

      {race === "parsed" && (
        <section className="hotkeys__stage">
          {campaignEditor ? (
            <CampaignTabView
              tab={campaignEditor}
              onDraft={updateCampaignDraft}
              onSave={saveCampaignTab}
              onRetry={retryCampaign}
              quickCastKeys={lib.quickCast.keys}
              onQuickCast={toggleKeyQuickCast}
              overrides={lib.overrides}
            />
          ) : (
            <div className="ct">
              <div className="ct__card ct__card--empty">
                先在顶部选择战役，再查看或修改它的专有快捷键。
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
                        onClick={() => pickUnit(item.id)}
                      >
                        <span className="ct__unit-name">{item.name}</span>
                        <span className="ct__unit-meta">{item.commands.length}</span>
                      </button>
                    ))
                  )}
                </div>
              </aside>

              <CommandEditor
                name={selectedCommand?.name}
                id={selectedCommand?.id}
                combos={splitCombos(selectedCommand?.hotkey ?? "")}
                quickCastKeys={lib.quickCast.keys}
                showQuickCast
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
          onClose={() => {
            setGameOpen(false);
            void lib.refresh();
          }}
        />
      )}
    </div>
  );
}
