import type { KeyProtection } from "./globalKeys";
import type { CampaignUnit, CampaignUnitCommand, HotkeyEntry } from "../../../api/types";
import { type Conflict, findConflicts, fromSc2Combo, normalizeCombo, toSc2Combo } from "./format";

type Values = Record<string, string>;
export type Owner = { unit: CampaignUnit; command: CampaignUnitCommand };
type Position = NonNullable<CampaignUnitCommand["positions"]>[number];

// 草稿、账号覆盖和磁盘都用同一个命令 ID。空串表示显式解绑。
export const commandId = (unit: string, command: CampaignUnitCommand) =>
  command.binding_id ?? command.button + "/" + unit;

export function bindingIds(unit: string, command: CampaignUnitCommand) {
  return [commandId(unit, command), command.button + "/" + unit, command.button];
}

export function overrideValue(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  // 兼容按原按钮名写入的记录；显式空值不回退到默认键。
  for (const key of bindingIds(unit, command)) {
    if (draft && Object.hasOwn(draft, key)) return draft[key];
    if (Object.hasOwn(overrides, key)) return overrides[key];
  }
  return undefined;
}

function effectiveValue(unit: string, command: CampaignUnitCommand, overrides: Values, draft?: Values) {
  // 未知默认键可能从游戏依赖继承。主动清除时需要把空值写进档案。
  return overrideValue(unit, command, overrides, draft) ??
    (command.missing_default ? undefined : fromSc2Combo(command.key));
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
      if (Object.hasOwn(draft, id) && draft[id] !== effectiveValue(unit.id, command, overrides)) {
        changes.set(id, { section: "commands", id, value: toSc2Combo(draft[id]) });
      }
    }
  }
  return [...changes.values()];
}

function positions(command: CampaignUnitCommand): Position[] {
  return command.positions?.length ? command.positions : [{ card: "0", slot: command.slot }];
}

/** 同格的替代按钮、同一绑定以及同组的切换命令不互报。 */
export function canConflict(unit: string, a: CampaignUnitCommand, b: CampaignUnitCommand, reserveUnknown = false) {
  if (commandId(unit, a) === commandId(unit, b)) return false;
  if (a.hotkey_set && a.hotkey_set === b.hotkey_set) return false;
  // 局部覆盖未能解析父卡坐标时，不根据占位格报冲突。分配新键仍避开这些未知位置的按键。
  return positions(a).some((p) => positions(b).some((q) => {
    if (p.card !== q.card) return false;
    if (!p.inherit && !q.inherit) return p.slot !== q.slot;
    const left = p.inherit ?? { row: Math.floor(p.slot / 5), column: p.slot % 5 };
    const right = q.inherit ?? { row: Math.floor(q.slot / 5), column: q.slot % 5 };
    return reserveUnknown ||
      (left.row != null && right.row != null && left.row !== right.row) ||
      (left.column != null && right.column != null && left.column !== right.column);
  }));
}

// 默认每种单位有自己的 Tab 子组。group 是来源文件名，不能据此推断混编。
const subgroupOf = (unit: CampaignUnit) => unit.subgroup ?? unit.id;

export function relatedUnits(units: CampaignUnit[], ids: ReadonlySet<string>) {
  const shared = units.filter((u) => u.commands.some((c) => bindingIds(u.id, c).some((id) => ids.has(id))));
  const groups = new Set(shared.map(subgroupOf).filter(Boolean));
  const matched = new Set(shared);
  return units.filter((u) => matched.has(u) || groups.has(subgroupOf(u)));
}

function together(a: Owner, b: Owner) {
  const left = a.command, right = b.command;
  if (left.button === right.button || commandId(a.unit.id, left) === commandId(b.unit.id, right)) return false;
  if (left.hotkey_set && left.hotkey_set === right.hotkey_set) return false;
  return positions(left).some((p) => p.action && !p.inherit && positions(right).some((q) => {
    if (!q.action || q.inherit || p.action === q.action || p.slot === q.slot) return false;
    // 非首屏仅匹配显式命名的同一页，不能将两个子菜单的次序当作页名。
    if (p.card !== q.card || (p.card !== "0" && /^\d+$/.test(p.card))) return false;
    if (p.map && q.map && p.map !== q.map) return false;
    const map = p.map ?? q.map;
    // 两格中任何一格另有替代按钮时，静态数据不能证明这两个技能会一起出现。
    return ![a.unit, b.unit].some((unit) => unit.commands.some((cmd) =>
      cmd !== left && cmd !== right && positions(cmd).some((pos) =>
        !pos.inherit && pos.card === p.card && (!map || !pos.map || pos.map === map) &&
        (pos.slot === p.slot || pos.slot === q.slot))));
  }));
}

/** 只枚举同一 Tab 子组中可以同时显示的两个不同单位的技能，每对只判一次。 */
export function* mixedPairs(units: CampaignUnit[]): Generator<[Owner, Owner]> {
  const groups = new Map<string, CampaignUnit[]>();
  for (const unit of units) {
    const id = subgroupOf(unit);
    if (!id) continue;
    const others = groups.get(id) ?? [];
    for (const other of others) {
      for (const left of other.commands) for (const right of unit.commands) {
        const a = { unit: other, command: left }, b = { unit, command: right };
        if (together(a, b)) yield [a, b];
      }
    }
    others.push(unit);
    groups.set(id, others);
  }
}

export function campaignConflicts(
  units: CampaignUnit[], overrides: Values, draft?: Values, protection?: KeyProtection,
): Conflict[] {
  const result = units.flatMap((unit) => {
    const byButton = new Map(unit.commands.map((c) => [c.button, c]));
    const commands = unit.commands.map((c) => ({
      id: c.button, name: c.name, hotkey: binding(unit.id, c, overrides, draft),
    }));
    return findConflicts(unit.id, commands, (a, b) => canConflict(unit.id, byButton.get(a)!, byButton.get(b)!), protection?.owners);
  });
  for (const [a, b] of mixedPairs(units)) {
    const commands = [a, b].map(({ unit, command }) => ({
      id: command.button, name: command.name, hotkey: binding(unit.id, command, overrides, draft),
    }));
    for (const pair of findConflicts(a.unit.id, commands)) {
      result.push({ ...pair, otherScope: b.unit.id });
    }
  }
  return result;
}

/** 仅提示新产生的冲突，避免已有的战役默认重复键妨碍无关改动。 */
export function newConflicts(current: Conflict[], original: Conflict[]) {
  const signature = (c: Conflict) => JSON.stringify([c.scope, c.otherScope, c.a.id, c.b.id, !!c.b.global, normalizeCombo(c.hotkey)]);
  const existing = new Set(original.map(signature));
  return current.filter((conflict) => !existing.has(signature(conflict)));
}
