import { describe, expect, it } from "vitest";

import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import { campaignChanges, campaignConflicts, newConflicts } from "./campaignBindings";
import { GRID_KEYS, planBindings } from "./campaignPlan";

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
      unit("U", cmd("B", 1, "K"), cmd("C", 3, "W,E"), cmd("D", 4, "W")),
    ] }];
    const overrides = { "A/U": "Q" };
    const result = planBindings("smart", units, overrides, {}, false, peers);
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
    const result = planBindings("smart", units, { "Alt/U": "G" }, {}, false, peers);
    expect(result.changes).toEqual([]);
    expect(result.skipped.map((s) => s.reason)).toEqual(["其他战役的备用键不同", "保留其他战役的已有改键"]);
  });

  it("仅改冲突的那一个按键，避开同卡主键和备用键，保留其他组合", () => {
    const units = [unit("U", cmd("A", 0, "Q"), cmd("B", 1, "Z,Shift+Control+Q,E"), cmd("C", 2, "W,R"))];
    const overrides = { "A/U": "Ctrl+Shift+Q,T" };
    const result = planBindings("smart", units, overrides, {});
    expect(result.before).toHaveLength(1);
    expect(result.after).toEqual([]);
    expect(result.draft).toEqual({ "B/U": "Z,Q,E" });
    expect(campaignChanges(units, result.draft, overrides)).toHaveLength(1);
    expect(planBindings("smart", units, overrides, result.draft).changes).toEqual([]);
  });

  it("保留玩家改键、旧档别名和未保存草稿，两边都手动指定时留给玩家决定", () => {
    const units = [unit("U", cmd("A", 0, "G", { binding_id: "Alias/U" }), cmd("B", 1))];
    const draft = { "B/U": "Q", "C/U": "" };
    const overrides = { A: "Q,R" };
    const plan = planBindings("smart", units, overrides, draft, true);
    expect(plan.changes).toEqual([]);
    expect(plan.after).toHaveLength(1);
    expect(plan.skipped.map((row) => row.reason)).toEqual(["保留已有改键", "保留手动草稿"]);
    expect(plan.draft).toEqual(draft);
    expect(plan.draft).not.toBe(draft);
  });

  it("共用绑定检查所有单位，一次修改可解多对冲突，不影响另一单位的已有键", () => {
    const shared = cmd("B", 1, "Q", { binding_id: "Shared" });
    const units = [unit("U", cmd("A", 0), shared), unit("V", cmd("C", 0), shared, cmd("D", 2, "W,R"))];
    const overrides = { "A/U": "Q", "C/V": "Q" };
    const plan = planBindings("smart", units, overrides, {});
    expect(plan.before).toHaveLength(2);
    expect(plan.changes).toHaveLength(1);
    expect(plan.changes[0]).toMatchObject({ id: "Shared", uses: 2, after: "E" });
    expect(plan.after).toEqual([]);
  });

  it("用冲突所在按钮的默认键判断同名条目，在其他单位默认键不同也可修复另一侧", () => {
    const shared = { binding_id: "Shared" };
    const units = [unit("U", cmd("A", 0, "R", shared)), unit("V", cmd("B", 0, "Q", shared), cmd("C", 1))];
    const plan = planBindings("smart", units, {}, {});
    expect(plan.draft).toEqual({ "C/V": "W" });
    expect(plan.after).toEqual([]);
  });

  it("不存在空闲字母时绝不解绑或抢占其他指令", () => {
    const keys = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].join(",");
    const plan = planBindings("smart", [unit("U", cmd("A", 0, keys), cmd("B", 1))], {}, {});
    expect(plan.changes).toEqual([]);
    expect(plan.after).toHaveLength(1);
    expect(plan.skipped[0].reason).toContain("空闲");
  });
});

describe("战役网格键位", () => {
  it("共用条目格位不一时跳过，还要撤回会导致其他战役新增冲突的网格键", () => {
    const units = [unit("U", cmd("A", 0, "X"), cmd("B", 1, "Y"))];
    const peers = [{ label: "战役二", units: [
      unit("U", cmd("A", 5, "K"), cmd("B", 1, "L"), cmd("C", 2, "W")),
    ] }];
    const result = planBindings("grid", units, {}, {}, false, peers);
    expect(result.changes).toEqual([]);
    expect(result.skipped.map((s) => s.reason)).toEqual(["其他战役的格位不同", "避免给其他战役新增冲突"]);
  });

  it("十五格同时换位，补上没有默认键的命令，不为临时重复键放弃整轮换位", () => {
    const units = [unit("U", ...[...GRID_KEYS].map((_, i) => cmd("C" + i, i,
      i === 14 ? "" : GRID_KEYS[(i + 1) % 14], { missing_default: i === 14 })))];
    const plan = planBindings("grid", units, {}, {});
    expect(plan.changes.map((row) => row.after).join("")).toBe("QWERTASDFGZXCVB");
    expect(plan.after).toEqual([]);
    expect(plan.skipped).toEqual([]);
  });

  it("自定义主键和解绑默认保留，明确允许替换时仍保留其他备用键和未保存草稿", () => {
    const units = [unit("U", cmd("A", 0), cmd("B", 1), cmd("C", 2))];
    const overrides = { "A/U": "Z,Ctrl+E,D", "B/U": "" }, draft = { "C/U": "K" };
    expect(planBindings("grid", units, overrides, draft).changes).toEqual([]);
    const plan = planBindings("grid", units, overrides, draft, true);
    expect(plan.draft).toEqual({ "A/U": "Q,Ctrl+E,D", "B/U": "W", "C/U": "K" });
    expect(plan.changes.every((row) => row.custom)).toBe(true);
    expect(plan.after).toEqual([]);
  });

  it("连锁撤回撞到受保护按键的方案，跳过跨格绑定与被其他条目依赖的回退名", () => {
    const units = [unit("U", cmd("A", 0, "E"), cmd("B", 1, "Q"), cmd("C", 2, "W"),
      cmd("D", 3, "J", { positions: [{ card: "a", slot: 3 }, { card: "b", slot: 4 }] }),
      cmd("Old", 5, "K", { binding_id: "Shared" })), unit("V", cmd("Shared", 6, "S"))];
    const overrides = { "A/U": "E" };
    const plan = planBindings("grid", units, overrides, {});
    expect(plan.changes).toEqual([]);
    expect(plan.skipped).toHaveLength(5);
    expect(newConflicts(campaignConflicts(units, overrides, plan.draft), plan.before)).toEqual([]);
  });
});
