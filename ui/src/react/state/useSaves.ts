import { useCallback, useRef, useState } from "react";

import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";
import type {
  InstalledCampaign,
  SaveBackup,
  SaveFile,
  SaveInventory,
  SaveIsolation,
  SaveSet,
  SaveTarget,
} from "../../api/types";
import type { Notify } from "./useNotify";
import { usePermissionGate } from "./usePermission";

export interface SavesOptions {
  notify: Notify;
  /** 执行会写盘的动作，前后自动开关忙碌锁。 */
  busy: <T>(action: () => Promise<T>) => Promise<T>;
  /** 收编后战役库需重新读取。 */
  refreshLibrary: () => Promise<void>;
}

/** 等待 IPC 期间禁用开关，避免短暂显示的初始值覆盖已有偏好。 */
export type SaveIsolationState = SaveIsolation & { pending?: boolean };

export interface SavesApi {
  /** 游戏目录中已安装的自制战役（尚未收入库的部分）。 */
  installedCampaigns: InstalledCampaign[];
  refreshInstalled: () => Promise<void>;
  collectCampaign: (dir: string) => Promise<void>;
  /** 当前存档与已备份的存档列表。 */
  saves: SaveSet | null;
  saveBackups: SaveBackup[];
  /** 归属下拉候选：官方战役 + 每部自制战役（键由后端计算，界面不自行拼接）。 */
  saveTargets: SaveTarget[];
  saveIsolation: SaveIsolationState;
  refreshSaves: () => Promise<void>;
  toggleSaveIsolation: (enabled: boolean) => Promise<void>;
  saveCurrentSaves: () => Promise<void>;
  switchSaveProfile: (name: string) => Promise<void>;
  assignSaveProfile: (name: string, slot: string | null) => Promise<void>;
  /** 把游戏内这份存档存入指定的组（存档页的「设为当前」）。 */
  saveIntoProfile: (name: string) => Promise<void>;
  backupSaves: (label: string) => Promise<void>;
  restoreSaves: (name: string) => Promise<void>;
  /** 实际存档目录清单（Accounts/<账号>/<地域>/Saves/** 下的 .SC2Save 与 Banks）。 */
  inventory: SaveInventory | null;
  /** 扫描存档目录（只读）。 */
  scanSaves: () => Promise<void>;
  /** 列出一个组内的存档文件（用于组详情）。 */
  groupFiles: (name: string) => Promise<SaveFile[]>;
  /** 把组内一份存档移动到另一个组。 */
  moveSave: (from: string, file: string, to: string, toLabel?: string) => Promise<void>;
  /** 按目标键归档一份存档（目标组自动创建并绑定）。 */
  moveToKey: (from: string, file: string, key: string, label: string) => Promise<void>;
}

export function useSaves(options: SavesOptions): SavesApi {
  const { notify, busy, refreshLibrary } = options;
  /** 提权闸门：写盘动作统一由此经过。 */
  const permission = usePermissionGate();
  const [installedCampaigns, setInstalledCampaigns] = useState<InstalledCampaign[]>([]);
  const [saves, setSaves] = useState<SaveSet | null>(null);
  const [saveBackups, setSaveBackups] = useState<SaveBackup[]>([]);
  const [saveTargets, setSaveTargets] = useState<SaveTarget[]>([]);
  const isolationRequest = useRef(0);
  const [saveIsolation, setSaveIsolation] = useState<SaveIsolationState>({
    enabled: false,
    manage_saves: false,
    pending: true,
    active: null,
    assignments: {},
  });

  const [inventory, setInventory] = useState<SaveInventory | null>(null);

  /** 扫描实际存档目录（Accounts/<账号>/<地域>/Saves/**）。只读，失败时给出提示。 */
  const scanSaves = useCallback(
    () =>
      busy(async () => {
        try {
          setInventory(await api.scanSaves());
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify],
  );

  const refreshInstalled = useCallback(async () => {
    try {
      setInstalledCampaigns(await api.listInstalledCampaigns());
    } catch {
      setInstalledCampaigns([]);
    }
  }, []);

  /**
   * 把游戏目录中已安装的战役**收进库**。
   *
   * 原目录**不做任何修改**：该文件夹由用户自行放置，是否删除由用户决定。
   * 如需清理，可先在启动器中启用库内那份，再手动删除外部目录。
   */
  const collectCampaign = useCallback(
    (dir: string) =>
      busy(async () => {
        try {
          // 收编对象即游戏目录中的自制战役文件夹，归属固定为「自制战役」
          // （这些目录没有元数据，交由后端推断只会得到「无法识别」）
          await permission.run(
            () => api.importPackageWith(dir, "custom", "rename"),
            { op: "import_package", args: { path: dir, slot: "custom", mode: "rename" } },
          );
          await refreshLibrary();
          await refreshInstalled();
          notify("success", "已加入战役库，可在战役列表中查看");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, permission, refreshInstalled, refreshLibrary],
  );

  const refreshSaves = useCallback(async () => {
    // 先读取后端开关。即使账号目录无法枚举，也保留真实偏好。
    const request = ++isolationRequest.current;
    try {
      const current = await api.saveIsolation();
      if (request !== isolationRequest.current) return;
      setSaveIsolation(current);
    } catch (error) {
      if (request !== isolationRequest.current) return;
      setSaveIsolation((last) => ({ ...last, pending: true, warning: errorText(error) }));
      return;
    }
    try {
      setSaves(await api.listSaves());
      setSaveBackups(await api.listSaveBackups());
      setSaveTargets(await api.savesTargets());
    } catch (error) {
      notify("error", errorText(error));
    }
  }, [notify]);

  /**
   * 开关隔离。
   *
   * 用户关闭后保留分组及偏好，重新开启仍需确认。
   * 开启时后端会把当前这份 Banks 收为「原版」。
   */
  const toggleSaveIsolation = useCallback(
    (enabled: boolean) =>
      busy(async () => {
        try {
          // 存档在用户目录，本身不需要管理员；不经过提权助手。
          const state = await api.setSaveIsolation(enabled);
          if (state) setSaveIsolation(state);
          await refreshSaves();
          // 尚无存档时后端不会收取「原版」（无可收取内容），提示文案不应声称已完成收取。
          // 经助手重放时无法获取 state，改为返回不含结论的提示
          const message = !enabled
            ? "存档隔离已关闭，已有存档组保留"
            : state === undefined
              ? "存档隔离已开启。"
              : state.active
                ? "存档隔离已开启。当前进度已保存为「原版」存档组。"
                : "存档隔离已开启。暂无存档，请从战役页启动游戏。";
          notify("success", message);
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 把当前存档存回其所属的组。 */
  const saveCurrentSaves = useCallback(
    () =>
      busy(async () => {
        try {
          setSaveIsolation(await api.saveCurrentSaves());
          await refreshSaves();
          notify("success", "当前存档已保存");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 切到某个存档组。 */
  const switchSaveProfile = useCallback(
    (name: string) =>
      busy(async () => {
        try {
          const state = await api.switchSaveProfile(name);
          if (state) setSaveIsolation(state);
          await refreshSaves();
          notify("success", "已切换到存档组：" + name);
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 手动改一个组的归属。 */
  const assignSaveProfile = useCallback(
    async (name: string, slot: string | null) => {
      try {
        setSaveIsolation(await api.assignSaveProfile(name, slot));
        notify("success", slot ? "已归属到该战役" : "已改为「不归属任何战役」");
      } catch (error) {
        notify("error", errorText(error));
      }
    },
    [notify],
  );

  /** 把游戏内这份存档存入指定的组（并记为当前组）。 */
  const saveIntoProfile = useCallback(
    (name: string) =>
      busy(async () => {
        try {
          setSaveIsolation(await api.saveIntoProfile(name));
          await refreshSaves();
          notify("success", "当前存档已保存到「" + name + "」");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 列出一个组内的存档文件（用于组详情）。读取失败时返回空数组并提示。 */
  const groupFiles = useCallback(
    (name: string) =>
      busy(async () => {
        try {
          return await api.saveGroupFiles(name);
        } catch (error) {
          notify("error", errorText(error));
          return [];
        }
      }),
    [busy, notify],
  );

  /** 把组内一份存档移动到另一个组，即修改该存档归属的战役。 */
  const moveSave = useCallback(
    (from: string, file: string, to: string, toLabel?: string) =>
      busy(async () => {
        try {
          await api.moveSaveFile(from, file, to);
          await refreshSaves();
          // 组目录名对用户无意义，优先使用显示名
          notify("success", "「" + file + "」已移动到「" + (toLabel ?? to) + "」");
        } catch (error) {
          // 同名不覆盖：后端返回「「X」里已经有同名存档 Y，没有覆盖」等提示，原样展示给用户
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 按目标键把一份存档归入某个战役 / 版本（目标组不存在时自动创建）。 */
  const moveToKey = useCallback(
    (from: string, file: string, key: string, label: string) =>
      busy(async () => {
        try {
          await api.moveSaveToKey(from, file, key);
          await refreshSaves();
          notify("success", "「" + file + "」已归入「" + label + "」");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 备份当前存档。label 一般填战役名。 */
  const backupSaves = useCallback(
    (label: string) =>
      busy(async () => {
        try {
          const name = await api.backupSaves(label);
          await refreshSaves();
          notify("success", name ? "存档已备份：" + name : "存档已备份");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  /** 还原一份备份。后端会先把当前存档另存一份。 */
  const restoreSaves = useCallback(
    (name: string) =>
      busy(async () => {
        try {
          const safety = await api.restoreSaves(name);
          await refreshSaves();
          notify("success", safety ? "已还原。还原前的存档已保存为 " + safety : "已还原");
        } catch (error) {
          notify("error", errorText(error));
        }
      }),
    [busy, notify, refreshSaves],
  );

  return {
    installedCampaigns,
    refreshInstalled,
    collectCampaign,
    saves,
    saveBackups,
    saveTargets,
    saveIsolation,
    refreshSaves,
    toggleSaveIsolation,
    saveCurrentSaves,
    switchSaveProfile,
    assignSaveProfile,
    saveIntoProfile,
    inventory,
    scanSaves,
    groupFiles,
    moveSave,
    moveToKey,
    backupSaves,
    restoreSaves,
  };
}
