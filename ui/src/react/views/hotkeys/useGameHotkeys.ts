import { useEffect, useMemo, useState } from "react";

import { api } from "../../../api/bridge";
import type { HotkeyEntry, GameGlobalKey } from "../../../api/types";
import { globalKeys } from "./globalKeys";
import { useHotkeyProfile } from "./useHotkeyProfile";
import { UNITS, type HotkeyCommand, type HotkeyUnit } from "./data";
import { findConflicts, fromSc2Combo, toSc2Combo, type Conflict } from "./format";

export interface QuickCast {
  enabled: boolean;
  keys: string[];
}

const QUICK_CAST_ID = "TargetChoose";
const QUICK_CAST_BASE = "LeftMouseButton";

function withOverrides(overrides: Record<string, string>, defaults: GameGlobalKey[] | null, suffix?: string): HotkeyUnit[] {
  const orders = Object.fromEntries((defaults ?? []).filter((item) => item.command)
    .map((item) => [item.id, fromSc2Combo((suffix ? item.variants[suffix] : undefined) ?? item.value)]));
  overrides = { ...orders, ...overrides };
  const apply = (command: HotkeyCommand): HotkeyCommand =>
    command.id in overrides ? { ...command, hotkey: overrides[command.id] } : command;
  return UNITS.map((unit) => ({
    ...unit,
    commands: unit.commands.map(apply),
    cards: unit.cards?.map((card) => ({ ...card, commands: card.commands.map(apply) })),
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
export function useGameHotkeys(notify: (kind: "info" | "success" | "error", text: string) => void,
  pending?: { path: string; changes: HotkeyEntry[] }) {
  const profile = useHotkeyProfile(notify, true);
  const { entries, writeChanges } = profile;
  const [defaults, setDefaults] = useState<GameGlobalKey[] | null>(null);
  useEffect(() => {
    let active = true;
    void api.hotkeyDefaults().catch(() => []).then((keys) => { if (active) setDefaults(keys); });
    return () => {
      active = false;
      void api.releaseHotkeyAssets().catch(() => {});
    };
  }, []);

  const overrides = useMemo(() => {
    const map: Record<string, string> = Object.create(null);
    for (const entry of entries) {
      if (entry.section === "commands") {
        map[entry.id] = fromSc2Combo(entry.value);
      }
    }
    return map;
  }, [entries]);

  const { globals, active, protection, userBinding } = useMemo(
    () => globalKeys(entries, defaults ?? [], overrides, pending?.path === profile.active?.path ? pending?.changes : undefined),
    [entries, defaults, overrides, pending, profile.active],
  );
  const units = useMemo(() => withOverrides(overrides, defaults, protection.suffix),
    [overrides, defaults, protection.suffix]);
  const quickCast = useMemo(() => quickCastFrom(entries), [entries]);
  const conflicts = useMemo((): Conflict[] => {
    const clashes = units.flatMap((unit) => {
      const cards = unit.cards?.length ? unit.cards : [{ name: "命令", commands: unit.commands }];
      return cards.flatMap((card) => {
        const slots = new Map(card.commands.map((c) => [c.id, c.slot]));
        return findConflicts(unit.id, card.commands, (a, b) => slots.get(a) !== slots.get(b), protection.owners);
      });
    });
    return [...clashes, ...findConflicts("全局", active, (a, b) => userBinding(a) || userBinding(b))];
  }, [units, active, protection, userBinding]);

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
    protection,
    defaultsReady: defaults !== null,
    canPlan: !!defaults && ["ControlGroupRecall0", "TargetChoose", "IdleWorker"]
      .every((id) => defaults.some((item) => item.id === id)) &&
      !["GLS", "GRS"].includes(protection.suffix ?? ""),
    quickCast,
    conflicts,
    overrides,
    edited: Object.keys(overrides).length,
    setHotkey,
    setGlobalHotkey,
    setQuickCast,
  };
}
