import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { HotkeyEntry, HotkeyProfileInfo } from "../../../api/types";

type Notify = (kind: "info" | "success" | "error", text: string) => void;
type Loaded = { profile: HotkeyProfileInfo; entries: HotkeyEntry[] };

const EMPTY: HotkeyEntry[] = [];

/** 选择项可以先高亮，只有同一次读取返回的路径和条目一起就绪后才允许编辑。 */
export function useHotkeyProfile(notify: Notify, autoSelect: boolean) {
  const [profiles, setProfiles] = useState<HotkeyProfileInfo[]>([]);
  const [target, setTarget] = useState<HotkeyProfileInfo | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const preferred = useRef<string>();
  const latest = useRef(0);
  const current = useRef<Loaded | null>(null);
  const writing = useRef(false);
  const notifyRef = useRef(notify);
  notifyRef.current = notify;

  const load = useCallback(async (profile?: HotkeyProfileInfo) => {
    if (writing.current) return;
    const request = ++latest.current;
    current.current = null;
    setLoaded(null);
    setLoading(true);
    if (profile) {
      preferred.current = profile.path;
      setTarget(profile);
    }
    try {
      let next = profile;
      if (!next) {
        const list = await api.listHotkeyProfiles();
        if (request !== latest.current) return;
        setProfiles(list);
        if (autoSelect) {
          // 只在首次打开时自动选最近修改的档。刷新不能偷偷换到另一个账号。
          next = preferred.current
            ? list.find((item) => item.path === preferred.current)
            : [...list].sort((a, b) => b.modified - a.modified)[0];
          if (next) preferred.current = next.path;
          else if (preferred.current) notifyRef.current("info", "原热键档已不存在，请重新选择");
        }
        setTarget(next ?? null);
      }
      if (!next) return;
      const entries = await api.readHotkeyProfile(next.path);
      if (request !== latest.current) return;
      current.current = { profile: next, entries };
      setLoaded(current.current);
    } catch (error) {
      if (request === latest.current) notifyRef.current("error", errorText(error));
    } finally {
      if (request === latest.current) setLoading(false);
    }
  }, [autoSelect]);

  useEffect(() => {
    void load();
    return () => {
      latest.current++;
      current.current = null;
    };
  }, [load]);

  async function write(changes: HotkeyEntry[] | "restore"): Promise<boolean> {
    if (!loaded || current.current !== loaded || writing.current ||
        (changes !== "restore" && !changes.length)) return false;
    writing.current = true;
    setSaving(true);
    try {
      const entries = changes === "restore"
        ? await api.restoreHotkeyProfile(loaded.profile.path, loaded.entries)
        : await api.updateHotkeyProfile(loaded.profile.path, changes, loaded.entries);
      if (current.current !== loaded) return false;
      current.current = { profile: loaded.profile, entries };
      setLoaded(current.current);
      return true;
    } catch (error) {
      notifyRef.current("error", errorText(error));
      return false;
    } finally {
      writing.current = false;
      setSaving(false);
    }
  }

  return {
    profiles, target, loading, saving,
    active: loaded?.profile ?? null,
    entries: loaded?.entries ?? EMPTY,
    ready: !!loaded && !saving,
    refresh: () => load(),
    selectProfile: (path: string) => {
      const profile = profiles.find((item) => item.path === path);
      if (profile) void load(profile);
    },
    writeChanges: (changes: HotkeyEntry[]) => write(changes),
    restore: () => write("restore"),
  };
}
