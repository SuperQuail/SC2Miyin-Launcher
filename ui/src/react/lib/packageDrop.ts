import { packageGroups } from "./volumes";
import { createContext, useContext, useLayoutEffect, useRef, type MutableRefObject } from "react";

export type ModDropTarget = {
  kind: "patch" | "version";
  name: string;
  blocked?: string;
  accept: (path: string) => void;
};

export type DropBinding = MutableRefObject<ModDropTarget> | null;
export const PackageDropContext = createContext<MutableRefObject<DropBinding> | null>(null);

/** 仅当前可见的管理面板接收文件。切换页签或 Mod 会注销原接收者。 */
export function useModDrop(target: ModDropTarget) {
  const receiver = useContext(PackageDropContext);
  const latest = useRef(target);
  useLayoutEffect(() => { latest.current = target; });
  useLayoutEffect(() => {
    if (!receiver) return;
    receiver.current = latest;
    return () => { if (receiver.current === latest) receiver.current = null; };
  }, [receiver]);
}

export interface DropHint {
  title: string;
  detail: string;
}

function blocked(binding: DropBinding) {
  const dialog = document.querySelector(".sheet:not(:has(.patch-panel__sources)), dialog[open], [aria-modal=true]");
  if (dialog) return "请先完成当前对话框中的操作。";
  if (!binding && document.querySelector(".ve-page")) return "请先打开「补丁管理」或「版本管理」，再拖入对应的文件。";
  return binding?.current.blocked;
}

export function dropHint(binding: DropBinding): DropHint {
  const reason = blocked(binding);
  if (reason) return { title: "暂时不能导入", detail: reason };
  if (!binding) return { title: "松开后检查战役包", detail: "支持多个压缩包或已解压的文件夹。请在预检页核对所属战役。" };
  const { kind, name } = binding.current;
  return kind === "patch"
    ? { title: "松开以导入补丁", detail: "只为「" + name + "」启用。一次拖入一个补丁包、文件夹或 .SC2Mod 文件。" }
    : { title: "松开以检查更新包", detail: "将为「" + name + "」预览版本变化，确认后再更新。" };
}

/** 桌面文件路径只从 Tauri 拖放回调传入。拖动期间目标改变时拒绝转交给新面板或通用安装页。 */
export function routePackageDrop(
  paths: string[],
  started: DropBinding | undefined,
  current: DropBinding,
  generic: (paths: string[]) => void,
  warn: (message: string) => void,
  active = () => current,
) {
  const nonempty = paths.filter((path) => path.trim());
  if (!nonempty.length) return;
  if (started !== undefined && started !== current) {
    warn("拖动期间已切换页面或 Mod，请核对后重新拖入。");
    return;
  }
  const reason = blocked(current);
  if (reason) return warn(reason);
  if (!current) return generic(nonempty);
  if (nonempty.length !== 1) {
    const target = current.current;
    void packageGroups(nonempty).then(groups => {
      if (active() !== current || current.current.kind !== target.kind || current.current.name !== target.name || blocked(current)) return warn("页面已变动，请重新拖入。");
      if (groups.length === 1) return current.current.accept(groups[0].path);
      return warn("请一次拖入一个" + (current.current.kind === "patch" ? "补丁" : "更新包") + "。");
    }).catch(error => warn(String(error)));
    return;
  }
  current.current.accept(nonempty[0]);
}
