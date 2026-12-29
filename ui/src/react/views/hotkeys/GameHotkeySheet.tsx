import { useEffect, useMemo, useState } from "react";

import { useHotkeyProfile } from "./useHotkeyProfile";
import type { HotkeyEntry, HotkeyProfileInfo } from "../../../api/types";
import { Button, Sheet } from "../../ui";
import { KeyCaps } from "./KeyCaps";
import { Recorder } from "./Recorder";
import { fromSc2Combo, primaryCombo, toSc2Combo } from "./format";
import { useKeyCapture } from "./useKeyCapture";
import "./game-hotkey.css";

const SECTION_LABEL: Record<string, string> = {
  hotkeys: "热键",
  commands: "命令",
  settings: "设置",
};

function entryKey(entry: HotkeyEntry): string {
  return entry.section + "\u0000" + entry.id;
}

/** 原值里的备用键（显示形式）。 */
function extraKeys(value: string): string[] {
  return value
    .split(",")
    .slice(1)
    .map((part) => fromSc2Combo(part.trim()))
    .filter(Boolean);
}

/** 保留原值里的备用键，只替换主键。 */
function alternates(value: string): string {
  const parts = value
    .split(",")
    .map((part) => part.trim())
    .filter(Boolean);
  return parts
    .slice(1)
    .map((part) => "," + part)
    .join("");
}

function displays(entries: HotkeyEntry[]): Record<string, string> {
  const map: Record<string, string> = {};
  for (const entry of entries) map[entryKey(entry)] = primaryCombo(fromSc2Combo(entry.value));
  return map;
}

/** 读取游戏目录里的 `.SC2Hotkeys`，逐行改键后按行写回。 */
export function GameHotkeySheet({
  notify,
  onPending,
  onClose,
}: {
  notify: (kind: "info" | "success" | "error", text: string) => void;
  onClose: () => void;
  onPending: (pending?: { path: string; changes: HotkeyEntry[] }) => void;
}) {
  const { profiles, target, active, entries, ready, loading, saving, selectProfile, writeChanges } =
    useHotkeyProfile(notify, false);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const original = useMemo(() => displays(entries), [entries]);
  const [editing, setEditing] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return needle
      ? profiles.filter((profile) =>
          (profile.name + " " + profile.account + " " + profile.path).toLowerCase().includes(needle),
        )
      : profiles;
  }, [profiles, query]);

  const capture = useKeyCapture(
    (combo) => {
      if (!editing || !ready) return;
      setDraft((current) => ({ ...current, [editing]: combo }));
      setEditing(null);
    },
    () => setEditing(null),
  );

  const changed = useMemo(() => entries.filter((entry) => {
    const key = entryKey(entry);
    return draft[key] !== undefined && draft[key] !== original[key];
  }).map((entry) => ({
    section: entry.section, id: entry.id,
    value: toSc2Combo(draft[entryKey(entry)]) + alternates(entry.value),
  })), [entries, draft, original]);
  useEffect(() => {
    onPending(active && changed.length ? { path: active.path, changes: changed } : undefined);
  }, [active, changed, onPending]);

  function open(profile: HotkeyProfileInfo): void {
    if (saving || active?.path === profile.path) return;
    if (changed.length && !window.confirm("当前热键档有未保存的修改，确定放弃并切换？")) return;
    setEditing(null);
    capture.cancel();
    setDraft({});
    selectProfile(profile.path);
  }

  async function save(): Promise<void> {
    if (!active || !ready || editing || !changed.length) return;
    if (await writeChanges(changed)) {
      setDraft({});
      notify("success", "已写回 " + active.name);
    }
  }

  function close() {
    if (saving || (changed.length && !window.confirm("取消未保存的热键档修改并关闭？"))) return;
    onClose();
  }

  return (
    <Sheet
      title="游戏热键档 · 共用按键"
      className="gh-sheet"
      onClose={close}
      actions={
        <>
          <Button variant="text" disabled={saving} onClick={close}>
            取消
          </Button>
          <Button
            variant="primary"
            loading={saving}
            disabled={!ready || !!editing || changed.length === 0}
            onClick={() => void save()}
          >
            保存
          </Button>
        </>
      }
    >
      <div className="gh">
        <aside className="gh__list">
          <input
            className="gh__search"
            type="search"
            value={query}
            placeholder="搜索热键档"
            onChange={(event) => setQuery(event.target.value)}
          />
          <div className="gh__profiles">
            {profiles.length === 0 ? (
              <p className="gh__empty">未找到热键档</p>
            ) : filtered.length === 0 ? (
              <p className="gh__empty">无匹配热键档</p>
            ) : (
              filtered.map((profile) => (
              <button
                key={profile.path}
                type="button"
                className={"gh__profile" + (target?.path === profile.path ? " gh__profile--on" : "")}
                disabled={saving}
                onClick={() => open(profile)}
              >
                <span className="gh__name">{profile.name}</span>
                <span className="gh__account">{profile.account ?? "离线"}
                  {profile.current && (profiles.filter((p) => p.current).length === 1 ? " · 游戏当前" : profile.preferred ? " · 同名档 · 自动加载" : " · 同名档")}
                </span>
              </button>
              ))
            )}
          </div>
        </aside>

        <section className="gh__main">
          {!target ? (
            <p className="gh__empty">选择左侧热键档</p>
          ) : loading ? (
            <p className="gh__empty">读取中</p>
          ) : !active ? (
            <p className="gh__empty">读取失败，请重新选择热键档</p>
          ) : (
            <>
              {editing ? (
                <Recorder
                  live={capture.live}
                  onCancel={() => {
                    setEditing(null);
                    capture.cancel();
                  }}
                />
              ) : null}
              <div className="gh__rows">
                {entries.map((entry) => {
                  const key = entryKey(entry);
                  const display = draft[key] ?? original[key];
                  const extras = extraKeys(entry.value);
                  const edited = display !== original[key];
                  return (
                    <div className="gh__row" key={key}>
                      <span className="gh__section">{SECTION_LABEL[entry.section] ?? entry.section}</span>
                      <code className="gh__id">{entry.id}</code>
                      {edited && <span className="gh__changed">已改</span>}
                      <button
                        className="gh__key"
                        disabled={!ready || (entry.section !== "commands" && entry.section !== "hotkeys")}
                        type="button"
                        onClick={() => {
                          setEditing(key);
                          capture.begin();
                        }}
                      >
                        <KeyCaps combo={display} />
                        {extras.length > 0 && <span className="gh__alt">, {extras.join(", ")}</span>}
                      </button>
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </section>
      </div>
    </Sheet>
  );
}
