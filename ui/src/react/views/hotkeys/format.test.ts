import { describe, expect, it } from "vitest";

import {
  buildProfile,
  findConflicts,
  formatCombo,
  fromSc2Combo,
  joinCombos,
  normalizeCombo,
  parseProfile,
  primaryCombo,
  replaceCombo,
  splitCombos,
  toSc2Combo,
} from "./format";

describe("热键显示", () => {
  it("修饰键按固定顺序排在前面", () => {
    expect(formatCombo(["a", "shift", "ctrl"])).toBe("Ctrl+Shift+A");
    expect(formatCombo(["backquote"])).toBe("`");
    expect(formatCombo(["ctrl"])).toBe("Ctrl");
  });

  it("只在有主键时才算可用组合", () => {
    expect(formatCombo(["ctrl", "shift"])).toBe("Ctrl+Shift");
  });
});

describe(".SC2Hotkeys 文本", () => {
  it("显示名与 SC2 键名互转", () => {
    expect(toSc2Combo("Ctrl+Shift+A")).toBe("Control+Shift+A");
    expect(toSc2Combo("Ctrl+`")).toBe("Control+Grave");
    expect(fromSc2Combo("Control+Grave")).toBe("Ctrl+`");
    expect(fromSc2Combo("Shift+1,Shift+2")).toBe("Shift+1,Shift+2");
    expect(fromSc2Combo("Control+A,BackMouseButton")).toBe("Ctrl+A,鼠标侧后退");
    expect(toSc2Combo("Ctrl+A,鼠标侧后退")).toBe("Control+A,BackMouseButton");
  });

  it("保留逗号和翻页键作为备用键", () => {
    const keys = "Control+Comma,PageUp,PageDown,Comma";
    expect(formatCombo(["ctrl", "comma"])).toBe("Ctrl+Comma");
    expect(splitCombos(fromSc2Combo(keys))).toEqual(["Ctrl+Comma", "PgUp", "PgDn", "Comma"]);
    expect(toSc2Combo(fromSc2Combo(keys))).toBe(keys);
  });

  it("导入导出能往返", () => {
    const text = buildProfile([
      ["Barracks/TrainMarine", "A"],
      ["SCV/BuildBarracks", "Ctrl+Shift+B"],
    ]);
    expect(text).toContain("[Hotkeys]");
    expect(text).toContain("SCV/BuildBarracks=Control+Shift+B");
    const parsed = parseProfile(text);
    expect(parsed.hotkeys["Barracks/TrainMarine"]).toBe("A");
    expect(parsed.settings.AllowSetConflicts).toBe("1");
  });

  it("多个组合按逗号拆分与合并", () => {
    expect(splitCombos("A, B ,")).toEqual(["A", "B"]);
    expect(joinCombos(["A", "B"])).toBe("A,B");
    expect(primaryCombo("A,B")).toBe("A");
    expect(toSc2Combo("Ctrl+A,Shift+B")).toBe("Control+A,Shift+B");
  });

  it("替换指定位置的组合并去重", () => {
    expect(replaceCombo(["S", "E", "F"], 1, "Q")).toEqual(["S", "Q", "F"]);
    expect(replaceCombo(["S", "E"], 1, "S")).toEqual(["S"]);
    expect(replaceCombo([], 0, "Q")).toEqual(["Q"]);
  });

  it("比较时忽略大小写和修饰键顺序", () => {
    expect(normalizeCombo("shift+Control+A")).toBe("ctrl+shift+a");
    expect(normalizeCombo("A")).toBe("a");
  });
});

describe("冲突检查", () => {
  it("同一张卡里的重复键会被列出", () => {
    const conflicts = findConflicts("测试", [
      { id: "a", name: "甲", hotkey: "S" },
      { id: "b", name: "乙", hotkey: "S" },
      { id: "c", name: "丙", hotkey: "R" },
    ]);
    expect(conflicts).toHaveLength(1);
    expect(conflicts[0].a.name).toBe("甲");
    expect(conflicts[0].b.name).toBe("乙");
  });

  it("备用键也参与冲突", () => {
    const conflicts = findConflicts("测试", [
      { id: "a", name: "甲", hotkey: "A,Q" },
      { id: "b", name: "乙", hotkey: "Q" },
    ]);
    expect(conflicts).toHaveLength(1);
    expect(conflicts[0].hotkey).toBe("Q");
  });

  it("未绑定不参与比较", () => {
    expect(findConflicts("测试", [
      { id: "a", name: "甲", hotkey: "" },
      { id: "b", name: "乙", hotkey: "" },
    ])).toHaveLength(0);
  });
});
