import { useEffect, useSyncExternalStore } from "react";

/**
 * 顶栏标签页显示模式（设置页的「标签页模式」）。
 *
 * - 精简模式：战役 / 自制战役 / 设置；
 * - 标准模式（默认）：除模组、开发、存档之外的全部标签页；
 * - 自定义模式：自由勾选；战役 / 自制战役 / 设置始终显示且不能取消。
 *
 * 本机界面偏好，存 `localStorage`，不进 data/。
 */
export type TabMode = "simple" | "standard" | "custom";

/** 所有可选的顶栏标签页。`dev` 是独立入口（整页跳去开发者页），固定在最右。 */
export type TabId =
  | "campaigns"
  | "custom"
  | "hotkeys"
  | "catalog"
  | "wheel"
  | "bilibili"
  | "mods"
  | "saves"
  | "settings"
  | "dev";

export interface TabDef {
  id: TabId;
  label: string;
  /** 始终显示，不能取消勾选。 */
  required?: boolean;
}

/** 全部标签页，顺序即顶栏从左到右的顺序。 */
export const TAB_DEFS: TabDef[] = [
  { id: "campaigns", label: "战役", required: true },
  { id: "custom", label: "自制战役", required: true },
  { id: "hotkeys", label: "快捷键设置" },
  { id: "catalog", label: "战役库" },
  { id: "wheel", label: "转盘" },
  { id: "bilibili", label: "哔哩哔哩" },
  { id: "mods", label: "模组" },
  { id: "saves", label: "存档" },
  { id: "settings", label: "设置", required: true },
  { id: "dev", label: "开发" },
];

export const TAB_MODE_KEY = "miyin.tabMode";
export const TAB_CUSTOM_KEY = "miyin.tabCustom";

const TAB_IDS = TAB_DEFS.map((tab) => tab.id);
const REQUIRED_IDS = TAB_DEFS.filter((tab) => tab.required).map((tab) => tab.id);
const SIMPLE_IDS: TabId[] = ["campaigns", "custom", "settings"];
/** 标准模式：全部标签页去掉模组 / 开发 / 存档。 */
const STANDARD_EXCLUDED: TabId[] = ["mods", "dev", "saves"];

export interface TabModeState {
  mode: TabMode;
  /** 自定义模式下勾选的标签页（必选框始终在内）。 */
  custom: TabId[];
  /** 当前实际显示的标签页（按顶栏顺序）。 */
  visible: TabId[];
}

function isTabId(value: unknown): value is TabId {
  return typeof value === "string" && TAB_IDS.includes(value as TabId);
}

/** 补上必选项、去掉未知项，并按顶栏顺序排列。 */
export function normalizeCustom(ids: TabId[]): TabId[] {
  const wanted = new Set<TabId>([...REQUIRED_IDS, ...ids.filter(isTabId)]);
  return TAB_DEFS.filter((tab) => wanted.has(tab.id)).map((tab) => tab.id);
}

/** 某个模式下实际显示哪些标签页。 */
export function visibleTabs(mode: TabMode, custom: TabId[]): TabId[] {
  if (mode === "simple") return [...SIMPLE_IDS];
  if (mode === "custom") return normalizeCustom(custom);
  return TAB_DEFS.filter((tab) => !STANDARD_EXCLUDED.includes(tab.id)).map((tab) => tab.id);
}

function readStored(): { mode: TabMode; custom: TabId[] } {
  let mode: TabMode = "standard";
  let custom: TabId[] = [...REQUIRED_IDS];
  try {
    const rawMode = localStorage.getItem(TAB_MODE_KEY);
    if (rawMode === "simple" || rawMode === "standard" || rawMode === "custom") mode = rawMode;
    const rawCustom = localStorage.getItem(TAB_CUSTOM_KEY);
    if (rawCustom) {
      const parsed: unknown = JSON.parse(rawCustom);
      if (Array.isArray(parsed)) custom = normalizeCustom(parsed.filter(isTabId));
    }
  } catch {
    // 读到坏数据就按默认处理。
  }
  return { mode, custom };
}

function buildSnapshot(mode: TabMode, custom: TabId[]): TabModeState {
  return { mode, custom: normalizeCustom(custom), visible: visibleTabs(mode, custom) };
}

const initial = readStored();
let snapshot: TabModeState = buildSnapshot(initial.mode, initial.custom);
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) listener();
}

function persist(): void {
  try {
    localStorage.setItem(TAB_MODE_KEY, snapshot.mode);
    localStorage.setItem(TAB_CUSTOM_KEY, JSON.stringify(snapshot.custom));
  } catch {
    // 存不了就只在当次生效。
  }
}

function update(mode: TabMode, custom: TabId[]): void {
  snapshot = buildSnapshot(mode, custom);
  persist();
  emit();
}

export function tabModeState(): TabModeState {
  return snapshot;
}

export function setTabMode(mode: TabMode): void {
  if (snapshot.mode === mode) return;
  update(mode, snapshot.custom);
}

/** 自定义模式下勾选 / 取消一个标签页；必选标签页无法取消。 */
export function setCustomTab(id: TabId, shown: boolean): void {
  if (REQUIRED_IDS.includes(id)) return;
  const next = shown ? [...snapshot.custom, id] : snapshot.custom.filter((item) => item !== id);
  update(snapshot.mode, next);
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** 订阅标签页模式（顶栏与设置页共用）。 */
export function useTabMode(): TabModeState & {
  setMode: (mode: TabMode) => void;
  setTab: (id: TabId, shown: boolean) => void;
} {
  const state = useSyncExternalStore(subscribe, tabModeState, tabModeState);

  // 另一个窗口改了偏好：重新读一遍。
  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key !== null && event.key !== TAB_MODE_KEY && event.key !== TAB_CUSTOM_KEY) return;
      const stored = readStored();
      snapshot = buildSnapshot(stored.mode, stored.custom);
      emit();
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  return { ...state, setMode: setTabMode, setTab: setCustomTab };
}
