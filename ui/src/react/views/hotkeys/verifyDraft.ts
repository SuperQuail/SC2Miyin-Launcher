import { api } from "../../../api/bridge";
import type { CampaignTab } from "./CampaignTabView";
import type { CampaignChoice } from "./useRelatedCampaigns";
import type { KeyProtection } from "./globalKeys";
import { commandId, relatedUnits } from "./campaignBindings";
import { addedIssues, planBindings, type RelatedCampaign } from "./campaignPlan";

/** 预览不是写入许可。保存时重新核实版本、合成清单、共享影响和当前档案。 */
export async function verifyDraft(
  editor: CampaignTab, campaigns: CampaignChoice[], overrides: Record<string, string>,
  protection: KeyProtection,
) {
  const ids = new Set(editor.planned);
  if (!ids.size) return;
  const units = await api.listCampaignUnits(editor.slot, editor.variantId);
  const shared = new Set(units.flatMap((u) => u.commands.map((c) => commandId(u.id, c))));
  const peers: RelatedCampaign[] = [];
  for (const choice of campaigns) {
    if (choice.value === editor.key) continue;
    const data = await api.listCampaignUnits(choice.slot, choice.variantId);
    const related = relatedUnits(data, shared);
    if (related.length) peers.push({ label: choice.label, units: related });
  }
  const manual = Object.fromEntries(Object.entries(editor.draft).filter(([id]) => !ids.has(id)));
  const plan = planBindings(units, overrides, manual, protection, peers);
  const fresh = new Map(plan.changes.map((row) => [row.id, row.after]));
  for (const id of ids) {
    if (!editor.draft[id] || editor.draft[id] !== fresh.get(id)) {
      throw new Error("热键或战役数据发生变化，已保留草稿。请刷新后重新预览智能方案。");
    }
  }
  // 数据变动后可能需要更多改动。单独复检玩家实际确认的子集，不能借用未确认的新方案。
  if ([units, ...peers.map((p) => p.units)].some((scope) =>
    addedIssues(scope, overrides, manual, editor.draft, protection).length > 0)) {
    throw new Error("此草稿会在当前关卡或共用条目中引入新问题，请重新预览。");
  }
}
