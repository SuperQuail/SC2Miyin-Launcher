/**
 * 热键组合的显示 / `.SC2Hotkeys` 文本互转。
 *
 * 录制结果来自 react-hotkeys-hook：它把 KeyboardEvent.code 归一化成小写键名
 * （`ctrl` / `a` / `backquote`）。这里只做纯函数转换，不碰 React。
 */

const MODIFIERS = new Set(["ctrl", "shift", "alt", "meta"]);
const MOD_ORDER = ["ctrl", "shift", "alt", "meta"];

const LABELS: Record<string, string> = {
  ctrl: "Ctrl",
  shift: "Shift",
  alt: "Alt",
  meta: "Win",
  escape: "Esc",
  enter: "Enter",
  space: "Space",
  tab: "Tab",
  backspace: "Backspace",
  delete: "Del",
  home: "Home",
  end: "End",
  pageup: "PgUp",
  pagedown: "PgDn",
  arrowup: "↑",
  arrowdown: "↓",
  arrowleft: "←",
  arrowright: "→",
  backquote: "`",
  equal: "=",
  minus: "-",
  bracketleft: "[",
  bracketright: "]",
  backslash: "\\",
  semicolon: ";",
  quote: "'",
  comma: "Comma",
  period: ".",
  slash: "/",
};

/** 一个键的显示名；未收录的键按首字母大写处理。 */
export function keyLabel(key: string): string {
  const lower = key.toLowerCase();
  if (LABELS[lower]) return LABELS[lower];
  if (/^[a-z]$/.test(lower) || /^f\d{1,2}$/.test(lower)) return lower.toUpperCase();
  return key.charAt(0).toUpperCase() + key.slice(1);
}

/** 是否存在主键：只按修饰键不构成可用组合。 */
export function hasMainKey(keys: Iterable<string>): boolean {
  for (const key of keys) if (!MODIFIERS.has(key.toLowerCase())) return true;
  return false;
}

/** 录制结果 -> 显示用的组合串（修饰键固定顺序）。 */
export function formatCombo(keys: Iterable<string>): string {
  const set = new Set<string>();
  for (const key of keys) set.add(key.toLowerCase());
  const mods = MOD_ORDER.filter((mod) => set.has(mod)).map(keyLabel);
  const main = [...set].filter((key) => !MODIFIERS.has(key)).sort().map(keyLabel);
  return [...mods, ...main].join("+");
}

const TO_SC2: Record<string, string> = {
  Ctrl: "Control",
  Win: "Meta",
  "`": "Grave",
  "=": "Equals",
  "-": "Minus",
  "[": "BracketOpen",
  "]": "BracketClose",
  "\\": "BackSlash",
  ";": "Semicolon",
  "'": "Quote",
  ",": "Comma",
  ".": "Period",
  "/": "Slash",
  "↑": "Up",
  "↓": "Down",
  "←": "Left",
  "→": "Right",
  Esc: "Escape",
  Del: "Delete",
  PgUp: "PageUp",
  PgDn: "PageDown",
  鼠标左键: "LeftMouseButton",
  鼠标右键: "RightMouseButton",
  鼠标中键: "MiddleMouseButton",
  鼠标侧后退: "BackMouseButton",
  鼠标侧前进: "ForwardMouseButton",
};

const FROM_SC2: Record<string, string> = {
  Control: "Ctrl",
  Meta: "Win",
  Grave: "`",
  Equals: "=",
  Minus: "-",
  BracketOpen: "[",
  BracketClose: "]",
  BackSlash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: "Comma",
  Period: ".",
  Slash: "/",
  Up: "↑",
  Down: "↓",
  Left: "←",
  Right: "→",
  Escape: "Esc",
  PageUp: "PgUp",
  PageDown: "PgDn",
  Delete: "Del",
  LeftMouseButton: "鼠标左键",
  RightMouseButton: "鼠标右键",
  MiddleMouseButton: "鼠标中键",
  BackMouseButton: "鼠标侧后退",
  ForwardMouseButton: "鼠标侧前进",
};

/** 一条命令的键位串：多个组合用半角逗号分隔（与 .SC2Hotkeys 一致）。 */
export function splitCombos(value: string): string[] {
  return value
    .split(",")
    .map((part) => part.trim())
    .filter(Boolean);
}

export function joinCombos(combos: string[]): string {
  return combos.join(",");
}

/** 替换第 index 个组合；重复的键只保留第一次出现。 */
export function replaceCombo(combos: string[], index: number, combo: string): string[] {
  const next = [...combos];
  if (index < 0 || index >= next.length) next.push(combo);
  else next[index] = combo;
  const seen = new Set<string>();
  return next.filter((item) => {
    const key = normalizeCombo(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** 主键：第一个组合。 */
export function primaryCombo(value: string): string {
  return splitCombos(value)[0] ?? "";
}

/** 显示串 -> .SC2Hotkeys 的写法（Ctrl -> Control，` -> Grave）；多个组合逐个转换。 */
export function toSc2Combo(combo: string): string {
  return splitCombos(combo)
    .map((item) =>
      item
        .split("+")
        .map((part) => part.trim()).map((part) => Object.hasOwn(TO_SC2, part) ? TO_SC2[part] : part)
        .join("+"),
    )
    .join(",");
}

/** .SC2Hotkeys 的写法 -> 显示串；保留全部备用键。 */
export function fromSc2Combo(value: string): string {
  return splitCombos(value)
    .map((item) =>
      item
        .split("+")
        .map((part) => part.trim()).map((part) => Object.hasOwn(FROM_SC2, part) ? FROM_SC2[part] : (/^[a-z]$/i.test(part) ? part.toUpperCase() : part))
        .join("+"),
    )
    .join(",");
}

const NORMAL_KEYS = new Map(Object.entries(FROM_SC2).map(([key, display]) =>
  [key.toLowerCase(), display.toLowerCase()]));

/** 用于比较大小写与修饰键顺序：Ctrl+A 与 a+control 视为同一个键。 */
export function normalizeCombo(combo: string): string {
  const parts = combo.split("+").map((part) => part.trim().toLowerCase()).filter(Boolean)
    .map((part) => NORMAL_KEYS.get(part) ?? part);
  const known = new Set(["ctrl", "control", "shift", "alt", "meta", "win"]);
  const mods = parts
    .filter((part) => known.has(part.toLowerCase()))
    .map((part) => {
      const lower = part.toLowerCase();
      return lower === "control" ? "ctrl" : lower === "win" ? "meta" : lower;
    })
    .sort();
  const main = parts
    .filter((part) => !known.has(part.toLowerCase()))
    .map((part) => part.toLowerCase())
    .sort();
  return [...mods, ...main].join("+");
}

export interface ParsedProfile {
  settings: Record<string, string>;
  hotkeys: Record<string, string>;
}

/** 读 .SC2Hotkeys：两段 INI，热键行是 `ID=键[,备用键]`。 */
export function parseProfile(text: string): ParsedProfile {
  const settings: Record<string, string> = {};
  const hotkeys: Record<string, string> = {};
  let section = "";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith(";") || line.startsWith("#")) continue;
    const head = /^\[(.+)\]$/.exec(line);
    if (head) {
      section = head[1].trim().toLowerCase();
      continue;
    }
    const at = line.indexOf("=");
    if (at < 0) continue;
    const key = line.slice(0, at).trim();
    const value = line.slice(at + 1).trim();
    if (!key) continue;
    if (section === "hotkeys" || section === "") hotkeys[key] = value;
    else settings[key] = value;
  }
  return { settings, hotkeys };
}

/** 生成 .SC2Hotkeys 文本；保持传入顺序以便比对。extras 是已写好 SC2 形式的行（如 TargetChoose）。 */
export function buildProfile(entries: Array<[string, string]>, extras: Array<[string, string]> = []): string {
  const lines = ["[Settings]", "AllowSetConflicts=1", "", "[Hotkeys]"];
  for (const [id, combo] of entries) {
    if (combo) lines.push(id + "=" + toSc2Combo(combo));
  }
  for (const [id, value] of extras) {
    if (value) lines.push(id + "=" + value);
  }
  return lines.join("\r\n") + "\r\n";
}

export interface Conflict {
  /** 冲突发生在哪张卡上（单位名 / 全局） */
  scope: string;
  /** 混编同屏时右侧命令所属的单位。 */
  otherScope?: string;
  /** 同组展示时保留卡页和条件边界。 */
  card?: string;
  context?: string;
  missing?: boolean;
  review?: string;
  /** 显示用的键位 */
  hotkey: string;
  a: { id: string; name: string };
  b: { id: string; name: string; global?: boolean };
}

/** 同一张命令卡里的重复键；未绑定的跳过。 */
export function findConflicts(
  scope: string,
  commands: Array<{ id: string; name: string; hotkey: string }>,
  canConflict?: (a: string, b: string) => boolean,
  globalKeys?: ReadonlyMap<string, Conflict["b"][]>,
): Conflict[] {
  const groups = new Map<string, Array<{ id: string; name: string; hotkey: string }>>();
  for (const command of commands) {
    const seen = new Set<string>();
    for (const combo of splitCombos(command.hotkey)) {
      const key = normalizeCombo(combo);
      if (!key || seen.has(key)) continue;
      seen.add(key);
      const list = groups.get(key) ?? [];
      list.push({ id: command.id, name: command.name, hotkey: combo });
      groups.set(key, list);
    }
  }
  const conflicts: Conflict[] = [];
  for (const [key, group] of groups) {
    for (const b of globalKeys?.get(key) ?? []) {
      for (const a of group) {
        conflicts.push({ scope, hotkey: a.hotkey, a: { id: a.id, name: a.name }, b });
      }
    }
    for (let index = 1; index < group.length; index += 1) {
      const b = group[index];
      // 战役的首个同键按钮可能在其他卡页，仍需比较其余命令。
      for (let previous = 0; previous < index; previous += 1) {
        const a = group[previous];
        if (canConflict && !canConflict(a.id, b.id)) continue;
        conflicts.push({
          scope,
          hotkey: a.hotkey,
          a: { id: a.id, name: a.name },
          b: { id: b.id, name: b.name },
        });
        if (!canConflict) break;
      }
    }
  }
  return conflicts;
}
