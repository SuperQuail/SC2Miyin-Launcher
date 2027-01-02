import { describe, expect, it } from "vitest";

import type { HotkeyUnit } from "./data";
import {
  SEED_PRESETS,
  deriveConflicts,
  presetSummary,
  profileText,
  quickCastCandidates,
  quickCastLine,
  toggleQuickCastKey,
} from "./presets";

describe("预设", () => {
  it("同一单位内的重复键才算冲突，不同单位不算", () => {
    const unit = (id: string, commands: HotkeyUnit["commands"]): HotkeyUnit => ({
      id,
      name: id,
      role: "",
      race: "terran",
      commands,
    });
    const repeated = unit("a", [
      { id: "a1", name: "a1", hotkey: "Q", slot: 0, kind: "train" },
      { id: "a2", name: "a2", hotkey: "Q", slot: 1, kind: "train" },
    ]);
    const other = unit("b", [
      { id: "b1", name: "b1", hotkey: "Q", slot: 0, kind: "train" },
    ]);
    expect(deriveConflicts([repeated, other], [])).toHaveLength(1);
    expect(presetSummary(SEED_PRESETS[0]).conflicts).toBe(0);
  });

  it("快捷施法行只在启用且选了键时出现", () => {
    expect(quickCastLine({ enabled: false, keys: ["Q"] })).toBe("");
    expect(quickCastLine({ enabled: true, keys: [] })).toBe("");
    expect(quickCastLine({ enabled: true, keys: ["Q", "W"] })).toBe("LeftMouseButton,Q,W");
  });

  it("解析出的原始条目会进入导出文本", () => {
    const preset = { ...SEED_PRESETS[0], raw: { "Custom/Ability": "Ctrl+Q" } };
    expect(profileText(preset)).toContain("Custom/Ability=Control+Q");
  });

  it("导出的档带上 TargetChoose 与命令覆盖行", () => {
    const text = profileText({ ...SEED_PRESETS[0], overrides: { "Marine/Barracks": "Q" },
      quickCast: { enabled: true, keys: ["Q", "W", "E", "R"] } });
    expect(text).toContain("TargetChoose=LeftMouseButton,Q,W,E,R");
    expect(text).toContain("Marine/Barracks=Q");
  });
});

describe("快捷施法开关", () => {
  it("加键后自动启用，移掉最后一个键自动关闭", () => {
    const added = toggleQuickCastKey({ enabled: false, keys: [] }, "Q");
    expect(added).toEqual({ enabled: true, keys: ["Q"] });
    const second = toggleQuickCastKey(added, "W");
    expect(second.keys).toEqual(["Q", "W"]);
    const removed = toggleQuickCastKey(second, "Q");
    expect(removed).toEqual({ enabled: true, keys: ["W"] });
    expect(toggleQuickCastKey(removed, "W")).toEqual({ enabled: false, keys: [] });
  });
});

describe("快捷施法候选", () => {
  it("只收单键命令，按 QWERTY 顺序排", () => {
    const unit: HotkeyUnit = {
      id: "u",
      name: "u",
      role: "",
      race: "terran",
      commands: [
        { id: "a", name: "a", hotkey: "E", slot: 0, kind: "train" },
        { id: "b", name: "b", hotkey: "Ctrl+1", slot: 1, kind: "train" },
        { id: "c", name: "c", hotkey: "Q", slot: 2, kind: "train" },
      ],
    };
    expect(quickCastCandidates([unit])).toEqual(["Q", "E"]);
  });
});
