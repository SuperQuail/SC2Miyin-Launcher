import { useMemo } from "react";

import type { HotkeyEntry } from "../../../api/types";
import { useHotkeyProfile } from "./useHotkeyProfile";
import { UNITS, type GlobalCommand, type HotkeyCommand, type HotkeyUnit } from "./data";
import { findConflicts, fromSc2Combo, toSc2Combo, type Conflict } from "./format";

export interface QuickCast {
  enabled: boolean;
  keys: string[];
}

const HOTKEY_LABELS: Record<string, string> = {
  CommanderAbility0: "指挥官技能 0",
  CommanderAbility1: "指挥官技能 1",
  CommanderAbility2: "指挥官技能 2",
  CommanderAbility3: "指挥官技能 3",
  HeroSelect0: "英雄选择 0",
  HeroSelect1: "英雄选择 1",
  HeroSelect2: "英雄选择 2",
  IdleWorker: "空闲农民",
  BaseCamera: "主基地视角",
  MenuGame: "游戏菜单",
  Chat: "聊天",
  ScoreScreen: "计分板",
  Pause: "暂停",
};

const QUICK_CAST_ID = "TargetChoose";
const QUICK_CAST_BASE = "LeftMouseButton";

function withOverrides(overrides: Record<string, string>): HotkeyUnit[] {
  const apply = (command: HotkeyCommand): HotkeyCommand =>
    command.id in overrides ? { ...command, hotkey: overrides[command.id] } : command;
  return UNITS.map((unit) => ({
    ...unit,
    commands: unit.commands.map(apply),
    cards: unit.cards?.map((card) => ({ ...card, commands: card.commands.map(apply) })),
  }));
}

function globalsFrom(entries: HotkeyEntry[]): GlobalCommand[] {
  return entries
    .filter((entry) => entry.section === "hotkeys" && entry.id !== QUICK_CAST_ID)
    .map((entry) => ({
      id: entry.id,
      name: HOTKEY_LABELS[entry.id] ?? entry.id,
      hotkey: fromSc2Combo(entry.value),
    }));
}

function quickCastFrom(entries: HotkeyEntry[]): QuickCast {
  const entry = entries.find(
    (item) => item.section === "hotkeys" && item.id === QUICK_CAST_ID,
  );
  const parts = (entry?.value ?? "")
    .split(",")
    .map((part) => part.trim())
    .filter(Boolean);
  const keys = parts
    .filter((part) => part.toLowerCase() !== QUICK_CAST_BASE.toLowerCase())
    .map((part) => fromSc2Combo(part));
  return { enabled: keys.length > 0, keys };
}

/** 以账号里实际生效的 .SC2Hotkeys 为准；所有修改写回该文件。 */
export function useGameHotkeys(notify: (kind: "info" | "success" | "error", text: string) => void) {
  const profile = useHotkeyProfile(notify, true);
  const { entries, writeChanges } = profile;

  const overrides = useMemo(() => {
    const map: Record<string, string> = Object.create(null);
    for (const entry of entries) {
      if (entry.section === "commands") {
        map[entry.id] = fromSc2Combo(entry.value);
      }
    }
    return map;
  }, [entries]);

  const units = useMemo(() => withOverrides(overrides), [overrides]);
  const globals = useMemo(() => globalsFrom(entries), [entries]);
  const quickCast = useMemo(() => quickCastFrom(entries), [entries]);
  const conflicts = useMemo((): Conflict[] => {
    return [
      ...units.flatMap((unit) => {
        const cards = unit.cards?.length ? unit.cards : [{ name: "命令", commands: unit.commands }];
        return cards.flatMap((card) => findConflicts(unit.name, card.commands));
      }),
      ...findConflicts("全局", globals),
    ];
  }, [units, globals]);

  function setHotkey(id: string, value: string) {
    return writeChanges([{ section: "commands", id, value: toSc2Combo(value) }]);
  }

  function setGlobalHotkey(id: string, value: string) {
    return writeChanges([{ section: "hotkeys", id, value: toSc2Combo(value) }]);
  }

  function setQuickCast(next: QuickCast) {
    const value = [QUICK_CAST_BASE, ...next.keys.map(toSc2Combo)].join(",");
    return writeChanges([{ section: "hotkeys", id: QUICK_CAST_ID, value }]);
  }

  return {
    ...profile,
    units,
    globals,
    quickCast,
    conflicts,
    overrides,
    edited: Object.keys(overrides).length,
    setHotkey,
    setGlobalHotkey,
    setQuickCast,
  };
}
