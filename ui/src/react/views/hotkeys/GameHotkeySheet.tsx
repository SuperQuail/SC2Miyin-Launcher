import { useEffect, useMemo, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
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
  onClose,
}: {
  notify: (kind: "info" | "success" | "error", text: string) => void;
  onClose: () => void;
}) {
  const [profiles, setProfiles] = useState<HotkeyProfileInfo[]>([]);
  const [selected, setSelected] = useState<HotkeyProfileInfo | null>(null);
  const [entries, setEntries] = useState<HotkeyEntry[]>([]);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [original, setOriginal] = useState<Record<string, string>>({});
  const [editing, setEditing] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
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
      if (!editing) return;
      setDraft((current) => ({ ...current, [editing]: combo }));
      setEditing(null);
    },
    () => setEditing(null),
  );

  useEffect(() => {
    let alive = true;
    void api.listHotkeyProfiles().then(
      (list) => {
        if (alive) setProfiles(list);
      },
      (error: unknown) => notify("error", errorText(error)),
    );
    return () => {
      alive = false;
    };
  }, [notify]);

  async function open(profile: HotkeyProfileInfo): Promise<void> {
    setSelected(profile);
    setLoading(true);
    setEditing(null);
    capture.cancel();
    try {
      const list = await api.readHotkeyProfile(profile.path);
      setEntries(list);
      setDraft(displays(list));
      setOriginal(displays(list));
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setLoading(false);
    }
  }

  const changed = useMemo(
    () => entries.filter((entry) => draft[entryKey(entry)] !== original[entryKey(entry)]),
    [entries, draft, original],
  );

  async function save(): Promise<void> {
    if (!selected || changed.length === 0) {
      onClose();
      return;
    }
    setSaving(true);
    try {
      const changes = changed.map((entry) => {
        const display = draft[entryKey(entry)] ?? "";
        return {
          section: entry.section,
          id: entry.id,
          value: display ? toSc2Combo(display) + alternates(entry.value) : "",
        };
      });
      const updated = await api.updateHotkeyProfile(selected.path, changes);
      setEntries(updated);
      setDraft(displays(updated));
      setOriginal(displays(updated));
      notify("success", "已写回 " + selected.name);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Sheet
      title="游戏热键档"
      className="gh-sheet"
      onClose={onClose}
      actions={
        <>
          <Button variant="text" onClick={onClose}>
            取消
          </Button>
          <Button
            variant="primary"
            loading={saving}
            disabled={!selected || changed.length === 0}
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
                className={"gh__profile" + (selected?.path === profile.path ? " gh__profile--on" : "")}
                onClick={() => void open(profile)}
              >
                <span className="gh__name">{profile.name}</span>
                <span className="gh__account">{profile.account ?? "离线"}</span>
              </button>
              ))
            )}
          </div>
        </aside>

        <section className="gh__main">
          {!selected ? (
            <p className="gh__empty">选择左侧热键档</p>
          ) : loading ? (
            <p className="gh__empty">读取中</p>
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
                  const display = draft[key] ?? "";
                  const extras = extraKeys(entry.value);
                  const edited = display !== original[key];
                  return (
                    <div className="gh__row" key={key}>
                      <span className="gh__section">{SECTION_LABEL[entry.section] ?? entry.section}</span>
                      <code className="gh__id">{entry.id}</code>
                      {edited && <span className="gh__changed">已改</span>}
                      <button
                        className="gh__key"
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
