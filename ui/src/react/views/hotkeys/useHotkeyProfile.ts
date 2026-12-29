import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { CampaignKeyTarget, HotkeyEntry, HotkeyProfileInfo } from "../../../api/types";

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
          // 文件修改时间不代表游戏正在使用它。同名账号档或内置方案需要用户选定目标。
          const matches = list.filter((item) => item.current);
          next = preferred.current
            ? list.find((item) => item.path === preferred.current)
            : matches.length === 1 ? matches[0] : matches.find((p) => p.preferred)
              ?? (list.length === 1 && list[0].current == null ? list[0] : undefined);
          if (!next && list.length) notifyRef.current("info", preferred.current
            ? "原热键档已不存在，请重新选择"
            : matches.length > 1 ? "多个目录有同名热键档，请选择正在使用的账号或离线档" : "未匹配到游戏当前热键档，请手动选择");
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

  async function write(changes: HotkeyEntry[] | "restore", scope?: CampaignKeyTarget): Promise<boolean> {
    if (!loaded || current.current !== loaded || writing.current ||
        (changes !== "restore" && !changes.length)) return false;
    writing.current = true;
    setSaving(true);
    try {
      if (loaded.profile.current) {
        const matches = (await api.listHotkeyProfiles()).filter((p) => p.current);
        if (current.current !== loaded) return false;
        if (!matches.some((p) => p.path === loaded.profile.path) ||
            (matches.length > 1 && profiles.filter((p) => p.current).length === 1)) {
          notifyRef.current("error", "游戏当前热键档已变化或出现同名档。未写入，请刷新并核对账号。");
          return false;
        }
      }
      const entries = changes === "restore"
        ? await api.restoreHotkeyProfile(loaded.profile.path, loaded.entries, scope)
        : await api.updateHotkeyProfile(loaded.profile.path, changes, loaded.entries, scope);
      if (current.current !== loaded) return false;
      if (scope && loaded.profile.current && profiles.filter((p) => p.current).length > 1) {
        setProfiles((list) => list.map((p) => ({ ...p, preferred: p.path === loaded.profile.path })));
      }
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
      if (!profile) return;
      if (profile.current === false) {
        notifyRef.current("info", "这份档案未被游戏选用。保存后需在星际争霸 II 中选用该档案。");
      }
      void load(profile);
    },
    writeChanges: (changes: HotkeyEntry[], scope?: CampaignKeyTarget) => write(changes, scope),
    restore: (scope: CampaignKeyTarget) => write("restore", scope),
  };
}
