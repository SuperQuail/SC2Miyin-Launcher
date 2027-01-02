import { describe, expect, it } from "vitest";
import type { GameGlobalKey } from "../../../api/types";
import { globalKeys } from "./globalKeys";
import { normalizeCombo } from "./format";

const defaults: GameGlobalKey[] = [
  { id: "ControlGroupRecall9", name: "选择编组9", value: "9", variants: { NRS: "Minus" } },
  { id: "ObserverOnly", name: "观战", value: "E", variants: {} },
  { id: "LeaderArmy", name: "军队", value: "R", variants: {} },
  { id: "TestHero", name: "测试英雄", value: "Control+X,Grave", variants: { NRS: "" } },
];

describe("档案中实际生效的全局按键", () => {
  it("默认键支持布局后缀、空覆盖以及同一档案中的主键与备用键", () => {
    const settings = { section: "settings", id: "Suffix", value: "_nrs" };
    const byDefault = globalKeys([settings], defaults, {});
    expect(byDefault.protection.owners.get("-")?.[0].id).toBe("ControlGroupRecall9");
    expect(byDefault.protection.owners.has("9")).toBe(false);
    expect(byDefault.protection.owners.get("ctrl+x")?.map((x) => x.id)).not.toContain("TestHero");

    const { protection, globals } = globalKeys([settings,
      { section: "hotkeys", id: "ControlGroupRecall9", value: "K,Shift+Control+T" },
      { section: "hotkeys", id: "ArmySelect", value: "" },
      { section: "hotkeys", id: "Global/IdleWorker", value: "F7" },
    ], defaults, {});
    expect(protection.owners.get("k")).toEqual([{ id: "ControlGroupRecall9", name: "选择编组9", global: true }]);
    expect(protection.owners.has(normalizeCombo("T+Ctrl+Shift"))).toBe(true);
    expect(protection.owners.has("-")).toBe(false);
    expect(protection.owners.has("f2")).toBe(false);
    expect(protection.owners.has("f1")).toBe(false);
    expect(globals.filter((x) => x.id.endsWith("IdleWorker"))).toHaveLength(1);
  });

  it("目标选择键按当前布局保留，同时服从档案的完整覆盖和清空", () => {
    const keys = [{ id: "TargetChoose", name: "选择目标", value: "LeftMouseButton", variants: { NRS: "LeftMouseButton,Q" } }];
    const layout = { section: "settings", id: "Suffix", value: "_NRS" };
    expect(globalKeys([layout], keys, {}).protection.reserved.has("q")).toBe(true);
    const custom = { section: "hotkeys", id: "TargetChoose", value: "E" };
    const { protection } = globalKeys([layout, custom], keys, {});
    expect(protection.reserved.has("e")).toBe(true);
    expect(protection.reserved.has("q")).toBe(false);
    expect(globalKeys([layout, { ...custom, value: "" }], keys, {}).protection.reserved.has("q")).toBe(false);
  });

  it("观战默认键不误报，档案中自定义的特殊键和通用命令也不能借用", () => {
    const { protection } = globalKeys([
      { section: "hotkeys", id: "ObserveAllPlayers", value: "V" },
      { section: "hotkeys", id: "TargetChoose", value: "LeftMouseButton,J" },
    ], defaults, { Move: "L,N" });
    for (const combo of ["e", "r", "v", "j", "l", "n"]) expect(protection.owners.has(combo)).toBe(false);
    for (const combo of ["v", "j", "l", "n"]) expect(protection.reserved.has(combo)).toBe(true);
    for (const combo of ["e", "r", "m"]) expect(protection.reserved.has(combo)).toBe(false);
  });
});
