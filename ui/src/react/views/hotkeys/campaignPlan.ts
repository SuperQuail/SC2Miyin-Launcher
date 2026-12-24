import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import { binding, bindingIds, campaignConflicts, canConflict, commandId, newConflicts, overrideValue } from "./campaignBindings";
import { type Conflict, joinCombos, normalizeCombo, replaceCombo, splitCombos } from "./format";

export const GRID_KEYS = "QWERTASDFGZXCVB";
type Values = Record<string, string>;
const alternate = (value: string) => splitCombos(value).slice(1).map(normalizeCombo).join(",");
type Owner = { unit: CampaignUnit; command: CampaignUnitCommand };
export type RelatedCampaign = { label: string; units: CampaignUnit[] };
type Group = {
  id: string; owners: Owner[]; peers: Owner[]; campaigns: Set<string>;
  value: string; locked?: string; custom: boolean;
};
export type PlanMode = "smart" | "grid";
export type PlanRow = { id: string; unit: CampaignUnit; command: CampaignUnitCommand; before: string;
  after: string; uses: number; campaigns: string[]; custom: boolean; reason?: string };

function indexBindings(units: CampaignUnit[], overrides: Values, draft: Values, replaceCustom: boolean) {
  const groups = new Map<string, Group>();
  const aliases = new Set<string>();
  for (const unit of units) {
    for (const command of unit.commands) {
      const [id, ...fallbacks] = bindingIds(unit.id, command);
      for (const fallback of fallbacks) if (fallback !== id) aliases.add(fallback);
      const value = binding(unit.id, command, overrides, draft);
      const group: Group = groups.get(id) ?? { id, owners: [], peers: [], campaigns: new Set(), value, custom: false };
      group.owners.push({ unit, command });
      group.custom ||= overrideValue(unit.id, command, overrides) !== undefined;
      if (group.value !== value) group.locked = "共用条目的原键不同";
      if (!replaceCustom && group.custom) group.locked = "保留已有改键";
      if (bindingIds(unit.id, command).some((key) => Object.hasOwn(draft, key))) group.locked = "保留手动草稿";
      groups.set(id, group);
    }
  }
  // 一个通用 ID 还可能被旧档案当作其他绑定的回退值。写入它会连带修改那些命令。
  for (const id of aliases) {
    const group = groups.get(id);
    if (group) group.locked = "其他命令也按此名称读取";
  }
  return groups;
}

// 同一份 .SC2Hotkeys 跨战役共用。其他战役只限制候选键，不能在这里改它们独有的条目。
function protectRelated(groups: Map<string, Group>, related: RelatedCampaign[], overrides: Values, draft: Values) {
  for (const { label, units } of related) {
    for (const unit of units) for (const command of unit.commands) {
      const [id, ...fallbacks] = bindingIds(unit.id, command);
      for (const fallback of fallbacks) {
        const alias = groups.get(fallback);
        if (alias && id !== fallback) alias.locked = "其他战役也按此名称读取";
      }
      const group = groups.get(id);
      if (!group) continue;
      group.peers.push({ unit, command });
      group.campaigns.add(label);
      if (!Object.hasOwn(overrides, id) && overrideValue(unit.id, command, overrides) !== undefined) {
        group.locked = "保留其他战役的已有改键";
      }
      const other = binding(unit.id, command, overrides, draft);
      if (alternate(other) !== alternate(group.value)) group.locked = "其他战役的备用键不同";
    }
  }
}

function gridKey(group: Group, all = false) {
  const owners = all ? group.owners.concat(group.peers) : group.owners;
  const slots = new Set(owners.flatMap(({ command }) =>
    command.positions?.length ? command.positions.map((p) => p.slot) : [command.slot]));
  return slots.size === 1 ? GRID_KEYS[group.owners[0].command.slot] : undefined;
}

function replacement(group: Group, duplicate: string, overrides: Values, draft: Values) {
  const keys = splitCombos(draft[group.id] ?? group.value);
  const index = keys.findIndex((key) => normalizeCombo(key) === duplicate);
  if (index < 0) return;
  const used = new Set(keys.map(normalizeCombo));
  for (const { unit, command } of group.owners.concat(group.peers)) {
    for (const other of unit.commands) {
      if (!canConflict(unit.id, command, other)) continue;
      for (const key of splitCombos(binding(unit.id, other, overrides, draft))) used.add(normalizeCombo(key));
    }
  }
  const choices = (gridKey(group) ?? "") + GRID_KEYS + "YUIOPHJKLNM";
  const available = [...choices].find((key) => !used.has(normalizeCombo(key)));
  if (available) return joinCombos(replaceCombo(keys, index, available));
}

/** 先形成独立方案。只改一个冲突组合，网格模式也保留其他备用键。 */
export function planBindings(
  mode: PlanMode, units: CampaignUnit[], overrides: Values, draft: Values, replaceCustom = false,
  related: RelatedCampaign[] = [],
) {
  const groups = indexBindings(units, overrides, draft, mode === "grid" && replaceCustom);
  protectRelated(groups, related, overrides, draft);
  const byId = new Map(units.map((u) => [u.id, u]));
  const before = campaignConflicts(units, overrides, draft);
  const proposed: Values = Object.assign(Object.create(null), draft);
  const reasons = new Map<string, string>();
  const sides = (pair: Conflict) => {
    const unit = byId.get(pair.scope)!;
    return [pair.b, pair.a].map(({ id }) => {
      const command = unit.commands.find((c) => c.button === id)!;
      return groups.get(commandId(unit.id, command))!;
    });
  };
  if (mode === "smart") {
    for (const pair of before) {
      const key = normalizeCombo(pair.hotkey);
      const candidates = sides(pair).sort((a, b) =>
        a.campaigns.size - b.campaigns.size || a.owners.length - b.owners.length);
      // 共用条目可能已在上一个单位中解决。
      const unit = byId.get(pair.scope)!;
      if (![pair.a, pair.b].every((side) => {
        const command = unit.commands.find((c) => c.button === side.id)!;
        return splitCombos(binding(unit.id, command, overrides, proposed)).some((x) => normalizeCombo(x) === key);
      })) continue;
      for (const group of candidates) {
        if (group.locked) continue;
        const next = replacement(group, key, overrides, proposed);
        if (!next) continue;
        proposed[group.id] = next;
        break;
      }
    }
  } else {
    for (const group of groups.values()) {
      const key = gridKey(group, true);
      const reason = group.locked ?? (!key ? (gridKey(group) ? "其他战役的格位不同" : "同一绑定占用多个格位") : undefined);
      if (reason || !key) {
        reasons.set(group.id, reason ?? "没有可用格位");
        continue;
      }
      const next = joinCombos(replaceCombo(splitCombos(group.value), 0, key));
      if (next !== group.value) proposed[group.id] = next;
    }
  }

  // 先整体换位，再检查被保留的自定义键和备用键。撤回一项可能使原键与另一项相撞。
  const scopes = [
    { units, byId, before },
    ...related.filter((peer) => peer.units.length).map((peer) => ({
      units: peer.units, byId: new Map(peer.units.map((u) => [u.id, u])),
      before: campaignConflicts(peer.units, overrides, draft),
    })),
  ];
  let after = before;
  for (;;) {
    let unsafe = false;
    let removed = false;
    for (const scope of scopes) {
      const next = campaignConflicts(scope.units, overrides, proposed);
      if (scope.units === units) after = next;
      for (const pair of newConflicts(next, scope.before)) {
        unsafe = true;
        const unit = scope.byId.get(pair.scope)!;
        for (const side of [pair.b, pair.a]) {
          const command = unit.commands.find((c) => c.button === side.id)!;
          const id = commandId(unit.id, command);
          if (!Object.hasOwn(proposed, id) || Object.hasOwn(draft, id)) continue;
          if (splitCombos(binding(unit.id, command, overrides, draft))
            .some((part) => normalizeCombo(part) === normalizeCombo(pair.hotkey))) continue;
          delete proposed[id];
          reasons.set(id, scope.units === units ? "保留原键以避免新增冲突" : "避免给其他战役新增冲突");
          removed = true;
          break;
        }
      }
    }
    if (!unsafe) break;
    if (!removed) {
      // 遇到未识别的别名关系时，保留原草稿，避免将意外冲突写回。
      for (const id of Object.keys(proposed)) {
        if (Object.hasOwn(draft, id)) continue;
        delete proposed[id];
        reasons.set(id, "保留原键以避免新增冲突");
      }
      after = before;
      break;
    }
  }
  if (mode === "smart") {
    for (const pair of after) for (const group of sides(pair)) {
      reasons.set(group.id, group.locked ?? "没有空闲字母键");
    }
  }
  const changes: PlanRow[] = [];
  const skipped: PlanRow[] = [];
  for (const group of groups.values()) {
    const { id, owners, custom, value } = group;
    const next = proposed[id] ?? value;
    const row = { ...owners[0], id, uses: owners.length, campaigns: [...group.campaigns], before: value, after: next, custom };
    if (next !== value) changes.push(row);
    if (reasons.has(id)) skipped.push({ ...row, reason: reasons.get(id) });
  }
  return { before, after, changes, skipped, draft: proposed };
}
