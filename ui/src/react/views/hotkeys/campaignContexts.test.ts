import { describe, expect, it } from "vitest";
import type { CampaignUnit, CampaignUnitCommand, HotkeyEntry } from "../../../api/types";
import { binding, bindingState, campaignChanges, campaignIssues, layoutUnits } from "./campaignBindings";
import { addedIssues, planBindings } from "./campaignPlan";
import { cover, groupConflicts, type Edge } from "./conflictGraph";
import { globalKeys } from "./globalKeys";
import { type Conflict, normalizeCombo, splitCombos } from "./format";

type Position = NonNullable<CampaignUnitCommand["positions"]>[number];
const guard = globalKeys([], [], {}).protection;
function skill(button: string, slot: number, key = "E", pos: Partial<Position> = {}): CampaignUnitCommand {
  return { button, name: button, key, source: key ? "local" : "unbound", slot,
    positions: [{ card: "0", slot, action: button + ",Execute", selection: true, ...pos }] };
}
function actor(id: string, ...commands: CampaignUnitCommand[]): CampaignUnit {
  return { id, name: id, group: "Layer", commands };
}
function hotkey(id: string, value: string): HotkeyEntry {
  return { section: "hotkeys", id, value };
}

describe("真实按键与显示条件", () => {
  it("四个动作同键显示一组，图中保留六条边，修改三个条目后不再抖动", () => {
    const units = [actor("Merc", ...["Cast", "Drop", "Train", "Call"].map((s, i) => skill(s, i)))];
    const plan = planBindings(units, {}, {}, guard);
    expect(plan.before).toHaveLength(6);
    expect(groupConflicts(plan.before)).toHaveLength(1);
    expect(groupConflicts(plan.before)[0].members).toHaveLength(4);
    expect(plan.changes).toHaveLength(3);
    expect(plan.after).toHaveLength(0);
    expect(plan.changes.every((row) => row.reason && row.after && row.after !== row.before)).toBe(true);
    expect(planBindings(units, {}, plan.draft, guard).changes).toEqual([]);
    expect(planBindings(units, plan.draft, {}, guard).changes).toEqual([]);
  });

  it("四个已确认混编同屏的同键技能只展示一组，跨关卡的边分别展示", () => {
    const units = ["A", "B", "C", "D"].map((id, slot) => ({
      ...actor(id, skill("Cast" + id, slot)), subgroup: "Squad", maps: ["01"],
    }));
    const issues = campaignIssues(units, {});
    expect(issues.conflicts).toHaveLength(6);
    expect(groupConflicts(issues.conflicts, units).map((g) => g.members.length)).toEqual([4]);
    units[0].maps.push("02");
    units[3].maps = ["02"];
    const separate = campaignIssues(units, {});
    expect(groupConflicts(separate.conflicts, units).map((g) => g.members.length)).toEqual([3, 2]);
  });

  it("保留相同命令、开启关闭、相反职业、不同关卡和已证实互斥的形态", () => {
    for (const [left, right] of [
      [{ action: "Power,On" }, { action: "Power,Off" }],
      [{ action: "Power,Toggle" }, { action: "Power,On" }],
      [{ action: "Power,Execute" }, { action: "Power,Execute" }],
      [{ requires: ["Upgrade/X"] }, { requires: ["!Upgrade/X"] }],
      [{ map: "06" }, { map: "08" }],
      [{ card: "Build" }, { card: "Train" }],
    ] as [Partial<Position>, Partial<Position>][]) {
      expect(campaignIssues([actor("U", skill("One", 1, "G", left), skill("Two", 2, "G", right))], {}))
        .toEqual({ conflicts: [], review: [] });
    }
    const a = actor("A", skill("Up", 4, "R", { morph: "B" }));
    const b = { ...actor("B", skill("Down", 7, "R", { morph: "A" })), subgroup: "A" };
    expect(campaignIssues([a, b], {})).toEqual({ conflicts: [], review: [] });
  });

  it("同子组不同单位的变形按钮只有在反向命令能对应同一绑定时才视作切换", () => {
    const form = (id: string, to: string, button: string, slot: number) => ({
      ...actor(id, { ...skill(button, slot, "R", { morph: to }), binding_id: button }),
      maps: ["06", "07"], subgroup: "U",
    });
    const units = [form("A", "Aa", "Down", 2), form("Aa", "A", "Up", 3),
      form("B", "Bb", "Down", 2), form("Bb", "B", "Up", 3)];
    expect(campaignIssues(units, {})).toEqual({ conflicts: [], review: [] });
    units[2].maps = ["06"];
    expect(campaignIssues(units, {}).review).toHaveLength(1);
    expect(planBindings(units, {}, {}, guard).changes).toEqual([]);
  });

  it("主卡和子菜单由入口确定，地图复用命令对象也按单位读取玩家覆盖", () => {
    const shared = skill("One", 0, "G", { card: "0001" });
    const other = skill("Two", 1, "E", { card: "0001" });
    const units = [actor("A", shared), { ...actor("B", other), subgroup: "A" }, actor("C", shared)];
    expect(campaignIssues(units, { "One/A": "E", "One/C": "Q" }).conflicts).toHaveLength(1);
    other.positions![0].submenu = true;
    expect(campaignIssues(units, { "One/A": "E" }).review).toHaveLength(1);
    expect(campaignIssues(units, { "One/A": "E" }).conflicts).toHaveLength(0);
  });

  it("相同开放条件可确认，独立科技、脚本和争用同一格的第三个技能要核对", () => {
    const choice = skill("First", 1, "E", { requires: ["T"] });
    expect(campaignIssues([actor("U", choice, skill("Second", 2, "E", { requires: ["T"] }))], {}).conflicts).toHaveLength(1);
    for (const other of [skill("Other", 2, "E", { requires: ["W"] }),
      skill("Other", 2, "E", { review: "职业由脚本决定" })]) {
      const units = [actor("U", choice, other)];
      expect(campaignIssues(units, {}).review).toHaveLength(1);
      expect(planBindings(units, {}, {}, guard).changes).toHaveLength(0);
    }
    const colliding = [actor("U", skill("One", 1), skill("Two", 2), skill("Alternate", 2, "G"))];
    expect(campaignIssues(colliding, {}).review[0].review).toContain("替代");
    expect(campaignIssues(colliding, {}).conflicts).toHaveLength(0);
  });

  it("子组本身不能证明合卡，双方有群选证据、同页且两格都能显示时才计入", () => {
    const a = { ...actor("A", skill("Stim", 1)), maps: ["06", "07"] };
    const b = { ...actor("B", skill("Jump", 3)), maps: ["07", "08"], subgroup: "A" };
    for (const other of [{ ...b, subgroup: "" }, { ...b, subgroup: undefined }, { ...b, maps: ["09"] }]) {
      expect(campaignIssues([a, other], {})).toEqual({ conflicts: [], review: [] });
    }
    for (const uncertain of [
      { ...b, commands: [skill("Jump", 3, "E", { selection: false })] },
      { ...b, commands: [skill("Jump", 3, "E", { selection: undefined })] },
      { ...b, occupied: { "0": [1] } },
      { ...b, commands: [skill("Jump", 3), skill("Block", 1, "G")] },
    ]) {
      const result = campaignIssues([a, uncertain], {});
      expect(result.conflicts).toHaveLength(0);
      expect(result.review).toHaveLength(1);
      expect(planBindings([a, uncertain], {}, {}, guard).changes).toHaveLength(0);
    }
    const plan = planBindings([a, b], {}, {}, guard);
    expect(plan.before[0].otherScope).toBe("B");
    expect(plan.changes).toHaveLength(1);
    expect(plan.after).toEqual([]);
  });

  it("只补齐确认未绑定的主动技能，保留档案空值、草稿空值和默认值未知", () => {
    const missing = skill("New", 1, "");
    const unknown = { ...skill("Unknown", 2, ""), source: "unknown" as const, missing_default: true };
    const inherited = { ...skill("Game", 3, "R"), source: "inherited" as const };
    const items = [actor("U", missing, unknown, inherited, skill("Player", 4, ""),
      skill("Draft", 5, ""), skill("Review", 6, "", { review: "脚本条件" }))];
    const overrides = { "Player/U": "", Game: "X" }, draft = { "Draft/U": "" };
    const plan = planBindings(items, overrides, draft, guard);
    expect(bindingState("U", missing, overrides)).toBe("unbound");
    expect(bindingState("U", unknown, overrides)).toBe("unknown");
    expect(bindingState("U", items[0].commands[3], overrides)).toBe("cleared");
    expect(binding("U", inherited, overrides)).toBe("R");
    expect(plan.before).toHaveLength(1);
    expect(plan.before[0].missing).toBe(true);
    expect(plan.changes.map((c) => c.id)).toEqual(["New/U"]);
    expect(plan.draft["New/U"]).toBeTruthy();
    expect(plan.draft["Draft/U"]).toBe("");
    expect(plan.after).toHaveLength(0);
  });
});

describe("全局保护与跨版本共享", () => {
  it("地图、档案和待保存的全局备用键按顺序生效，组合键顺序不影响比较", () => {
    const profile = [hotkey("ControlGroupRecall4", "4,Control+Shift+G")];
    const pending = [hotkey("ControlGroupRecall4", "6,Shift+Alt+Control+J"),
      hotkey("TargetChoose", "LeftMouseButton,E"), { section: "commands", id: "Stop", value: "R" }];
    const protection = globalKeys(profile, [], {}, pending).protection;
    const u = { ...actor("A", skill("One", 1, "j+ALT+ctrl+shift"), skill("Two", 2, "E")),
      globals: { ControlGroupRecall4: "G", CameraView1: "Z,B", "Commands/Attack": "F" } };
    const local = protection.context!(u.globals, { Move: "K" });
    expect(local.owners.get(normalizeCombo("Alt+Ctrl+Shift+J"))?.[0].id).toBe("ControlGroupRecall4");
    for (const k of ["4", "g", "ctrl+shift+g", "s", "m"]) expect(local.reserved.has(k)).toBe(false);
    for (const k of ["6", "b", "z", "e", "f", "k", "r"]) expect(local.reserved.has(k)).toBe(true);
    const plan = planBindings([u], {}, { Move: "K" }, protection);
    expect(plan.before).toHaveLength(1);
    expect(plan.before[0].b.global).toBe(true);
    expect(plan.after).toEqual([]);
    expect(local.reserved.has(normalizeCombo(plan.draft["One/A"]))).toBe(false);
  });

  it("同档同 ID 关卡默认键分别为 4 和 W 时不可用一次写档覆盖二者", () => {
    const levels = ["4", "W"].map((key, i) => ({
      ...actor("U", { ...skill("Pulse", 1, key), binding_id: "Shared/U" }),
      maps: i ? ["08", "09"] : ["06", "07"], scope: "U@" + i,
    }));
    const plan = planBindings(levels, {}, {}, guard);
    expect(plan.before).toHaveLength(1);
    expect(plan.before[0].b.id).toBe("ControlGroupRecall4");
    expect(plan.changes).toHaveLength(0);
    expect(plan.skipped[0].reason).toContain("原键不同");
    const alias = { ...skill("Pulse", 2, "V"), binding_id: "Shared/U", declared_key: "4" };
    const issues = campaignIssues([actor("U", alias)], {}, {}, guard);
    expect(issues.conflicts).toHaveLength(0);
    expect(issues.review[0].hotkey).toBe("4");
    expect(campaignChanges(levels, { "Shared/U": "Ctrl+G" }, {})).toEqual([
      { section: "commands", id: "Shared/U", value: "Control+G" },
    ]);
  });

  it("其他关卡可能同屏的按键和该关的全局键都不能借用", () => {
    const a = actor("A", skill("Keep", 1, "T"), skill("Burst", 2, "T"));
    const other = { ...actor("A", skill("Burst", 2, "T"), skill("Unknown", 4, "Q", { review: "任务条件" })),
      globals: { CameraSave0: "B,E" } };
    const overrides = { "Keep/A": "T" };
    const first = { ...a, scope: "A@1", maps: ["1"] };
    const second = { ...other, scope: "A@2", maps: ["2"] };
    const plan = planBindings([first, second], overrides, {}, guard);
    expect(plan.changes).toHaveLength(1);
    expect(["B", "E", "Q"]).not.toContain(plan.draft["Burst/A"]);
    expect(addedIssues([other], overrides, {}, plan.draft, guard)).toEqual([]);
    const third = { ...actor("A", skill("Burst", 2, "K")), scope: "A@3", maps: ["3"] };
    expect(planBindings([first, third], overrides, {}, guard).changes).toEqual([]);
  });

  it("共享条目是冲突图中心时改一项即可，复检新键避开所有邻接命令", () => {
    const shared = { ...skill("Center", 0), binding_id: "Shared" };
    const units = ["U", "V", "W"].map((id, i) => actor(id, shared, skill("Edge" + id, 1),
      skill("Other" + id, 2, ["Q", "R", "F"][i])));
    const result = planBindings(units, {}, {}, guard);
    expect(result.changes.map((r) => r.id)).toEqual(["Shared"]);
    expect(result.after).toHaveLength(0);
    expect(addedIssues(units, {}, {}, result.draft, guard)).toEqual([]);
    expect(["E", "Q", "R", "F"]).not.toContain(result.draft.Shared);
  });

  it("布局变体、空备用键及没有余键时均不产生空写入", () => {
    const unit = actor("U", { ...skill("Switch", 0), variants: { NRS: "4", SC1: "" } });
    expect(layoutUnits([unit], "SC1")[0].commands[0].source).toBe("unbound");
    const settings = { section: "settings", id: "Suffix", value: "_NRS" };
    const keys = globalKeys([settings, hotkey("Extra", [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].join(","))], [], {}).protection;
    const plan = planBindings([unit], {}, {}, keys);
    expect(plan.before[0].hotkey).toBe("4");
    expect(plan.skipped).toHaveLength(1);
    expect(plan.changes).toHaveLength(0);
    expect(campaignChanges([unit], plan.draft, {})).toHaveLength(0);
    expect(splitCombos(plan.skipped[0].before)).toEqual(["4"]);
  });

  it("穷举 5 个顶点的 1024 张无向图，与最小顶点覆盖的穷举结果核对", () => {
    const possible: Edge[] = [];
    for (let i = 0; i < 5; i++) for (let j = i + 1; j < 5; j++) {
      possible.push({ ids: [String(i), String(j)], pair: {} as Conflict });
    }
    for (let mask = 0; mask < 1024; mask++) {
      const edges = possible.filter((_, i) => mask & (1 << i));
      const result = cover(edges, (a, b) => a.localeCompare(b));
      let min = 5;
      for (let bits = 0; bits < 32; bits++) {
        if (edges.every((e) => e.ids.some((id) => bits & (1 << Number(id))))) {
          min = Math.min(min, bits.toString(2).replaceAll("0", "").length);
        }
      }
      expect(result.size).toBe(min);
      expect(edges.every((e) => e.ids.some((id) => result.has(id)))).toBe(true);
    }
  });
});
