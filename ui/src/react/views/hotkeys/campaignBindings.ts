import type { KeyProtection } from "./globalKeys";
import type { CampaignUnit, CampaignUnitCommand, HotkeyEntry } from "../../../api/types";
import { type Conflict, fromSc2Combo, normalizeCombo, splitCombos, toSc2Combo } from "./format";

type Values = Record<string, string>;
export type Owner = { unit: CampaignUnit; command: CampaignUnitCommand };
type Position = NonNullable<CampaignUnitCommand["positions"]>[number];

export const unitScope = (unit: CampaignUnit) => unit.scope ?? unit.id;
export function unitLabel(unit: CampaignUnit) {
  const maps = unit.maps;
  if (!unit.scope || !maps?.length) return unit.name;
  const map = maps[0].split("/").pop()?.replace(/\.SC2(?:Map|Mod|Campaign)$/i, "");
  return unit.name + " · " + map + (maps.length > 1 ? " 等 " + maps.length + " 关" : "");
}

// 关卡只影响默认值和检测范围，绝不能成为账号档案 ID 的一部分。
export const commandId = (unit: string, command: CampaignUnitCommand) =>
  command.binding_id ?? command.button + "/" + unit;

export function bindingIds(unit: string, command: CampaignUnitCommand) {
  const id = commandId(unit, command);
  // 只有旧索引缺少绑定来源。已解析的非通用按钮不能读取另一个职业的裸 ID。
  return command.source ? [id] : [...new Set([id, command.button + "/" + unit, command.button])];
}

export function overrideValue(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  const ids = bindingIds(unit, command);
  for (const layer of [draft, overrides]) {
    if (layer) for (const key of ids) if (Object.hasOwn(layer, key)) return layer[key];
  }
  return undefined;
}

export function layoutUnits(units: CampaignUnit[], suffix?: string): CampaignUnit[] {
  if (!suffix) return units;
  return units.map((unit) => ({
    ...unit,
    commands: unit.commands.map((c) => {
      const key = c.variants?.[suffix];
      return key === undefined ? c : { ...c, key, missing_default: false,
        source: key ? "inherited" : "unbound" };
    }),
  }));
}

export function bindingState(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  const custom = overrideValue(unit, command, overrides, draft);
  if (custom !== undefined) return custom ? "custom" : "cleared";
  return command.source ?? (command.missing_default || !command.key ? "unknown" : "local");
}

function effectiveValue(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  return overrideValue(unit, command, overrides, draft) ??
    (command.missing_default || command.source === "unknown" ? undefined : fromSc2Combo(command.key));
}

export function binding(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  return effectiveValue(unit, command, overrides, draft) ?? "";
}

export function campaignChanges(units: CampaignUnit[], draft: Values, overrides: Values): HotkeyEntry[] {
  if (!Object.keys(draft).length) return [];
  const changes = new Map<string, HotkeyEntry>();
  for (const unit of units) {
    for (const command of unit.commands) {
      const id = commandId(unit.id, command);
      if (!command.uncertain_binding && Object.hasOwn(draft, id) && draft[id] !== effectiveValue(unit.id, command, overrides)) {
        changes.set(id, { section: "commands", id, value: toSc2Combo(draft[id]) });
      }
    }
  }
  return [...changes.values()];
}

function positions(command: CampaignUnitCommand): Position[] {
  return command.positions?.length ? command.positions : [{ card: "0", slot: command.slot }];
}

function uncertainty(command: CampaignUnitCommand, pos: Position) {
  if (command.uncertain_binding) return "无法确定写入热键档的条目";
  if (pos.inherit) return "格位继承不完整";
  if (pos.review) return pos.review;
  if (command.source && !pos.action) return "未确认可主动使用";
  return undefined;
}

export function unresolved(command: CampaignUnitCommand) {
  return positions(command).some((pos) => uncertainty(command, pos)) || command.declared_key !== undefined;
}

export function needsInspection(command: CampaignUnitCommand) {
  return unresolved(command) || command.source === "unknown" || !!command.missing_default;
}

/** 独立的只读明细，按需生成。未解析不构成冲突边，也不表示作者漏绑。 */
export function inspectionNotes(units: CampaignUnit[], overrides: Values, draft: Values) {
  const notes: Conflict[] = [];
  for (const unit of units) for (const command of unit.commands) {
    if (!needsInspection(command)) continue;
    const pos = positions(command).find((p) => uncertainty(command, p));
    const hotkey = binding(unit.id, command, overrides, draft);
    const state = bindingState(unit.id, command, overrides, draft);
    const review = pos ? uncertainty(command, pos)
      : command.declared_key !== undefined ? "原按钮键表和别名不同"
      : "默认键尚未解析";
    const label = state === "unknown" ? "未知" : state === "cleared" ? "已清空" : "未绑定";
    const entry = info(command);
    notes.push({ scope: unitScope(unit), hotkey: hotkey || label,
      a: entry, b: entry, card: pos?.card, review });
  }
  return notes;
}

function sameAction(a?: string, b?: string) {
  if (!a || !b) return false;
  if (a === b) return true;
  const [left, x] = a.split(","), [right, y] = b.split(",");
  const toggle = /^(?:On|Off|Toggle)$/i;
  return left === right && toggle.test(x) && toggle.test(y);
}

function exclusive(a: string[] = [], b: string[] = []) {
  return a.some((term) => b.includes(term.startsWith("!") ? term.slice(1) : "!" + term));
}

function commonMaps(a: CampaignUnit, b: CampaignUnit) {
  return !a.maps?.length || !b.maps?.length || a.maps.some((map) => b.maps!.includes(map));
}

function competing(owner: Owner, pos: Position) {
  if (!owner.command.source) return false;
  return owner.unit.commands.some((other) => other !== owner.command &&
    commandId(owner.unit.id, other) !== commandId(owner.unit.id, owner.command) &&
    (!other.hotkey_set || other.hotkey_set !== owner.command.hotkey_set) &&
    positions(other).some((p) => p.card === pos.card && p.slot === pos.slot && !p.inherit &&
      (!p.map || !pos.map || p.map === pos.map) && !sameAction(pos.action, p.action) &&
      !exclusive(pos.requires, p.requires)));
}

function obstructed(unit: CampaignUnit, self: CampaignUnitCommand, p: Position, q: Position) {
  const blocked = unit.occupied?.[p.card];
  return blocked?.includes(p.slot) || blocked?.includes(q.slot) || unit.commands.some((other) =>
    other !== self && positions(other).some((pos) => pos.card === p.card &&
      (!pos.map || !p.map || pos.map === p.map) && !exclusive(pos.requires, p.requires) &&
      (pos.inherit || pos.slot === p.slot || pos.slot === q.slot)));
}

type Encounter = { card: string; context?: string; review?: string };

// 已经证明互斥的情况没有边。其余可能共存但证据不足的情况保留为约束，不能驱动改键。
type Forms = Map<string, CampaignUnit[]>;

function reverses(owner: Owner, destination: string, opposite: Owner, forms?: Forms) {
  const maps = owner.unit.maps?.filter((map) => !opposite.unit.maps?.length || opposite.unit.maps.includes(map));
  const inverse = forms?.get(destination)?.filter((unit) =>
    unit.commands.some((c) => commandId(unit.id, c) === commandId(opposite.unit.id, opposite.command) &&
      positions(c).some((p) => p.morph === owner.unit.id)));
  if (!inverse?.length) return false;
  return !maps?.length ? inverse.some((u) => !u.maps?.length)
    : maps.every((map) => inverse.some((unit) => unit.maps?.includes(map)));
}

function encounter(left: Owner, right: Owner, mixed: boolean, modified = false, forms?: Forms): Encounter | undefined {
  const a = left.command, b = right.command;
  if (commandId(left.unit.id, a) === commandId(right.unit.id, b)) return;
  if (a.hotkey_set && a.hotkey_set === b.hotkey_set) return;
  let possible: Encounter | undefined;
  for (const p of positions(a)) for (const q of positions(b)) {
    if (p.card !== q.card || (p.map && q.map && p.map !== q.map)) continue;
    if (!p.inherit && !q.inherit && p.slot === q.slot) continue;
    if (sameAction(p.action, q.action) || exclusive(p.requires, q.requires)) continue;
    if (mixed && p.morph === right.unit.id && q.morph === left.unit.id) continue;
    if (mixed && p.morph && q.morph && reverses(left, p.morph, right, forms) &&
      reverses(right, q.morph, left, forms)) continue;
    const terms = p.requires?.join("\n") ?? "";
    let review = uncertainty(a, p) ?? uncertainty(b, q);
    if (!mixed && !modified && p.stock && q.stock) review ??= "仅见于基础命令卡，需确认本关能否操作";
    if (terms !== (q.requires?.join("\n") ?? "")) review ??= "两项技能的开放条件不同";
    if (!mixed && !review && (competing(left, p) || competing(right, q))) {
      review = "格位上存在未排除的替代技能";
    }
    if (mixed) {
      // 老索引只有页序号，没有入口信息。不能将两个单位各自的第 N 页当作同一个菜单。
      const legacyPage = (!a.source || !b.source) && p.card !== "0" && /^\d+$/.test(p.card);
      if (legacyPage || p.submenu || q.submenu) review ??= "子菜单是否随混编合并尚未确认";
      if ((p.morph && q.morph) || p.morph === right.unit.id || q.morph === left.unit.id) {
        review ??= "涉及单位形态切换";
      }
      if (!p.action || !q.action || !p.selection || !q.selection) review ??= "同一子组，仍需实测混编是否同屏可用";
      if (!review && (obstructed(left.unit, a, p, q) || obstructed(right.unit, b, q, p))) {
        review = "混编格位还有其他按钮";
      }
    }
    const found = { card: p.card, context: terms || undefined, review };
    if (!review) return found;
    possible ??= found;
  }
  return possible;
}

export function canConflict(unit: string, a: CampaignUnitCommand, b: CampaignUnitCommand, reserveUnknown = false) {
  const scope: CampaignUnit = { id: unit, name: "", group: "", commands: [a, b] };
  const row = encounter({ unit: scope, command: a }, { unit: scope, command: b }, false);
  return !!row && (reserveUnknown || !row.review);
}

const subgroupOf = (unit: CampaignUnit) => unit.subgroup ?? unit.id;

export function relatedUnits(units: CampaignUnit[], ids: ReadonlySet<string>) {
  const shared = units.filter((u) => u.commands.some((c) => bindingIds(u.id, c).some((id) => ids.has(id))));
  const groups = new Set(shared.map(subgroupOf).filter(Boolean));
  const matched = new Set(shared);
  return units.filter((u) => matched.has(u) || groups.has(subgroupOf(u)));
}

/** 不跨关卡、版本或 Tab。调用方可把待核对同屏关系作为选键约束。 */
export function* mixedPairs(units: CampaignUnit[], possible = false, relevant?: (a: Owner, b: Owner) => boolean):
Generator<[Owner, Owner, Encounter]> {
  const groups = new Map<string, CampaignUnit[]>();
  const forms: Forms = new Map();
  for (const unit of units) {
    const variants = forms.get(unit.id) ?? [];
    variants.push(unit);
    forms.set(unit.id, variants);
  }
  for (const unit of units) {
    const id = subgroupOf(unit);
    if (!id) continue;
    const others = groups.get(id) ?? [];
    for (const other of others) {
      if (other.id === unit.id || !commonMaps(other, unit)) continue;
      for (const left of other.commands) for (const right of unit.commands) {
        const a = { unit: other, command: left }, b = { unit, command: right };
        if (relevant && !relevant(a, b)) continue;
        const row = encounter(a, b, true, false, forms);
        if (row && (possible || !row.review)) yield [a, b, row];
      }
    }
    others.push(unit);
    groups.set(id, others);
  }
}

const info = (c: CampaignUnitCommand) => ({ id: c.button, name: c.name });
type Key = { value: string; review?: string };
function inputs(unit: CampaignUnit, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  const result = new Map<string, Key>();
  const alias = command.declared_key !== undefined && overrideValue(unit.id, command, overrides, draft) === undefined;
  for (const value of splitCombos(binding(unit.id, command, overrides, draft))) {
    result.set(normalizeCombo(value), { value, review: alias ? "原按钮默认键与别名不同" : undefined });
  }
  if (alias) for (const value of splitCombos(fromSc2Combo(command.declared_key!))) {
    result.set(normalizeCombo(value), { value, review: "地图键表与热键别名不同，需进游戏核对" });
  }
  return result;
}

export function campaignIssues(
  units: CampaignUnit[], overrides: Values, draft?: Values, protection?: KeyProtection,
) {
  const conflicts: Conflict[] = [], review: Conflict[] = [];
  const keys = new Map<CampaignUnit, Map<CampaignUnitCommand, Map<string, Key>>>();
  const keysFor = ({ unit, command }: Owner) => keys.get(unit)!.get(command)!;
  const add = (row: Conflict) => (row.review ? review : conflicts).push(row);
  const defaults = layoutUnits(units, protection?.suffix);
  for (const unit of defaults) {
    const scope = unitScope(unit);
    const owners = (protection?.context?.(unit.globals, draft) ?? protection)?.owners;
    const used = new Map<string, CampaignUnitCommand[]>();
    const local = new Map<CampaignUnitCommand, Map<string, Key>>();
    keys.set(unit, local);
    for (const command of unit.commands) {
      const active = positions(command);
      const pos = active.find((p) => !uncertainty(command, p)) ?? active[0];
      const state = bindingState(unit.id, command, overrides, draft);
      const inputsByKey = inputs(unit, command, overrides, draft);
      local.set(command, inputsByKey);
      if (state === "unbound" && !inputsByKey.size) {
        add({ scope, hotkey: "", a: info(command), b: info(command), card: pos.card, missing: true,
          review: uncertainty(command, pos) ?? (competing({ unit, command }, pos) ? "缺键格位还有其他技能"
            : pos.stock ? "请确认基础命令在本关能否操作"
            : !pos.action ? "未确认可主动使用" : undefined) });
      }
      for (const [key, input] of inputsByKey) {
        for (const b of owners?.get(key) ?? []) {
          add({ scope, hotkey: input.value, a: info(command), b, card: pos.card,
            context: pos.requires?.join("\n") || undefined,
            review: input.review ?? uncertainty(command, pos) ??
              (competing({ unit, command }, pos) ? "格位有替代技能" : undefined) });
        }
        const same = used.get(key) ?? [];
        for (const other of same) {
          const modified = state === "custom" || overrideValue(unit.id, other, overrides, draft) !== undefined;
          const row = encounter({ unit, command: other }, { unit, command }, false, modified);
          if (!row) continue;
          add({ scope, hotkey: input.value, a: info(other), b: info(command), ...row,
            review: row.review ?? input.review ?? local.get(other)?.get(key)?.review });
        }
        same.push(command);
        used.set(key, same);
      }
    }
  }
  const overlaps = (a: Owner, b: Owner) => {
    const left = keysFor(a), right = keysFor(b);
    for (const key of left.keys()) if (right.has(key)) return true;
    return false;
  };
  for (const [a, b, row] of mixedPairs(defaults, true, overlaps)) {
    for (const [key, input] of keysFor(a)) {
      const other = keysFor(b).get(key);
      if (!other) continue;
      add({ scope: unitScope(a.unit), otherScope: unitScope(b.unit), hotkey: input.value,
        a: info(a.command), b: info(b.command), ...row, review: row.review ?? input.review ?? other.review });
    }
  }
  return { conflicts, review };
}

export function campaignConflicts(
  units: CampaignUnit[], overrides: Values, draft?: Values, protection?: KeyProtection,
): Conflict[] {
  return campaignIssues(units, overrides, draft, protection).conflicts;
}

/** 仅提示新产生的冲突，避免已有的战役默认重复键妨碍无关改动。 */
export function newConflicts(current: Conflict[], original: Conflict[]) {
  const signature = (c: Conflict) => JSON.stringify([c.scope, c.otherScope, c.a.id, c.b.id, !!c.b.global,
    normalizeCombo(c.hotkey), c.card, c.context, c.missing]);
  const existing = new Set(original.map(signature));
  return current.filter((conflict) => !existing.has(signature(conflict)));
}
