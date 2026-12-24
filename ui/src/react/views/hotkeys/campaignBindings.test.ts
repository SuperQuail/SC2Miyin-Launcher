import { describe, expect, it } from "vitest";
import type { CampaignUnit, CampaignUnitCommand } from "../../../api/types";
import { binding, campaignChanges, campaignConflicts, newConflicts } from "./campaignBindings";

function cmd(button: string, slot: number, extra: Partial<CampaignUnitCommand> = {}): CampaignUnitCommand {
  return { button, name: button, key: "Q", slot, ...extra };
}
function unit(id: string, ...commands: CampaignUnitCommand[]): CampaignUnit {
  return { id, name: "同名单位", group: "测试", commands };
}

describe("战役热键档和冲突范围", () => {
  it("未知默认键可设置和显式清除，已有空值不回退到默认键", () => {
    const unknown = cmd("Heal", 0, { missing_default: true, key: "" });
    const units = [unit("U", unknown, cmd("Fire", 1))];
    const cleared = { "Heal/U": "", "Fire/U": "" };
    expect(campaignChanges(units, { "Heal/U": "" }, {})).toEqual([
      { section: "commands", id: "Heal/U", value: "" },
    ]);
    expect(campaignChanges(units, cleared, cleared)).toEqual([]);
    expect(binding("U", units[0].commands[1], cleared)).toBe("");
    expect(campaignChanges(units, { "Heal/U": "Ctrl+F,R" }, cleared)[0].value).toBe("Control+F,R");
  });

  it("一般别名按单位存，通用别名的草稿、写入和显式空值跨单位共用", () => {
    const shared = cmd("Lockdown", 0, { binding_id: "CloakOnReaper" });
    const local = cmd("Old", 1, { binding_id: "New/U" });
    const units = [unit("U", shared, local), unit("V", shared)];
    const draft = { CloakOnReaper: "Ctrl+D", "New/U": "Z" };
    expect(binding("V", shared, { "Lockdown/V": "B" }, draft)).toBe("Ctrl+D");
    expect(binding("U", local, { "Old/U": "R", "New/U": "" })).toBe("");
    expect(binding("V", shared, { CloakOnReaper: "", "Lockdown/V": "B" })).toBe("");
    expect(campaignChanges(units, draft, {})).toEqual([
      { section: "commands", id: "CloakOnReaper", value: "Control+D" },
      { section: "commands", id: "New/U", value: "Z" },
    ]);
  });

  it("同名单位、跨页、同格、共用绑定和同一个切换组不互相报警", () => {
    const a = cmd("A", 0, { binding_id: "Shared", hotkey_set: "switch" });
    const b = cmd("B", 0);
    const other = cmd("C", 1, { positions: [{ card: "build", slot: 1 }] });
    expect(campaignConflicts([unit("U", a, b, other), unit("V", cmd("F", 1))], {})).toEqual([]);
    expect(campaignConflicts([unit("U", a, cmd("D", 1, { binding_id: "Shared" }))], {})).toEqual([]);
    expect(campaignConflicts([unit("U", a, cmd("E", 1, { hotkey_set: "switch" }))], {})).toEqual([]);
  });

  it("其他页上的首个同键按钮不遮掉后面两项的冲突，重复备用键只计一次", () => {
    const a = cmd("A", 0, { key: "Control+Shift+R" });
    const b = cmd("B", 1, { key: "T,Shift+Ctrl+r,ctrl+shift+R", positions: [{ card: "more", slot: 1 }] });
    const c = cmd("C", 1, { key: "", positions: [{ card: "other", slot: 1 }, { card: "more", slot: 2 }] });
    const units = [unit("U", a, b, c)];
    const old = campaignConflicts(units, { "C/U": "Q,Control+Shift+R" });
    expect(old.map(({ a, b }) => [a.id, b.id])).toEqual([["B", "C"]]);
    const next = campaignConflicts(units, {}, { "C/U": "Ctrl+Shift+R,T" });
    expect(newConflicts(next, old).map((c) => c.hotkey)).toEqual(["T"]);
    expect(campaignConflicts(units, { "C/U": "T" }, { "C/U": "" })).toEqual([]);
  });
});
