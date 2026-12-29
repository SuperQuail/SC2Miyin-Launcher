import { useEffect, useMemo, useState } from "react";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { CampaignKeyView, HotkeyEntry } from "../../../api/types";
import type { CampaignTab } from "./CampaignTabView";
import { commandId } from "./campaignBindings";
import { isSharedOrder } from "./globalKeys";
import { fromSc2Combo } from "./format";

type Loaded = {
  path: string;
  key: string;
  entries: HotkeyEntry[];
  settings?: CampaignKeyView;
  error?: string;
};

/** 只加载当前版本保存过的覆盖。旧账号、旧版本或上次保存前的响应不能成为写入依据。 */
export function useCampaignBindings(
  editor: CampaignTab | null, path: string | undefined, entries: HotkeyEntry[], base: Record<string, string>,
) {
  const [loaded, setLoaded] = useState<Loaded>();
  const [retry, setRetry] = useState(0);
  const slot = editor?.slot, variant = editor?.variantId, key = editor?.key;
  useEffect(() => {
    if (!slot || !variant || !key || !path) {
      setLoaded(undefined);
      return;
    }
    let current = true;
    void api.readCampaignBindings(path, slot, variant).then((settings) => {
      if (!current) return;
      if (JSON.stringify(settings.entries) !== JSON.stringify(entries)) {
        throw new Error("共用热键档已变化，请刷新快捷键页面");
      }
      setLoaded({ path, key, entries, settings });
    }).catch((error) => {
      if (current) setLoaded({ path, key, entries, error: errorText(error) });
    });
    return () => { current = false; };
  }, [slot, variant, key, path, entries, retry]);

  const data = loaded && loaded.path === path && loaded.key === key && loaded.entries === entries ? loaded : undefined;
  const settings = data?.settings;
  const overrides = useMemo(() => {
    if (!settings) return base;
    const effective: Record<string, string> = Object.assign(Object.create(null), base);
    for (const [id, value] of Object.entries(settings.bindings)) {
      if (value === null) delete effective[id];
      else effective[id] = fromSc2Combo(value);
    }
    return effective;
  }, [base, settings]);

  return {
    overrides, settings, error: data?.error, loading: !!key && !!path && !data,
    target: settings && slot && variant ? { slot, variant_id: variant, revision: settings.revision } : undefined,
    reload: () => { setLoaded(undefined); setRetry((n) => n + 1); },
  };
}

/** 在本版本生效期间，识别玩家从客户端新增的战役专有改键。基础指令和不确定的命令不接管。 */
export function observedCommands(tab: CampaignTab) {
  const ids = new Set<string>();
  for (const unit of tab.units) {
    for (const command of unit.commands) {
      if (!command.source || command.source === "unknown" || command.uncertain_binding ||
          !command.positions?.some((p) => p.action && !p.stock && !p.review && !p.inherit)) continue;
      const id = commandId(unit.id, command);
      if (!isSharedOrder(id)) ids.add(id);
    }
  }
  return ids.size ? { local_ids: [...ids] } : {};
}
