/**
 * 战役流程（战役列表 → 某个战役的菜单 → 导入 / 更新 / 补丁）与外壳之间的契约。
 *
 * 视图不直接 import 全局状态：数据由外壳组装成 `CampaignsHost` 传进来，动作直接调用。
 * 右键菜单的本体在外壳里，这里只声明「在哪儿弹、有哪些项」。
 */
import type { MouseEvent as ReactMouseEvent } from "react";

import { joinPath } from "../../../api/paths";
import type { CompanionRunning, Installation, Preview, SlotView } from "../../../api/types";

/** 一条右键菜单项（和外壳那里的形状一致）。 */
export interface CampaignMenuItem {
  id: string;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  separatorBefore?: boolean;
}

/** 待确认的启用：预演结果由外壳计算，确认弹窗画在菜单页里。 */
export interface CampaignPendingActivation {
  slot: string;
  variantId: string;
  preview: Preview;
}

/** 菜单里点出来的动作，交给外壳执行（它还要用预演弹窗等外壳状态）。 */
export interface CampaignActions {
  /** 启动游戏。 */
  launch: (slot?: string) => void;
  /** 启用某个版本；variantId 为 null 表示切回原版。返回是否成功。 */
  activate: (slot: string, variantId: string | null, playAfter?: boolean) => Promise<boolean>;
  /** 从库中删除一个版本。返回是否成功。 */
  removeVariant: (slot: string, variantId: string) => Promise<boolean>;
  /** 重新读一遍战役库（外壳的 `refresh`）。 */
  refresh: () => void;
  /** 待确认的启用预演；没有就是 null。 */
  pendingActivation: CampaignPendingActivation | null;
  /** 用户在预演里点了「继续」。 */
  confirmActivation: () => Promise<boolean>;
  cancelActivation: () => void;
  /** 打开作弊码查询（外壳的弹层）。 */
  openCheats: () => void;
  /** 切到设置页。 */
  openSettings: () => void;
  /** 进「导入战役包」页（拖包与「导入战役包」都走它）。 */
  openInstall: () => void;
  /** 选一个文件夹作为战役包，然后进入安装页（作者直接发出、已解开的包走这条）。 */
  openInstallFolder: () => void;
}

export interface CampaignsHost extends CampaignActions {
  /** 游戏安装信息；null 表示还没找到。 */
  installation: Installation | null;
  slots: SlotView[];
  /** 库根目录（复制版本目录路径用）。 */
  libraryRoot: string;
  /** 外壳正在读战役库。 */
  loading: boolean;
  /** 外壳的忙碌状态，用于禁用部分按钮。 */
  busy: boolean;
  /** 被拖进窗口的包路径；处理完外壳会清掉。 */
  droppedPackage: string | null;
  /** 拖进来的包已经交给导入对话框了。 */
  consumeDropped: () => void;
  notify: (kind: "info" | "success" | "error", text: string) => void;
  reveal: (path: string) => void;
  /** 首次进入时让外壳去探测游戏、读战役库。 */
  bootstrap: () => void;
  /** 还没设置游戏目录时去选目录。 */
  chooseGameDirectory: () => void;
  showMenu: (event: ReactMouseEvent, items: CampaignMenuItem[], onPick: (id: string) => void) => void;
  /** 正在运行的面板后端；卡片据此显示「后端运行中」。 */
  companions: CompanionRunning[];
  /** 在启动器里打开或唤回某个版本的面板。 */
  companionOpen: (slot: string, variantId: string) => void;
  /** 在系统浏览器里打开同一个面板。 */
  companionOpenInBrowser: (slot: string, variantId: string) => void;
  /** 结束某个版本的面板后端。 */
  companionStop: (slot: string, variantId: string) => Promise<void>;
}

/** 当前选中的版本；`__vanilla__` 是「原版战役」那张卡片的哨兵值。 */
export const VANILLA = "__vanilla__";

/** 版本目录的绝对路径（复制到剪贴板、在文件管理器中打开都用它）。 */
export function variantPath(libraryRoot: string, slot: string, variantId: string): string {
  return joinPath(libraryRoot, "campaigns", slot, variantId);
}

/** 区域标签：国服 / 其他。 */
export function regionLabel(branch: string | null | undefined): string {
  if (!branch) return "未知区域";
  return branch.toLowerCase() === "cn" ? "国服" : branch.toUpperCase();
}
