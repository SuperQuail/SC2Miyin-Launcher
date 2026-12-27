import { describe, expect, it } from "vitest";

import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import { campaignChanges, campaignConflicts } from "./campaignBindings";
import { planBindings } from "./campaignPlan";
import { globalKeys } from "./globalKeys";
import { normalizeCombo, splitCombos } from "./format";

const protect = (hotkeys: Record<string, string> = {}) => globalKeys(
  Object.entries(hotkeys).map(([id, value]) => ({ section: "hotkeys", id, value })), [], {},
).protection;
const defaults = protect();

function cmd(button: string, slot: number, key = "Q", extra: Partial<CampaignUnitCommand> = {}): CampaignUnitCommand {
  return { button, name: button, key, slot, ...extra };
}

function unit(id: string, ...commands: CampaignUnitCommand[]): CampaignUnit {
  return { id, name: "单位", group: "模组", commands };
}

describe("战役智能解决", () => {
  it("其他战役的同名条目不与那里的相邻技能抢键，且不写其他战役的独有条目", () => {
    const units = [unit("U", cmd("A", 0), cmd("B", 1))];
    const peers = [{ label: "战役二", units: [
      unit("U", cmd("B", 1, "K"), cmd("C", 3, "B,E"), cmd("D", 4, "W")),
    ] }];
    const overrides = { "A/U": "Q" };
    const result = planBindings(units, overrides, {}, defaults, peers);
    expect(result.after).toEqual([]);
    expect(result.draft).toEqual({ "B/U": "R" });
    expect(result.changes[0].campaigns).toEqual(["战役二"]);
    expect(campaignConflicts(peers[0].units, overrides, result.draft)).toEqual(campaignConflicts(peers[0].units, overrides));
  });

  it("共享同名键时保留另一战役独有的旧档别名和备用键", () => {
    const units = [unit("U", cmd("A", 0), cmd("B", 1))];
    const peers = [{ label: "战役二", units: [
      unit("U", cmd("A", 0, "K,Y"), cmd("Alt", 3, "W", { binding_id: "B/U" })),
    ] }];
    const result = planBindings(units, { "Alt/U": "G" }, {}, defaults, peers);
    expect(result.changes).toEqual([]);
    expect(result.skipped.map((s) => s.reason)).toEqual(["其他战役的备用键不同", "保留其他战役的已有改键"]);
  });

  it("仅改冲突的那一个按键，避开同卡主键和备用键，保留其他组合", () => {
    const units = [unit("U", cmd("A", 0, "Q"), cmd("B", 1, "Z,Shift+Control+Q,E"), cmd("C", 2, "W,R"))];
    const overrides = { "A/U": "Ctrl+Shift+Q,T" };
    const result = planBindings(units, overrides, {}, defaults);
    expect(result.before).toHaveLength(1);
    expect(result.after).toEqual([]);
    expect(result.draft).toEqual({ "B/U": "Z,B,E" });
    expect(campaignChanges(units, result.draft, overrides)).toHaveLength(1);
    expect(planBindings(units, overrides, result.draft, defaults).changes).toEqual([]);
  });

  it("保留玩家改键、旧档别名和未保存草稿，两边都手动指定时留给玩家决定", () => {
    const units = [unit("U", cmd("A", 0, "G", { binding_id: "Alias/U" }), cmd("B", 1))];
    const draft = { "B/U": "Q", "C/U": "" };
    const overrides = { A: "Q,R" };
    const plan = planBindings(units, overrides, draft, defaults);
    expect(plan.changes).toEqual([]);
    expect(plan.after).toHaveLength(1);
    expect(plan.skipped.map((row) => row.reason)).toEqual(["保留已有改键", "保留手动草稿"]);
    expect(plan.draft).toEqual(draft);
    expect(plan.draft).not.toBe(draft);
  });

  it("共用绑定检查所有单位，一次修改可解多对冲突，不影响另一单位的已有键", () => {
    const shared = cmd("B", 1, "Q", { binding_id: "Shared" });
    const units = [unit("U", cmd("A", 0), shared), unit("V", cmd("C", 0), shared, cmd("D", 2, "B,R"))];
    const overrides = { "A/U": "Q", "C/V": "Q" };
    const plan = planBindings(units, overrides, {}, defaults);
    expect(plan.before).toHaveLength(2);
    expect(plan.changes).toHaveLength(1);
    expect(plan.changes[0]).toMatchObject({ id: "Shared", uses: 2, after: "E" });
    expect(plan.after).toEqual([]);
  });

  it("用冲突所在按钮的默认键判断同名条目，在其他单位默认键不同也可修复另一侧", () => {
    const shared = { binding_id: "Shared" };
    const units = [unit("U", cmd("A", 0, "R", shared)), unit("V", cmd("B", 0, "Q", shared), cmd("C", 1))];
    const plan = planBindings(units, {}, {}, defaults);
    expect(plan.draft).toEqual({ "C/V": "E" });
    expect(plan.after).toEqual([]);
  });

  it("不存在空闲字母时绝不解绑或抢占其他指令", () => {
    const keys = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].join(",");
    const plan = planBindings([unit("U", cmd("A", 0, keys), cmd("B", 1))], {}, {}, defaults);
    expect(plan.changes).toEqual([]);
    expect(plan.after).toHaveLength(1);
    expect(plan.skipped[0].reason).toContain("空闲");
  });
});

describe("全局键保护", () => {
  it("继承位置未知时不按占位格报冲突，另一个冲突选新键时会避开它", () => {
    const inherited = cmd("Old", 0, "B,T", { positions: [{ card: "0", slot: 0, inherit: { index: 20 } }] });
    const units = [unit("U", inherited, cmd("Train", 2, "T"), cmd("Blink", 3, "T"))];
    const plan = planBindings(units, {}, {}, defaults);
    expect(plan.before).toHaveLength(1);
    expect(plan.draft).toEqual({ "Blink/U": "Q" });
    expect(plan.after).toEqual([]);
  });

  it("即使通用命令出现在战役卡上，也只能调整本地技能一侧", () => {
    const shared = cmd("Attack", 4, "A", { binding_id: "Attack" });
    const plan = planBindings([unit("U", cmd("Burst", 3, "A"), shared)], {}, {}, defaults);
    expect(plan.draft).toEqual({ "Burst/U": "B" });
  });

  it("单个技能也能和玩家改过的编队主键、备用键冲突，只允许改技能", () => {
    const protection = protect({
      ControlGroupRecall9: "W,Grave", ControlGroupAssign9: "Control+W",
      ControlGroupAppendAndSteal9: "Shift+Alt+W", TargetChoose: "LeftMouseButton,E",
    });
    const units = [unit("U", cmd("Warp", 2, "W,Alt+Shift+W,Ctrl+W,Grave,T"))];
    const plan = planBindings(units, {}, {}, protection);
    // 反引号同时是默认按键说话键，同一按键的两个占用者都可见。
    expect(new Set(plan.before.map((c) => c.hotkey)).size).toBe(4);
    expect(plan.before.map((c) => c.b.id)).toContain("PTT");
    expect(plan.before.every(({ b }) => b.global)).toBe(true);
    expect(plan.after).toEqual([]);
    const result = splitCombos(plan.draft["Warp/U"]);
    expect(result).toHaveLength(5);
    expect(result[4]).toBe("T");
    for (const k of result) expect(protection.reserved.has(normalizeCombo(k))).toBe(false);
    expect(campaignChanges(units, plan.draft, {})).toEqual([
      { section: "commands", id: "Warp/U", value: result.join(",") },
    ]);
  });

  it("默认全局键、快捷施法和常用命令不借用，快捷施法与同键技能可以共存", () => {
    const protection = protect({ TargetChoose: "LeftMouseButton,Q,E" });
    const units = [unit("U", cmd("One", 1, "T"), cmd("Warp", 3, "T")), unit("V", cmd("Fire", 1, "E"))];
    const result = planBindings(units, {}, {}, protection);
    expect(result.before).toHaveLength(1);
    expect(result.draft).toEqual({ "Warp/U": "R" });
    expect(result.after).toEqual([]);
    for (const key of ["1", "Control+1", "F1", "W", "E", "C", "Q", "A", "S", "H", "P", "M"]) {
      expect(protection.reserved.has(normalizeCombo(key))).toBe(true);
    }
  });

  it("所有字母已被全局键占用时保留原键，不生成危险修改", () => {
    const protection = protect({ Custom: [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].join(",") });
    const result = planBindings([unit("U", cmd("Fire", 0, "T"))], {}, {}, protection);
    expect(result.changes).toEqual([]);
    expect(result.after).toEqual(result.before);
    expect(result.skipped[0].reason).toContain("空闲");
  });

  it("玩家刻意绑定的全局冲突和手动草稿只提示，不自动覆盖", () => {
    const protection = protect({ ControlGroupRecall9: "K" });
    const units = [unit("U", cmd("A", 0), cmd("B", 1))];
    const result = planBindings(units, { "A/U": "K" }, { "B/U": "K" }, protection);
    expect(result.after).toHaveLength(3);
    expect(result.changes).toEqual([]);
    expect(result.draft).toEqual({ "B/U": "K" });
  });

  it("同格、不同卡、同组的互斥技能不标冲突，也不顺便填充空键", () => {
    const units = [unit("U", cmd("A", 2, "T"), cmd("B", 2, "T"),
      cmd("C", 2, "T", { positions: [{ card: "next", slot: 0 }] }),
      cmd("D", 3, "X", { hotkey_set: "switch" }), cmd("E", 4, "X", { hotkey_set: "switch" }),
      cmd("F", 5, ""))];
    expect(planBindings(units, {}, {}, defaults).changes).toEqual([]);
    expect(campaignConflicts(units, {}, {}, defaults)).toEqual([]);
  });

  it("不把只在其他战役生效的既有冲突带到当前草稿", () => {
    const protection = protect({ ControlGroupRecall9: "X" });
    const related = [{ label: "版本二", units: [unit("U", cmd("A", 2, "X"))] }];
    const result = planBindings([unit("U", cmd("A", 0, "T"))], {}, {}, protection, related);
    expect(result.changes).toEqual([]);
    expect(result.after).toEqual([]);
  });
});
