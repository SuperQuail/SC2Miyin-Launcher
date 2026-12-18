import { GLOBAL_COMMANDS, UNITS, type GlobalCommand, type HotkeyUnit } from "./data";
import { buildProfile, findConflicts, toSc2Combo, type Conflict } from "./format";

export interface QuickCast {
  enabled: boolean;
  /** 除左键外要追加到 TargetChoose 的键（显示形式，如 "Q" / "Ctrl+1"）。 */
  keys: string[];
}

export interface Preset {
  id: string;
  name: string;
  note: string;
  overrides: Record<string, string>;
  /** 解析自 .SC2Hotkeys 的其余条目（命令 ID -> 键位）。 */
  raw: Record<string, string>;
  quickCast: QuickCast;
}

export interface PresetStore {
  activeId: string;
  presets: Preset[];
}

const STORAGE_KEY = "miyin.hotkeys.demo.v2";

/** SC2 的快捷施法底键：LeftMouseButton 始终保留。 */
export const QUICK_CAST_BASE = "LeftMouseButton";

const GRID_OVERRIDES: Record<string, string> = {
  "Marine/Barracks": "Q",
  "Marauder/Barracks": "W",
  "Reaper/Barracks": "E",
  "Ghost/Barracks": "R",
  Zealot: "Q",
  Stalker: "W",
  Sentry: "E",
  "Zergling/Larva": "Q",
  Queen: "R",
  "Hydralisk/Larva": "W",
  "Roach/Larva": "E",
};

const COOP_OVERRIDES: Record<string, string> = {
  "Barracks/SCV": "B",
};

export const SEED_PRESETS: Preset[] = [
  {
    id: "standard",
    name: "标准改版",
    note: "原版键位，含一处手动改动",
    overrides: {},
    raw: {},
    quickCast: { enabled: false, keys: [] },
  },
  {
    id: "grid",
    name: "网格 QWER",
    note: "生产键位集中到 QWER，启用快捷施法",
    overrides: GRID_OVERRIDES,
    raw: {},
    quickCast: { enabled: true, keys: ["Q", "W", "E", "R"] },
  },
  {
    id: "coop",
    name: "合作 · 英雄键",
    note: "自定义英雄单独使用一套键位",
    overrides: COOP_OVERRIDES,
    raw: {},
    quickCast: { enabled: true, keys: ["Q", "W", "E"] },
  },
];

export function readStore(): PresetStore {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PresetStore>;
      const list = Array.isArray(parsed.presets) ? parsed.presets : [];
      if (list.length > 0 && list.every((item) => item && typeof item.id === "string")) {
        const activeId = list.some((item) => item.id === parsed.activeId)
          ? String(parsed.activeId)
          : list[0].id;
        const presets = list.map((item) => ({ ...item, raw: item.raw ?? {} })) as Preset[];
        return { activeId, presets };
      }
    }
  } catch {
    // 坏档就当没有，回种子
  }
  return { activeId: SEED_PRESETS[0].id, presets: SEED_PRESETS };
}

export function writeStore(store: PresetStore): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
  } catch {
    // 演示模式写不进去也不影响预览
  }
}

export function deriveUnits(overrides: Record<string, string>): HotkeyUnit[] {
  const apply = (command: HotkeyUnit["commands"][number]) =>
    command.id in overrides ? { ...command, hotkey: overrides[command.id] } : command;
  return UNITS.map((unit) => ({
    ...unit,
    commands: unit.commands.map(apply),
    cards: unit.cards?.map((card) => ({ ...card, commands: card.commands.map(apply) })),
  }));
}

export function deriveGlobals(overrides: Record<string, string>): GlobalCommand[] {
  return GLOBAL_COMMANDS.map((command) =>
    command.id in overrides ? { ...command, hotkey: overrides[command.id] } : command,
  );
}

export function deriveConflicts(units: HotkeyUnit[], globals: GlobalCommand[]): Conflict[] {
  return [
    ...units.flatMap((unit) => {
      const cards = unit.cards?.length ? unit.cards : [{ name: "命令", commands: unit.commands }];
      return cards.flatMap((card) => findConflicts(unit.name, card.commands));
    }),
    ...findConflicts("全局", globals),
  ];
}

/** 预设卡片上的两个数：改了几条、几处冲突。 */
export function presetSummary(preset: Preset): { edited: number; conflicts: number } {
  const units = deriveUnits(preset.overrides);
  const globals = deriveGlobals(preset.overrides);
  return {
    edited: Object.keys(preset.overrides).length,
    conflicts: deriveConflicts(units, globals).length,
  };
}

/** 把一个键加进 / 移出快捷施法列表；空列表自动关掉开关。 */
export function toggleQuickCastKey(quickCast: QuickCast, key: string): QuickCast {
  const keys = quickCast.keys.includes(key)
    ? quickCast.keys.filter((item) => item !== key)
    : [...quickCast.keys, key];
  return { enabled: keys.length > 0, keys };
}

/** `.SC2Hotkeys` 的 TargetChoose 行；未启用或没选键时返回空串。 */
export function quickCastLine(quickCast: QuickCast): string {
  if (!quickCast.enabled || quickCast.keys.length === 0) return "";
  return [QUICK_CAST_BASE, ...quickCast.keys.map(toSc2Combo)].join(",");
}

function entriesFor(preset: Preset): Array<[string, string]> {
  const entries: Array<[string, string]> = [];
  for (const unit of deriveUnits(preset.overrides)) {
    for (const command of unit.commands) entries.push([command.id, command.hotkey]);
  }
  for (const command of deriveGlobals(preset.overrides)) entries.push([command.id, command.hotkey]);
  for (const [id, combo] of Object.entries(preset.raw)) {
    if (combo) entries.push([id, combo]);
  }
  return entries;
}

/** 一个预设的完整 .SC2Hotkeys 文本（含快捷施法行）。 */
export function profileText(preset: Preset): string {
  const extras: Array<[string, string]> = [];
  const line = quickCastLine(preset.quickCast);
  if (line) extras.push(["TargetChoose", line]);
  return buildProfile(entriesFor(preset), extras);
}

const KEY_ORDER = "QWERASDFZXCVTGBYHNUJMIKOLP1234567890";

/** 快捷施法的候选键：当前预设里所有"单键"命令，按 QWERTY 顺序排。 */
export function quickCastCandidates(units: HotkeyUnit[], extra: string[] = []): string[] {
  const keys = new Set<string>();
  for (const unit of units) {
    for (const command of unit.commands) {
      if (!command.hotkey || command.hotkey.includes("+")) continue;
      if (/^[A-Z0-9]$/.test(command.hotkey)) keys.add(command.hotkey);
    }
  }
  for (const key of extra) keys.add(key);
  return [...keys].sort((a, b) => {
    const left = KEY_ORDER.indexOf(a);
    const right = KEY_ORDER.indexOf(b);
    return (left < 0 ? 99 : left) - (right < 0 ? 99 : right);
  });
}

/** 打开开关但还没选键时，给一个能用的起点。 */
export function defaultQuickCastKeys(units: HotkeyUnit[]): string[] {
  return quickCastCandidates(units).slice(0, 4);
}

export function newPresetId(): string {
  return "p" + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
}
