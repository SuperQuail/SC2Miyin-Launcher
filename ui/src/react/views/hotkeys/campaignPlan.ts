import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import {
  binding, bindingIds, campaignConflicts, canConflict, commandId, mixedPairs, newConflicts, overrideValue, type Owner,
} from "./campaignBindings";
import { type Conflict, joinCombos, normalizeCombo, replaceCombo, splitCombos } from "./format";
import { isSharedOrder, type KeyProtection } from "./globalKeys";

type Values = Record<string, string>;
const alternate = (value: string) => splitCombos(value).slice(1).map(normalizeCombo).join(",");
export type RelatedCampaign = { label: string; units: CampaignUnit[] };
type Group = {
  id: string; owners: Owner[]; peers: Owner[]; mixed: Owner[]; campaigns: Set<string>;
  value: string; locked?: string; custom: boolean;
};
export type PlanRow = { id: string; unit: CampaignUnit; command: CampaignUnitCommand; before: string;
  after: string; uses: number; campaigns: string[]; custom: boolean; reason?: string };

function indexBindings(units: CampaignUnit[], overrides: Values, draft: Values) {
  const groups = new Map<string, Group>();
  const aliases = new Set<string>();
  for (const unit of units) {
    for (const command of unit.commands) {
      const [id, ...fallbacks] = bindingIds(unit.id, command);
      for (const fallback of fallbacks) if (fallback !== id) aliases.add(fallback);
      const value = binding(unit.id, command, overrides, draft);
      const group: Group = groups.get(id) ?? { id, owners: [], peers: [], mixed: [], campaigns: new Set(), value, custom: false };
      group.owners.push({ unit, command });
      group.custom ||= overrideValue(unit.id, command, overrides) !== undefined;
      if (group.value !== value) group.locked = "共用条目的原键不同";
      if (isSharedOrder(id)) group.locked = "保留通用命令";
      if (group.custom) group.locked = "保留已有改键";
      if (bindingIds(unit.id, command).some((key) => Object.hasOwn(draft, key))) group.locked = "保留手动草稿";
      groups.set(id, group);
    }
  }
  // 通用 ID 也可能被其他绑定的回退查找命中；写入它会连带修改那些命令。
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

function participants(pair: Conflict, byId: Map<string, CampaignUnit>): Owner[] {
  const owner = (scope: string, id: string) => {
    const unit = byId.get(scope)!;
    return { unit, command: unit.commands.find((c) => c.button === id)! };
  };
  const a = owner(pair.scope, pair.a.id);
  return pair.b.global ? [a] : [owner(pair.otherScope ?? pair.scope, pair.b.id), a];
}

function replacement(
  group: Group, duplicate: string, overrides: Values, draft: Values, protection: KeyProtection,
) {
  const keys = splitCombos(draft[group.id] ?? group.value);
  const index = keys.findIndex((key) => normalizeCombo(key) === duplicate);
  if (index < 0) return;
  const used = new Set(keys.map(normalizeCombo));
  for (const { unit, command } of group.owners.concat(group.peers)) {
    for (const other of unit.commands) {
      if (!canConflict(unit.id, command, other, true)) continue;
      for (const key of splitCombos(binding(unit.id, other, overrides, draft))) used.add(normalizeCombo(key));
    }
  }
  for (const { unit, command } of group.mixed) {
    for (const key of splitCombos(binding(unit.id, command, overrides, draft))) used.add(normalizeCombo(key));
  }
  // 优先选容易记住的技能首字母，再尝试左手附近的键。与按钮所在格位无关。
  const initial = group.owners[0].command.button.replace(/^(Train|Build|Research|Upgrade)/, "")[0];
  const choices = (initial?.toUpperCase() ?? "") + "QERFTGZXCVBDWHYUASMPJKNILO";
  const available = [...choices].find((key) => /^[A-Z]$/.test(key) &&
    !protection.reserved.has(normalizeCombo(key)) && !used.has(normalizeCombo(key)));
  if (available) return joinCombos(replaceCombo(keys, index, available));
}

/** 智能解决只替换冲突组合。全局键只能作为约束，不能成为写入目标。 */
export function planBindings(
  units: CampaignUnit[], overrides: Values, draft: Values, protection: KeyProtection,
  related: RelatedCampaign[] = [],
) {
  const groups = indexBindings(units, overrides, draft);
  protectRelated(groups, related, overrides, draft);
  // 即使两个技能现在不同键，也不能把同屏的另一个技能键分配给它。
  for (const scope of [units, ...related.map((r) => r.units)]) {
    for (const [a, b] of mixedPairs(scope)) {
      groups.get(commandId(a.unit.id, a.command))?.mixed.push(b);
      groups.get(commandId(b.unit.id, b.command))?.mixed.push(a);
    }
  }
  const byId = new Map(units.map((u) => [u.id, u]));
  const before = campaignConflicts(units, overrides, draft, protection);
  const proposed: Values = Object.assign(Object.create(null), draft);
  const reasons = new Map<string, string>();
  const sides = (pair: Conflict) => participants(pair, byId).map(({ unit, command }) => ({
    unit, command, group: groups.get(commandId(unit.id, command))!,
  }));
  for (const pair of before) {
    const key = normalizeCombo(pair.hotkey);
    const candidates = sides(pair).sort(({ group: a }, { group: b }) =>
      a.campaigns.size - b.campaigns.size || a.owners.length - b.owners.length);
    // 共用条目可能已在上一个单位中解决。
    if (!candidates.every(({ unit, command }) =>
      splitCombos(binding(unit.id, command, overrides, proposed)).some((x) => normalizeCombo(x) === key))) continue;
    for (const { group } of candidates) {
      if (group.locked) continue;
      const next = replacement(group, key, overrides, proposed, protection);
      if (!next) continue;
      proposed[group.id] = next;
      break;
    }
  }

  // 不能把原有的全局键或快捷施法键当作备用键夹带进新绑定。
  for (const [id, value] of Object.entries(proposed)) {
    if (!Object.hasOwn(draft, id) && splitCombos(value).some((k) => protection.reserved.has(normalizeCombo(k)))) {
      delete proposed[id];
      reasons.set(id, "保留原键，避免占用全局键或快捷施法键");
    }
  }

  // 撤回一项可能使原键与另一项相撞。检查共用该绑定的全部战役。
  const scopes = [
    { units, byId, before },
    ...related.filter((peer) => peer.units.length).map((peer) => ({
      units: peer.units, byId: new Map(peer.units.map((u) => [u.id, u])),
      before: campaignConflicts(peer.units, overrides, draft, protection),
    })),
  ];
  let after = before;
  for (;;) {
    let unsafe = false;
    let removed = false;
    for (const scope of scopes) {
      const next = campaignConflicts(scope.units, overrides, proposed, protection);
      if (scope.units === units) after = next;
      for (const pair of newConflicts(next, scope.before)) {
        unsafe = true;
        for (const { unit, command } of participants(pair, scope.byId)) {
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
  for (const pair of after) for (const { group } of sides(pair)) {
    if (!reasons.has(group.id)) reasons.set(group.id, group.locked ?? "没有空闲字母键");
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
