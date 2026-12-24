import { useEffect, useState } from "react";
import { api } from "../../../api/bridge";
import type { CampaignTab } from "./CampaignTabView";
import { bindingIds, commandId } from "./campaignBindings";
import type { RelatedCampaign } from "./campaignPlan";

export type CampaignChoice = { value: string; label: string; slot: string; variantId: string };
type Result = { peers: RelatedCampaign[]; failed: string[] };

/** 只在预览批量方案时核对其他战役。保留可能共用条目的整张卡，用它检查相邻技能。 */
export function useRelatedCampaigns(tab: CampaignTab, choices: CampaignChoice[], enabled: boolean) {
  const [result, setResult] = useState<Result>({ peers: [], failed: [] });
  const [count, setCount] = useState(0);
  const total = enabled ? choices.filter((c) => c.value !== tab.key).length : 0;
  useEffect(() => {
    if (!total) return;
    let cancelled = false;
    let next = 0, finished = 0;
    const others = choices.filter((c) => c.value !== tab.key);
    const ids = new Set(tab.units.flatMap((u) => u.commands.map((c) => commandId(u.id, c))));
    const peers: RelatedCampaign[] = [], failed: string[] = [];
    setCount(0);
    async function worker() {
      while (!cancelled && next < others.length) {
        const { label, slot, variantId } = others[next++];
        try {
          const data = await api.listCampaignUnits(slot, variantId);
          if (cancelled) return;
          const units = data.filter((u) => u.commands.some((c) =>
            bindingIds(u.id, c).some((id) => ids.has(id))));
          if (units.length) peers.push({ label, units });
        } catch {
          failed.push(label);
        }
        if (cancelled) return;
        if (++finished === total) {
          peers.sort((a, b) => a.label.localeCompare(b.label));
          setResult({ peers, failed });
        }
        setCount(finished);
      }
    }
    void worker();
    void worker();
    return () => { cancelled = true; };
  }, [tab.key, tab.units, choices, total]);
  return { ...result, count, total, checking: count < total };
}
