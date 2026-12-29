import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import {
  binding, bindingIds, campaignIssues, canConflict, commandId, layoutUnits, mixedPairs, newConflicts,
  overrideValue, unitScope, unresolved, type Owner,
} from "./campaignBindings";
import { type Conflict, joinCombos, normalizeCombo, splitCombos } from "./format";
import { cover, type Edge } from "./conflictGraph";
import { isSharedOrder, type KeyProtection } from "./globalKeys";

type Values = Record<string, string>;
type Group = {
  id: string; owners: Owner[]; mixed: Owner[];
  value: string; locked?: string; custom: boolean; order: number;
};
export type PlanRow = { id: string; unit: CampaignUnit; command: CampaignUnitCommand; before: string;
  after: string; uses: number; custom: boolean; reason?: string };

function indexBindings(units: CampaignUnit[], overrides: Values, draft: Values) {
  const groups = new Map<string, Group>();
  const aliases = new Set<string>();
  for (const unit of units) {
    for (const command of unit.commands) {
      const [id, ...fallbacks] = bindingIds(unit.id, command);
      for (const fallback of fallbacks) if (fallback !== id) aliases.add(fallback);
      const value = binding(unit.id, command, overrides, draft);
      const group: Group = groups.get(id) ?? { id, owners: [], mixed: [], value, custom: false, order: groups.size };
      group.owners.push({ unit, command });
      group.custom ||= overrideValue(unit.id, command, overrides) !== undefined;
      if (command.positions?.every((p) => p.stock) && command.positions.length) group.locked = "保留游戏继承键";
      if (unresolved(command) || command.source === "unknown") group.locked = "显示条件或默认键待核对";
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

function participants(pair: Conflict, byId: Map<string, CampaignUnit>): Owner[] {
  const owner = (scope: string, id: string) => {
    const unit = byId.get(scope)!;
    return { unit, command: unit.commands.find((c) => c.button === id)! };
  };
  const a = owner(pair.scope, pair.a.id);
  return pair.b.global || pair.missing ? [a] : [owner(pair.otherScope ?? pair.scope, pair.b.id), a];
}

const idOf = ({ unit, command }: Owner) => commandId(unit.id, command);

// 缺键和冲突都使用同一张可共存关系图。未知位置只能减小候选集，不能触发分配。
function replacement(
  group: Group, targets: Conflict[], overrides: Values, draft: Values, protection: KeyProtection,
): { next: string; reason: string } | undefined {
  const keys = splitCombos(group.value);
  const duplicates = new Set(targets.map(({ hotkey }) => normalizeCombo(hotkey)));
  const used = new Set(keys.map(normalizeCombo));
  const reserved = new Set(protection.reserved);
  const avoid = (owner: Owner) => {
    const { unit, command } = owner;
    const value = binding(unit.id, command, overrides, draft);
    for (const key of splitCombos(value)) used.add(normalizeCombo(key));
    for (const key of splitCombos(command.declared_key ?? "")) used.add(normalizeCombo(key));
  };
  let preferred = "";
  for (const { unit, command } of group.owners) {
    const context = protection.context?.(unit.globals, draft);
    if (context) for (const key of context.reserved) reserved.add(key);
    for (const other of unit.commands) {
      if (canConflict(unit.id, command, other, true)) avoid({ unit, command: other });
    }
    // 同一个动作在其他环境中的手动键优先于字母提示，由后面的占用检查把关。
    const action = command.positions?.[0]?.action;
    if (action) for (const other of unit.commands) {
      if (other === command || other.positions?.[0]?.action !== action) continue;
      const custom = overrideValue(unit.id, other, overrides, draft);
      if (custom && /^[A-Za-z]$/.test(custom)) preferred += custom.toUpperCase();
    }
  }
  for (const owner of group.mixed) avoid(owner);
  const initial = group.owners[0].command.button.replace(/^(Train|Build|Research|Upgrade)/, "")[0];
  const mnemonic = initial?.toUpperCase() ?? "";
  const choices = preferred + (/^[QWERTASDFGZXCVB]$/.test(mnemonic) ? mnemonic : "") +
    "QERFTGZXCVBDWHYUASMPJKNILO";
  if (!keys.length && targets.some((c) => c.missing)) keys.push("");
  for (let index = 0; index < keys.length; index++) {
    if (!duplicates.has(normalizeCombo(keys[index]))) continue;
    const next = [...choices].find((key) => !reserved.has(normalizeCombo(key)) && !used.has(normalizeCombo(key)));
    if (!next) return;
    used.add(normalizeCombo(next));
    keys[index] = next;
  }
  // 不把原有的合法情境复用通过新写入的备用键带到别的关卡。
  if (!keys.length || keys.some((k) => !k || reserved.has(normalizeCombo(k)))) return;
  const reason = targets.some((c) => c.missing) ? "主动技能未指定默认键"
    : targets.some((c) => c.b.global) ? "避开全局键"
    : targets.some((c) => c.otherScope) ? "消除混编同屏冲突" : "消除同页同键冲突";
  return { next: joinCombos(keys), reason };
}

function indexScopes(units: CampaignUnit[]) {
  return new Map(units.map((u) => [unitScope(u), u]));
}

export function addedIssues(
  units: CampaignUnit[], overrides: Values, draft: Values, proposed: Values, protection: KeyProtection,
) {
  const before = campaignIssues(units, overrides, draft, protection);
  const after = campaignIssues(units, overrides, proposed, protection);
  return [...newConflicts(after.conflicts, before.conflicts), ...newConflicts(after.review, before.review)];
}

/** 顶点对应实际 Commands 条目，边对应同屏冲突。全局键、缺键都是单端边。 */
export function planBindings(
  units: CampaignUnit[], overrides: Values, draft: Values, protection: KeyProtection,
) {
  units = layoutUnits(units, protection.suffix);
  const byId = indexScopes(units);
  const original = campaignIssues(units, overrides, draft, protection);
  const before = original.conflicts;
  const groups = indexBindings(units, overrides, draft);
  const attempted = new Set(before.flatMap((pair) => participants(pair, byId).map(idOf)));
  const relevant = (a: Owner, b: Owner) => attempted.has(idOf(a)) || attempted.has(idOf(b));
  for (const [a, b] of mixedPairs(units, true, relevant)) {
    groups.get(idOf(a))?.mixed.push(b);
    groups.get(idOf(b))?.mixed.push(a);
  }
  const reasons = new Map<string, string>();
  const proposed: Values = Object.assign(Object.create(null), draft);
  const priority = (a: string, b: string) => {
    const x = groups.get(a)!, y = groups.get(b)!;
    return x.owners.length - y.owners.length || y.order - x.order;
  };
  const ids = (pair: Conflict) => participants(pair, byId).map(idOf);
  const edges: Edge[] = before.map((pair) => ({ pair, ids: ids(pair).filter((id) => !groups.get(id)!.locked) }));
  // 找不到安全键时锁定该端，重新选择另一端。每轮至少排除一个顶点或结束。
  for (;;) {
    const chosen = cover(edges, priority);
    const needed = new Map<string, Conflict[]>();
    for (const edge of edges) {
      const ends = edge.ids.filter((id) => chosen.has(id));
      if (ends.length !== 1) continue;
      const list = needed.get(ends[0]) ?? [];
      list.push(edge.pair);
      needed.set(ends[0], list);
    }
    for (const edge of edges) {
      const ends = edge.ids.filter((id) => chosen.has(id));
      if (ends.length !== 2) continue;
      const key = normalizeCombo(edge.pair.hotkey);
      const id = ends.find((id) => needed.get(id)?.some((c) => normalizeCombo(c.hotkey) === key))
        ?? ends.sort(priority)[0];
      needed.set(id, [...(needed.get(id) ?? []), edge.pair]);
    }
    const failed = new Set<string>();
    for (const [id, targets] of needed) {
      const result = replacement(groups.get(id)!, targets, overrides, proposed, protection);
      if (!result || !result.next || result.next === groups.get(id)!.value) {
        failed.add(id);
        groups.get(id)!.locked = "没有安全的空闲键，保留原设置";
        continue;
      }
      proposed[id] = result.next;
      reasons.set(id, result.reason);
    }
    if (!failed.size) break;
    for (const edge of edges) edge.ids = edge.ids.filter((id) => !failed.has(id));
    for (const id of chosen) delete proposed[id];
    reasons.clear();
  }

  // 新键出现明确冲突或新增待核对关系，都撤回对应改动。撤回会释放新键并恢复原键，需要循环复检。
  let after = before;
  while (reasons.size) {
    const unsafe = new Set<string>();
    const result = campaignIssues(units, overrides, proposed, protection);
    after = result.conflicts;
    const added = [...newConflicts(result.conflicts, original.conflicts),
      ...newConflicts(result.review, original.review)];
    for (const pair of added) {
      const changes = participants(pair, byId).map(idOf).filter((id) => reasons.has(id));
      for (const id of changes.length ? changes : reasons.keys()) unsafe.add(id);
    }
    if (!unsafe.size) break;
    for (const id of unsafe) {
      delete proposed[id];
      reasons.delete(id);
      groups.get(id)!.locked = "复检发现新的冲突或显示条件不明";
    }
    if (!reasons.size) after = before;
  }
  const remaining = new Set(after.flatMap(ids));
  const changes: PlanRow[] = [], skipped: PlanRow[] = [];
  for (const group of groups.values()) {
    const { id, owners, custom, value } = group;
    if (!reasons.has(id) && !remaining.has(id)) continue;
    const next = proposed[id] ?? value;
    const row = { ...owners[0], id, uses: owners.length, before: value, after: next, custom };
    if (reasons.has(id)) changes.push({ ...row, reason: reasons.get(id) });
    if (remaining.has(id)) skipped.push({ ...row, reason: group.locked ?? "没有安全的空闲键" });
  }
  return { before, after, changes, skipped, draft: proposed };
}
