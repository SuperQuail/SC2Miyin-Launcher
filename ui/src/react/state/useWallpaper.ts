import { useSyncExternalStore } from "react";

import {
  BACKDROP,
  WALLPAPER_CUSTOM,
  WALLPAPER_RANDOM,
  pickRandomWallpaperId,
  wallpaperUrl,
} from "../../api/art";
import { api } from "../../api/bridge";

/** 壁纸偏好：`random`（默认）、`custom` 或某个内置壁纸池 id。 */
export const WALLPAPER_KEY = "miyin.wallpaper";

export interface WallpaperState {
  /** 持久化偏好。 */
  mode: string;
  /** 当前显示的内置壁纸 id，或 `custom`。 */
  currentId: string;
  /** 当前显示的图片地址（自定义壁纸为 data URL）。 */
  url: string;
  /** 已导入的自定义壁纸地址；未导入时为 null。 */
  customUrl: string | null;
}

export interface WallpaperApi extends WallpaperState {
  /** 选择随机、某张内置壁纸或已导入的自定义壁纸。 */
  select: (id: string) => void;
  /** 随机模式下立即换一张，不修改持久化偏好。 */
  reroll: () => void;
  /** 打开文件选择框导入自定义壁纸并设为当前壁纸；取消时返回 false。 */
  pickCustom: () => Promise<boolean>;
}

const listeners = new Set<() => void>();

function readStoredMode(): string {
  try {
    const value = localStorage.getItem(WALLPAPER_KEY);
    if (value === WALLPAPER_RANDOM || value === WALLPAPER_CUSTOM) return value;
    if (value && wallpaperUrl(value)) return value;
  } catch {
    /* 读取失败按随机处理 */
  }
  return WALLPAPER_RANDOM;
}

function writeStoredMode(mode: string): void {
  try {
    localStorage.setItem(WALLPAPER_KEY, mode);
  } catch {
    /* 存不了就只在当次生效 */
  }
}

function initialImage(mode: string): { currentId: string; url: string } {
  if (mode === WALLPAPER_CUSTOM) {
    return { currentId: WALLPAPER_CUSTOM, url: BACKDROP };
  }
  const id = mode === WALLPAPER_RANDOM ? pickRandomWallpaperId() : mode;
  return { currentId: id, url: wallpaperUrl(id) ?? BACKDROP };
}

let current: WallpaperState = (() => {
  const mode = readStoredMode();
  return { mode, ...initialImage(mode), customUrl: null };
})();

function emit(): void {
  for (const listener of listeners) listener();
}

function setState(next: WallpaperState): void {
  current = next;
  emit();
}

let customLoading = false;

/** 首屏若偏好为自定义壁纸，读取数据目录中保存的图片。 */
async function loadStoredCustom(): Promise<void> {
  if (customLoading) return;
  customLoading = true;
  try {
    const url = await api.loadCustomWallpaper();
    if (!url) {
      if (current.mode === WALLPAPER_CUSTOM) {
        const next = pickRandomWallpaperId(current.currentId);
        writeStoredMode(WALLPAPER_RANDOM);
        setState({
          ...current,
          mode: WALLPAPER_RANDOM,
          currentId: next,
          url: wallpaperUrl(next) ?? BACKDROP,
        });
      }
      return;
    }
    setState(
      current.mode === WALLPAPER_CUSTOM
        ? { ...current, customUrl: url, currentId: WALLPAPER_CUSTOM, url }
        : { ...current, customUrl: url },
    );
  } catch {
    /* 读取失败时沿用默认背景 */
  }
}

if (current.mode === WALLPAPER_CUSTOM) void loadStoredCustom();

export function selectWallpaper(id: string): void {
  if (id === WALLPAPER_CUSTOM) {
    if (!current.customUrl) return;
    writeStoredMode(WALLPAPER_CUSTOM);
    setState({ ...current, mode: WALLPAPER_CUSTOM, currentId: WALLPAPER_CUSTOM, url: current.customUrl });
    return;
  }
  if (id === WALLPAPER_RANDOM) {
    const next = pickRandomWallpaperId(current.currentId);
    writeStoredMode(WALLPAPER_RANDOM);
    setState({
      ...current,
      mode: WALLPAPER_RANDOM,
      currentId: next,
      url: wallpaperUrl(next) ?? BACKDROP,
    });
    return;
  }
  const url = wallpaperUrl(id);
  if (!url) return;
  writeStoredMode(id);
  setState({ ...current, mode: id, currentId: id, url });
}

export function rerollWallpaper(): void {
  if (current.mode !== WALLPAPER_RANDOM) return;
  const next = pickRandomWallpaperId(current.currentId);
  setState({ ...current, currentId: next, url: wallpaperUrl(next) ?? BACKDROP });
}

export async function pickCustomWallpaper(): Promise<boolean> {
  const url = await api.pickCustomWallpaper();
  if (!url) return false;
  writeStoredMode(WALLPAPER_CUSTOM);
  setState({
    ...current,
    mode: WALLPAPER_CUSTOM,
    currentId: WALLPAPER_CUSTOM,
    url,
    customUrl: url,
  });
  return true;
}

export function useWallpaper(): WallpaperApi {
  const state = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
    () => current,
  );
  return {
    ...state,
    select: selectWallpaper,
    reroll: rerollWallpaper,
    pickCustom: pickCustomWallpaper,
  };
}
