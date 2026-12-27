import type { GameGlobalKey, HotkeyEntry } from "../../../api/types";
import type { GlobalCommand } from "./data";
import { type Conflict, fromSc2Combo, normalizeCombo, splitCombos } from "./format";

export interface KeyProtection {
  /** 全局命令能和普通技能同时触发时，冲突列表要能指明是谁占了键。 */
  owners: ReadonlyMap<string, Conflict["b"][]>;
  /** 包含只在特定状态生效的组合。智能分配也不借用这些键。 */
  reserved: ReadonlySet<string>;
}

// 没找到游戏、离线演示或资源不完整时，仍保护常用键。游戏表和账号改动逐层覆盖。
const FALLBACK: Array<[string, string, string]> = [
  ["IdleWorker", "空闲农民", "F1"], ["ArmySelect", "选择所有部队", "F2"],
  ["TownCamera", "主基地视角", "Backspace"], ["AlertRecall", "上次警报", "Space"],
  ["MenuGame", "游戏菜单", "F10"], ["ChatDefault", "聊天", "Enter,Slash"],
  ["SubgroupNext", "下一组", "Tab"], ["SubgroupPrev", "上一组", "Shift+Tab"],
  ["WarpIn", "选择所有折跃门", "W"], ["CameraLock", "锁定镜头", "C"],
  ["PTT", "按键说话", "Grave"], ["PauseGame", "暂停", "Pause"],
];
for (let i = 0; i < 10; i++) {
  for (const [action, name, mod] of [
    ["Recall", "选择", ""], ["Assign", "创建", "Ctrl+"], ["Append", "添加到", "Shift+"],
    ["AssignAndSteal", "独占", "Alt+"], ["AppendAndSteal", "独占添加到", "Alt+Shift+"],
  ]) FALLBACK.push(["ControlGroup" + action + i, name + "编队 " + i, mod + i]);
  if (i < 4) {
    FALLBACK.push(["CameraView" + i, "切换至位置 " + (i + 1), "F" + (i + 5)],
      ["CameraSave" + i, "创建位置 " + (i + 1), "Ctrl+F" + (i + 5)],
      ["HeroSelect" + i, "选择英雄 " + (i + 1), "F" + (i + 3)],
      ["CommanderAbility" + i, "指挥官技能 " + (i + 1), "Ctrl+" + "ZXCV"[i]]);
  }
}

const COMMAND_KEYS: Record<string, string> = {
  Attack: "A", Move: "M", MoveHoldPosition: "H", MovePatrol: "P", Stop: "S", Cancel: "Esc", Rally: "Y",
};

export const isSharedOrder = (id: string) => Object.hasOwn(COMMAND_KEYS, id);

const otherMode = /^(?:Observe|Leader|Replay|UIEditor|StatPanel|ToggleVersusModeSides)/i;
const conditional = /^(?:Target|CameraLock|WarpIn|AI|Dialog|Conversation|Cinematic|Inventory|Chat(?!Default)|Minimap.*View|Selection|Ping$|SmartCommand|GameTooltips)/i;
const canonical = (id: string) => id.replace(/^Global\//i, "").toLowerCase();

export function globalKeys(entries: HotkeyEntry[], defaults: GameGlobalKey[], overrides: Record<string, string>) {
  const suffix = entries.find((entry) => entry.section === "settings" && /^suffix$/i.test(entry.id))
    ?.value.trim().toUpperCase().replace(/^_/, "");
  const all = new Map<string, GlobalCommand>();
  for (const [id, name, hotkey] of FALLBACK) all.set(canonical(id), { id, name, hotkey: fromSc2Combo(hotkey) });
  const names = new Map<string, string>();
  let targetChoose = "";
  for (const { id, name, value, variants } of defaults) {
    const key = canonical(id);
    if (name) names.set(key, name);
    if (otherMode.test(id)) continue;
    const hotkey = fromSc2Combo((suffix && variants[suffix] !== undefined) ? variants[suffix] : value);
    if (key === "targetchoose") {
      targetChoose = hotkey;
      continue;
    }
    if (hotkey || all.has(key)) all.set(key, { id, name: name || all.get(key)?.name || id, hotkey });
  }

  const custom = new Set<string>();
  const reserved = new Set<string>();
  const owners = new Map<string, Conflict["b"][]>();
  for (const entry of entries) {
    if (entry.section !== "hotkeys") continue;
    const key = canonical(entry.id);
    const hotkey = fromSc2Combo(entry.value);
    if (key === "targetchoose") {
      targetChoose = hotkey;
      continue;
    }
    custom.add(key);
    all.set(key, { id: entry.id, name: names.get(key) ?? all.get(key)?.name ?? entry.id, hotkey });
  }

  for (const part of splitCombos(targetChoose)) reserved.add(normalizeCombo(part));
  const globals = [...all.values()];
  const active = globals.filter(({ id, name, hotkey }) => {
    const key = canonical(id);
    const overlaps = !otherMode.test(key) && !conditional.test(key);
    for (const combo of new Set(splitCombos(hotkey).map(normalizeCombo))) {
      if (!combo) continue;
      reserved.add(combo);
      if (!overlaps) continue;
      const list = owners.get(combo) ?? [];
      list.push({ id, name, global: true });
      owners.set(combo, list);
    }
    return overlaps;
  });
  for (const [id, fallback] of Object.entries(COMMAND_KEYS)) {
    for (const combo of splitCombos(overrides[id] ?? fallback)) reserved.add(normalizeCombo(combo));
  }
  // 英雄选择与镜头等默认键本来就在不同模式复用。只报告玩家改动造成的全局重复。
  const userBinding = (id: string) => custom.has(canonical(id));
  return { globals, active, userBinding, protection: { owners, reserved } satisfies KeyProtection };
}
