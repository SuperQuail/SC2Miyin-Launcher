import type { CampaignUnit } from "../../../api/types";
import type { Conflict } from "./format";
import { normalizeCombo } from "./format";

export type ConflictGroup = {
  first: Conflict;
  members: (Conflict["b"] & { scope: string })[];
  pairs: Conflict[];
};

/** 一张卡上四个同键按钮只展示一组。内部仍保留各条边，便于逐边复查。 */
export function groupConflicts(pairs: Conflict[], units?: CampaignUnit[]): ConflictGroup[] {
  const buckets = new Map<string, ConflictGroup[]>();
  const byScope = new Map(units?.map((u) => [u.scope ?? u.id, u]));
  function environment(pair: Conflict) {
    if (!pair.otherScope) return [pair.scope];
    const a = byScope.get(pair.scope), b = byScope.get(pair.otherScope);
    if (!a || !b) return [pair.scope, pair.otherScope];
    // 只合并已由检测器逐条证实、且地图交集相同的混编边。分组不能创造新的共存关系。
    const maps = a.maps?.length && b.maps?.length ? a.maps.filter((m) => b.maps!.includes(m)) : a.maps ?? b.maps;
    return [a.subgroup ?? a.id, "mixed", maps];
  }
  for (const pair of pairs) {
    const key = JSON.stringify([environment(pair), pair.card, pair.context,
      normalizeCombo(pair.hotkey), pair.missing, pair.review]);
    const groups = buckets.get(key) ?? [];
    const ends = [{ ...pair.a, scope: pair.scope },
      { ...pair.b, scope: pair.otherScope ?? pair.scope }];
    const matches = (a: ConflictGroup["members"][number], b: ConflictGroup["members"][number]) =>
      a.scope === b.scope && a.id === b.id && !!a.global === !!b.global;
    const linked = groups.filter((group) => group.members.some((item) => ends.some((end) => matches(item, end))));
    const group = linked[0] ?? { first: pair, pairs: [], members: [] };
    if (!linked.length) groups.push(group);
    for (const other of linked.slice(1)) {
      group.pairs.push(...other.pairs);
      group.members.push(...other.members);
      groups.splice(groups.indexOf(other), 1);
    }
    group.pairs.push(pair);
    for (const end of ends) if (!group.members.some((item) => matches(item, end))) group.members.push(end);
    buckets.set(key, groups);
  }
  const result = [...buckets.values()].flat();
  if (!units?.some((u) => u.scope)) return result;
  // 不同地图中确实相同的冲突只展示一次，保留所有原始边用于状态标记和复检。
  const merged = new Map<string, ConflictGroup>();
  for (const group of result) {
    const row = group.first;
    const members = group.members.map(({ scope, id, global }) => {
      if (global) return ["global", id];
      const unit = byScope.get(scope);
      const command = unit?.commands.find((c) => c.button === id);
      const pos = command?.positions?.find((p) => p.card === row.card);
      return [unit?.id ?? scope, id, command?.binding_id, pos?.action, pos?.slot];
    });
    const signature = JSON.stringify([row.card, row.context, row.missing, row.review, normalizeCombo(row.hotkey), members]);
    const existing = merged.get(signature);
    if (!existing) merged.set(signature, group);
    else existing.pairs.push(...group.pairs);
  }
  return [...merged.values()];
}

export type Edge = { ids: string[]; pair: Conflict };

/** 不可改的一端剔除后，单端边必须选中。独立连通分量分别求最少的写档条目。 */
export function cover(edges: Edge[], priority: (a: string, b: string) => number): Set<string> {
  const chosen = new Set(edges.filter((e) => e.ids.length === 1).map((e) => e.ids[0]));
  const neighbors = new Map<string, Set<string>>();
  for (const { ids } of edges) {
    if (ids.length !== 2 || ids.some((id) => chosen.has(id))) continue;
    for (const id of ids) {
      const next = neighbors.get(id) ?? new Set<string>();
      next.add(ids[0] === id ? ids[1] : ids[0]);
      neighbors.set(id, next);
    }
  }
  const seen = new Set<string>();
  for (const start of neighbors.keys()) {
    if (seen.has(start)) continue;
    const component = new Set([start]);
    for (const id of component) {
      seen.add(id);
      for (const other of neighbors.get(id)!) component.add(other);
    }
    const rank = (a: string, b: string) =>
      neighbors.get(b)!.size - neighbors.get(a)!.size || priority(a, b);
    const ordered = [...component].sort(rank);
    // 先用高覆盖度生成可行解。逆向消去冗余项，大图也不会反复挪动同一个键。
    const greedy = new Set<string>();
    for (const id of ordered) if ([...neighbors.get(id)!].some((other) => !greedy.has(other))) greedy.add(id);
    for (const id of [...greedy].reverse()) if ([...neighbors.get(id)!].every((n) => greedy.has(n))) greedy.delete(id);
    let best = [...greedy];
    if (component.size <= 20) {
      const partial = new Set<string>();
      let budget = 12000;
      // 任意未覆盖边至少要改一端。以互不相交的边数为下界剪枝。
      function visit() {
        if (--budget < 0 || partial.size >= best.length) return;
        const matched = new Set<string>();
        let branch: string[] | undefined;
        for (const id of ordered) {
          if (partial.has(id) || matched.has(id)) continue;
          const next = [...neighbors.get(id)!].find((n) => !partial.has(n) && !matched.has(n));
          if (!next) continue;
          branch ??= [id, next].sort(rank);
          matched.add(id);
          matched.add(next);
        }
        if (!branch) { best = [...partial]; return; }
        if (partial.size + matched.size / 2 >= best.length) return;
        for (const id of branch) {
          partial.add(id);
          visit();
          partial.delete(id);
        }
      }
      visit();
    }
    for (const id of best) chosen.add(id);
  }
  return chosen;
}
