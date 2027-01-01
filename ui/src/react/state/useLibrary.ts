import { useCallback, useState } from "react";

import {
  api,
  clearMapsAndMods,
  deploymentConflicts,
  disableDeployConflicts,
} from "../../api/bridge";
import type { DeployConflict } from "../../api/bridge";
import { errorText } from "../../api/errors";
import type { Preview, SlotView } from "../../api/types";
import type { Notify } from "./useNotify";
import { usePermissionGate } from "./usePermission";
import { campaignPreloader } from "./campaignPreloader";
import { useImportProgress, type ImportProgressState } from "./useImportProgress";

/** 待确认的启用：预演结果已生成，等待用户确认。 */
export interface PendingActivation {
  slot: string;
  variantId: string;
  preview: Preview;
  playAfter?: boolean;
}

/**
 * 待用户裁决的启用冲突：该战役要写的位置已被**另一个已启用战役**占用。
 *
 * 此时**尚未写入任何文件**：查询冲突的命令是只读的。
 */
export interface PendingConflict {
  slot: string;
  variantId: string;
  conflicts: DeployConflict[];
  playAfter?: boolean;
}

export interface LibraryOptions {
  notify: Notify;
  /** 执行会写盘的动作，前后自动开关忙碌锁。 */
  busy: <T>(action: () => Promise<T>) => Promise<T>;
  setLoading: (value: boolean) => void;
}

export interface LibraryApi {
  slots: SlotView[];
  /** bootstrap 将读取到的槽位传入。 */
  setSlots: (slots: SlotView[]) => void;
  /** 重新读取槽位。 */
  refresh: () => Promise<void>;
  /** 拖入窗口的压缩包路径（一次可多个）；安装页取用后清空。 */
  droppedPackages: string[];
  setDroppedPackages: (paths: string[]) => void;
  pendingActivation: PendingActivation | null;
  /** 待用户裁决的冲突（会覆盖其他已启用战役）；null 表示无需询问。 */
  pendingConflict: PendingConflict | null;
  /** 请求启用：**先查冲突、再算预演**，两步都通过才写盘。返回是否已完成切换。 */
  requestActivation: (slot: string, variantId: string | null, playAfter?: boolean) => Promise<boolean>;
  /** 用户在预演中确认继续。 */
  confirmActivation: () => Promise<boolean>;
  cancelActivation: () => void;
  /** 用户选择停用托管冲突 Mod 后继续启用（不删除 Mod 内容）。 */
  disableConflict: () => Promise<boolean>;
  /** 用户选择清空 Maps / Mods 文件夹后继续启用（仅未托管文件冲突）。 */
  clearConflict: (mode: "recycle" | "delete") => Promise<boolean>;
  /** 用户在冲突框中选择取消：不执行任何操作，状态保持不变。 */
  cancelConflict: () => void;
  /** 启用某个版本（variantId 为 null 表示切回原版战役）。 */
  activate: (slot: string, variantId: string | null) => Promise<boolean>;
  /** 从库中删除一个版本。 */
  removeVariant: (slot: string, variantId: string) => Promise<boolean>;
  /** 启动暴雪战网（登录后从战网进入游戏）。 */
  launch: (slot?: string) => Promise<void>;
  /** 启用 / 停用冲突 Mod / 清空 Maps 与 Mods 的操作进度。 */
  progress: ImportProgressState;
  /** 正在进行的部署操作说明；没有操作时为 null。 */
  progressLabel: string | null;
}

/** 已向用户确认过「会改动哪些文件」的战役（每个战役只提示一次）。 */
const ACK_KEY = "miyin.activationAcknowledged";

function acknowledgedSlots(): string[] {
  try {
    const raw = localStorage.getItem(ACK_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
  } catch {
    // 读取失败时视为未记录：多提示一次优于静默修改文件
    return [];
  }
}

function rememberAcknowledged(slot: string): void {
  try {
    const list = acknowledgedSlots();
    if (!list.includes(slot)) localStorage.setItem(ACK_KEY, JSON.stringify([...list, slot]));
  } catch {
    // 写入失败时每次都提示，功能不受影响
  }
}

export function useLibrary(options: LibraryOptions): LibraryApi {
  const { notify, busy, setLoading } = options;
  /** 提权闸门：写盘动作统一由此经过（负责弹出权限说明与提权重放）。 */
  const permission = usePermissionGate();
  const [slots, storeSlots] = useState<SlotView[]>([]);
  const [preload] = useState(() => campaignPreloader(api.listCampaignUnits));
  const setSlots = useCallback((next: SlotView[]) => {
    storeSlots(next);
    preload(next);
  }, [preload]);
  const [droppedPackages, setDroppedPackages] = useState<string[]>([]);
  const [pendingActivation, setPendingActivation] = useState<PendingActivation | null>(null);
  const [pendingConflict, setPendingConflict] = useState<PendingConflict | null>(null);
  const progress = useImportProgress();
  const [progressLabel, setProgressLabel] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      setSlots(await api.listSlots());
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setLoading(false);
    }
  }, [notify, setLoading, setSlots]);

  const launch = useCallback(async (slot?: string) => {
    try {
      await api.launchGame(slot);
      notify("success", "正在启动暴雪战网…");
    } catch (error) {
      notify("error", errorText(error));
    }
  }, [notify]);

  const activate = useCallback(
    (slot: string, variantId: string | null, playAfter = false) =>
      busy(async () => {
        const name =
          variantId === null
            ? "原版战役"
            : slots
                .find((item) => item.slug === slot)
                ?.variants.find((item) => item.id === variantId)?.name ?? variantId;
        setProgressLabel("正在启用「" + name + "」");
        progress.reset();
        try {
          const warnings = await permission.run(
            () => api.activateVariant(slot, variantId),
            // 助手侧的 op 名与参数见设计文档 §5（参数与 activate_variant 命令一致）。
            { op: "activate", args: { slot, variantId } },
          );
          progress.settle("done");
          await refresh();
          if (warnings?.length) {
            notify("info", warnings[0]);
          } else if (variantId === null) {
            notify("success", "已切换到原版战役");
          } else {
            notify("success", "已启用「" + variantId + "」");
          }
          if (playAfter) await launch(slot);
          return true;
        } catch (error) {
          progress.settle("failed");
          notify("error", errorText(error));
          return false;
        }
      }),
    [busy, launch, notify, permission, progress, refresh, slots],
  );

  /**
   * 请求启用：**先算预演，再由用户确认**。
   *
   * **每个战役只提示一次**：预演说明该包会向游戏目录写入什么，同一战役的第二次启用
   * 基本是同一份清单，每次拦截只会增加打扰。确认一次后即记录（见
   * `acknowledgedSlots`），后续直接启用；需要查看清单时仍可使用预检。
   *
   * 写盘范围覆盖安装目录内任意位置，因此预演是完整告知的唯一入口：
   * 会新增什么、覆盖什么（覆盖前备份）、接管谁的文件、删除什么。
   * 切回原版时不拦截（该操作只是撤下本程序安装的内容）。
   */
  /** 冲突已确认后走这里：预演阶段。 */
  const proceedActivation = useCallback(
    async (slot: string, variantId: string, playAfter = false) => {
      // 该战役已确认过一次，不再拦截预演
      if (acknowledgedSlots().includes(slot)) return activate(slot, variantId, playAfter);
      try {
        const preview = await api.previewActivation(slot, variantId);
        if (!preview) return await activate(slot, variantId, playAfter);
        const touched =
          preview.add.length +
          preview.overwrite.length +
          preview.takeover.length +
          preview.delete.length;
        // 无可预览内容时不拦截
        if (touched === 0) return await activate(slot, variantId, playAfter);
        setPendingActivation({ slot, variantId, preview, playAfter });
        return false;
      } catch (error) {
        notify("error", errorText(error));
        return false;
      }
    },
    [activate, notify],
  );

  const requestActivation = useCallback(
    (slot: string, variantId: string | null, playAfter = false) => {
      if (variantId === null) return activate(slot, null, playAfter);
      return busy(async () => {
        try {
          // **先查冲突**：只比较目标路径与磁盘是否存在，不读包内容，大包也能立刻返回。
          // 每次都查（预演则只提示一次）：是否冲突取决于**其他** Mod 当前启用的内容，
          // 该前提随时可能变化。
          const conflicts = await deploymentConflicts(slot, variantId);
          if (conflicts.length > 0) {
            setPendingConflict({ slot, variantId, conflicts, playAfter });
            return false;
          }
          return await proceedActivation(slot, variantId, playAfter);
        } catch (error) {
          notify("error", errorText(error));
          return false;
        }
      });
    },
    [activate, busy, notify, proceedActivation],
  );

  /** 停用与目标冲突的托管 Mod，然后继续启用；仍有未托管冲突时刷新弹窗。 */
  const disableConflict = useCallback(() => {
    const pending = pendingConflict;
    if (!pending) return Promise.resolve(false);
    return busy(async () => {
      setProgressLabel("正在停用冲突的 Mod…");
      progress.reset();
      try {
        await permission.run(() => disableDeployConflicts(pending.slot, pending.variantId), {
          op: "disable_deploy_conflicts",
          args: { slot: pending.slot, variantId: pending.variantId },
        });
        progress.settle("done");
        const remaining = await deploymentConflicts(pending.slot, pending.variantId);
        if (remaining.length > 0) {
          setPendingConflict({ ...pending, conflicts: remaining });
          return false;
        }
        setPendingConflict(null);
        return await proceedActivation(pending.slot, pending.variantId, pending.playAfter);
      } catch (error) {
        progress.settle("failed");
        notify("error", errorText(error));
        return false;
      }
    });
  }, [busy, notify, pendingConflict, permission, proceedActivation, progress]);

  /** 清空游戏目录的 Maps 与 Mods 文件夹（回收站或直接删除），然后继续启用。 */
  const clearConflict = useCallback(
    (mode: "recycle" | "delete") => {
      const pending = pendingConflict;
      if (!pending) return Promise.resolve(false);
      setPendingConflict(null);
      return busy(async () => {
        setProgressLabel("正在清空 Maps 与 Mods 文件夹…");
        progress.reset();
        try {
          await permission.run(() => clearMapsAndMods(mode), {
            op: "clear_maps_and_mods",
            args: { mode },
          });
          progress.settle("done");
          return await proceedActivation(pending.slot, pending.variantId, pending.playAfter);
        } catch (error) {
          progress.settle("failed");
          notify("error", errorText(error));
          return false;
        }
      });
    },
    [busy, notify, pendingConflict, permission, proceedActivation, progress],
  );

  /** 取消：不执行任何操作，状态保持不变。 */
  const cancelConflict = useCallback(() => setPendingConflict(null), []);

  const confirmActivation = useCallback(async () => {
    if (!pendingActivation) return false;
    rememberAcknowledged(pendingActivation.slot);
    setPendingActivation(null);
    return activate(pendingActivation.slot, pendingActivation.variantId, pendingActivation.playAfter);
  }, [activate, pendingActivation]);

  const cancelActivation = useCallback(() => setPendingActivation(null), []);

  const removeVariant = useCallback(
    (slot: string, variantId: string) =>
      busy(async () => {
        try {
          const warnings = await permission.run(() => api.deleteVariant(slot, variantId), {
            op: "delete_variant",
            args: { slot, variantId },
          });
          await refresh();
          if (warnings?.length) {
            notify("info", warnings[0]);
          } else {
            notify("success", "已删除「" + variantId + "」");
          }
          return true;
        } catch (error) {
          notify("error", errorText(error));
          return false;
        }
      }),
    [busy, notify, permission, refresh],
  );

  return {
    slots,
    setSlots,
    refresh,
    droppedPackages,
    setDroppedPackages,
    pendingActivation,
    pendingConflict,
    requestActivation,
    confirmActivation,
    cancelActivation,
    disableConflict,
    clearConflict,
    cancelConflict,
    activate,
    removeVariant,
    launch,
    progress,
    progressLabel,
  };
}
