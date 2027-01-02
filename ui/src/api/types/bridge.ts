// 桥接契约：真实桌面桥（../bridge.ts）与演示后端（../demo/）都实现这一张表。
//
// 参数名是 camelCase，Rust 侧命令是 snake_case，由调用处的对象显式映射。
import type { VariantVersions, VersionPreview, VersionRequest } from "./versions";
import type {
  AuthorNote,
  GameCommands,
  BoundPatch,
  CompanionLaunch,
  CompanionRunning,
  Composition,
  DocInfo,
  EditorLaunch,
  ExportFormat,
  ExportPreview,
  ExportReport,
  GameLaunch,
  ImportMode,
  ImportPreview,
  InstalledCampaign,
  MainMapChoice,
  MapEntry,
  MergeChoice,
  MergeStatus,
  PackageInspection,
  Patch,
  Preview,
  SlotView,
  UpdateResult,
  Variant,
} from "./campaign";
import type {
  Installation,
  SevenZipStatus,
  ToolEnsure,
  ToolRelease,
  ToolStatus,
} from "./install";
import type { PlatformCapabilities } from "./platform";
import type {
  GameModEntry,
  LibraryMod,
  ModChanges,
  ModComparison,
  ModEntry,
  ModIdentity,
  ModImport,
  ModImportMode,
  ModPreview,
  StandaloneMod,
} from "./mod";
import type {
  SaveBackup,
  SaveFile,
  SaveInventory,
  SaveIsolation,
  SaveSet,
  SaveTarget,
} from "./saves";
import type {
  IncrementalPatchApply,
  IncrementalPatchBackup,
  IncrementalPatchImport,
  IncrementalPatchPreview,
} from "./incrementalPatch";
import type { ConvertedScnexus, ScnexusCampaign } from "./scnexus";
import type {
  DetectedProxy,
  NetworkSettings,
  Staged,
  UpdateCheck,
  UpdateProgress,
} from "./update";

/** 启用前查到的冲突：该战役要写的位置已被**另一个已启用战役**占用。 */
export interface ActivationConflict {
  /** 相对游戏根目录，`/` 分隔。 */
  target: string;
  /** 占用该位置的战役槽位。 */
  slot: string;
  /** 槽位显示名（后端已映射）。 */
  slot_name: string;
  /** 该战役当前启用的版本 id。 */
  variant: string;
  variant_name: string;
}

/** 部署前检查到的一条冲突：部署目标已被其他 Mod 占用，或已有未托管文件。 */
export interface DeployConflict {
  /** 相对游戏根目录，`/` 分隔。 */
  target: string;
  /** `other_mod`：已被其他已启用的 Mod 占用；`unmanaged`：未托管的现有文件。 */
  kind: "other_mod" | "unmanaged";
  /** 占用该位置的 Mod 或战役名称（仅 `other_mod`）。 */
  owner: string | null;
}

/** 一个 `.SC2Hotkeys` 文件。 */
export interface HotkeyProfileInfo {
  /** 客户端选用的名称可能在多个账号下重复。 */
  current?: boolean;
  /** 这份档案在弥音中已经保存过独立战役键。 */
  isolated?: boolean;
  /** 同名档中上一次明确保存的目录。 */
  preferred?: boolean;
  account: string | null;
  name: string;
  path: string;
  modified: number;
  size: number;
}

/** 热键档里的一行（`section` 为小写段名）。 */
export interface HotkeyEntry {
  section: string;
  id: string;
  value: string;
}

/** 写入时携带所选战役读取时的版本号，拒绝过期的草稿。 */
export interface CampaignKeyTarget {
  slot: string;
  variant_id: string;
  revision: string;
  local_ids?: string[];
}

export interface CampaignKeyView {
  entries: HotkeyEntry[];
  /** 空串是玩家清空，null 表示在客户端移除了覆盖。 */
  bindings: Record<string, string | null>;
  revision: string;
  applied: boolean;
  can_restore: boolean;
}

export interface GameGlobalKey {
  command?: boolean;
  id: string;
  name: string;
  value: string;
  variants: Record<string, string>;
}

export interface HotkeyIconRequest {
  kind: "unit" | "button";
  id: string;
  group?: string;
}

/** 战役命令卡上的一格。 */
export interface CampaignUnitCommand {
  button: string;
  name: string;
  key: string;
  slot: number;
  /** 同一命令可能在当前单位的多个卡页上出现。 */
  positions?: {
    card: string;
    submenu?: boolean;
    slot: number;
    /** 实际执行的 AbilCmd。review 非空时仅供核对。 */
    action?: string;
    review?: string;
    requires?: string[];
    selection?: boolean;
    stock?: boolean;
    morph?: string;
    /** 地图内定义的按钮仅在该地图出现。 */
    map?: string;
    inherit?: { index: number; row?: number | null; column?: number | null };
  }[];
  /** 存在别名或通用键时，使用实际的 Commands 条目。 */
  binding_id?: string;
  hotkey_set?: string;
  missing_default?: boolean;
  source?: "local" | "inherited" | "unbound" | "unknown";
  variants?: Record<string, string>;
  declared_key?: string;
  uncertain_binding?: boolean;
}

/** 战役里的一个单位及其命令卡按键。 */
export interface CampaignUnit {
  id: string;
  /** 同一单位有多种关卡命令卡时，scope 仅供界面定位，不能写入热键档。 */
  scope?: string;
  maps?: string[];
  occupied?: Record<string, number[]>;
  globals?: Record<string, string>;
  name: string;
  /** 混编后的 Tab 子组，缺省为单位自身，空串表示独立或无法确认。 */
  subgroup?: string;
  /** 来源模组/地图，用于分组筛选。 */
  group: string;
  commands: CampaignUnitCommand[];
}

/** 战役 `GameHotkeys.txt` 里的一条默认热键。 */
export interface CampaignHotkeyEntry {
  file: string;
  button: string;
  key: string;
}

/** 导入结果；覆盖已启用版本时可能伴随重新铺盘提示。 */
export interface ImportedVariant {
  variant: Variant;
  warnings: string[];
}

/**
 * 导入进度阶段：解压 → 安装（把文件搬进库目录）→ 铺进游戏目录（仅在覆盖已启用版本
 * 时出现）→ 完成。只有 finish 表示真正的 100%。
 */
export type ImportStage = "extract" | "install" | "install-to-game" | "finish";

/** 导入进度：解压阶段有百分比，安装阶段只有已处理文件数。 */
export interface ImportProgressEvent {
  /** 阶段名；后端可能不返回此项。 */
  stage?: ImportStage | null;
  /** 7-Zip 上报的解压百分比（0–100）；目录导入与安装阶段不返回此项。 */
  percent?: number | null;
  /** 已处理文件数 / 清单里的文件总数。 */
  files?: number;
  totalFiles?: number;
  bytes?: number;
}

export interface BilibiliBounds {
  x: number;
  y: number;
  width: number;
  height: number;
  url?: string;
}

export interface BilibiliBrowserState {
  url: string;
  title: string;
  loading: boolean;
  /** 登录信息原始编码（`encodeURIComponent(JSON)`），前端解码展示。 */
  login: string | null;
  /** 自动重试后仍被 B 站 412 风控拦截。 */
  risk: boolean;
}

export interface LauncherApi {
  listVariantVersions(slot: string, variantId: string): Promise<VariantVersions>;
  previewVariantVersion(slot: string, variantId: string, path: string, targetVersion?: string, password?: string): Promise<VersionPreview>;
  manageVariantVersion(request: VersionRequest): Promise<string[]>;
  detectInstallation(): Promise<Installation | null>;
  /** 启动（或复用）管理员助手；返回是否已就绪（用户取消 UAC 时为 false）。 */
  requestPrivilegedWorker(): Promise<boolean>;
  /**
   * 把一个写操作转给管理员助手执行（按需提权，docs/design/storage-and-elevation.md §3）。
   *
   * `op` 与参数与同名命令一致；返回值不保证与普通命令同形，
   * 界面做完这一步应当重新读一遍状态。
   */
  privilegedOp(op: string, args: unknown): Promise<unknown>;
  /** 启动时检查是否存在另一份待合并的数据；没有时返回 null。 */
  mergeStatus(): Promise<MergeStatus | null>;
  /** 按 `<slot>/<variant>` 的选择应用合并；空对象表示冲突全部保留游戏目录那一份。 */
  mergeApply(choices: Record<string, MergeChoice>): Promise<void>;
  setInstallation(path: string): Promise<Installation>;
  /** 战役库根目录（数据根；Windows 在游戏目录同级，macOS 在「文稿/Miyin Launcher」）。 */
  libraryRoot(): Promise<string>;
  /** 全部槽位，已按官方发布顺序排列。 */
  listSlots(): Promise<SlotView[]>;
  inspectPackage(path: string): Promise<PackageInspection>;
  /** 启用某个版本；variantId 传 null 表示切回原版战役。 */
  /** 存档隔离状态。 */
  saveIsolation(): Promise<SaveIsolation>;

  /** 开关隔离。**开启时会把当前这份 Banks 收为「原版」。** */
  setSaveIsolation(enabled: boolean): Promise<SaveIsolation>;

  /** 把当前存档存回其所属的组。 */
  saveCurrentSaves(): Promise<SaveIsolation>;

  /** 切换到某个存档组（先存回当前这份）。 */
  switchSaveProfile(name: string): Promise<SaveIsolation>;

  /** 手动修改归属：指定某个战役，或 null 表示按原版处理。 */
  assignSaveProfile(name: string, slot: string | null): Promise<SaveIsolation>;

  /** 当前存档目录内容（我的文档 / StarCraft II / Banks）。 */
  listSaves(): Promise<SaveSet>;

  /** 备份当前存档。label 为备注（一般填战役名）。 */
  backupSaves(label: string): Promise<string>;

  /** 已存在的备份列表。 */
  listSaveBackups(): Promise<SaveBackup[]>;

  /** 还原一份备份；还原前会先把当前存档另存一份，返回那份的名称。 */
  restoreSaves(name: string): Promise<string>;
  /** 把游戏内这份存档存入**指定的组**（存档页的「设为当前」），并记为当前组。 */
  saveIntoProfile(name: string): Promise<SaveIsolation>;
  /** 归属下拉的候选（键由后端计算，界面不自行拼接）。 */
  savesTargets(): Promise<SaveTarget[]>;
  /** 扫描**实际**存档目录（`Accounts/<账号>/<地域>/Saves` 与 `Banks`）。只读。 */
  scanSaves(): Promise<SaveInventory>;
  /** 一个存档组内的存档文件（用于组详情）。 */
  saveGroupFiles(name: string): Promise<SaveFile[]>;
  /** 把某一份存档移动到另一个组（即修改其归属的战役）。同名不覆盖。 */
  moveSaveFile(from: string, file: string, to: string): Promise<void>;
  /**
   * 把某一份存档移动到**某个战役 / 版本名下**（键来自 [savesTargets]）。
   *
   * 组为自动生成：存在匹配的组则移入，否则新建并自动绑定。返回目标组名。
   */
  moveSaveToKey(from: string, file: string, key: string): Promise<string>;

  /** 启用前预览：将向游戏目录写入、覆盖、删除哪些文件（不写盘）。 */
  previewActivation(slot: string, variantId: string): Promise<Preview | null>;

  activateVariant(slot: string, variantId: string | null): Promise<string[]>;
  /** 停用全部战役：移除启动器写入游戏目录的全部战役文件（索引与存档组恢复为原版）。 */
  deactivateAll(): Promise<string[]>;
  deleteVariant(slot: string, variantId: string): Promise<string[]>;
  launchGame(slot?: string): Promise<void>;
  revealPath(path: string): Promise<void>;
  pickPackage(): Promise<string | null>;
  /** 选择一个**文件夹**作为战役包（作者直接发布的解压包）。 */
  pickPackageFolder(): Promise<string | null>;
  /** 当前数据目录（战役库 / 工具 / 日志 / 临时文件均位于其下）。 */
  dataRootPath(): Promise<string>;
  /** 选择一个数据目录；取消时返回 null。 */
  pickDataRoot(): Promise<string | null>;
  /** 记住数据目录；重启启动器后生效。传 null 表示恢复默认。 */
  setDataRoot(path: string | null): Promise<void>;
  pickGameDirectory(): Promise<string | null>;
  /** 选择本地图片作为自定义壁纸，复制到数据目录并返回 data URL；取消时返回空字符串。 */
  pickCustomWallpaper(): Promise<string>;
  /** 读取已保存的自定义壁纸 data URL；未保存时返回空字符串。 */
  loadCustomWallpaper(): Promise<string>;
  /** 读取某个版本自带的封面图（data URL）；没有时返回 null。 */
  variantCover(slot: string, variantId: string): Promise<string | null>;

  /** 选完文件后的第一步：预检、判断归属、查冲突。不写入任何文件。 */
  /**
   * 预检一个包。
   *
   * `entry` 是**用户发起导入的入口**：`custom` 表示从「自制战役」页导入，
   * 此时不再判断其归属的原版战役，直接按自制战役处理。
   */
  /** 游戏目录中已安装的自制战役（用于收编进库）。 */
  listInstalledCampaigns(): Promise<InstalledCampaign[]>;

  /** 星际枢纽（SCNexus）托管目录中的战役；未安装 SCNexus 时为空数组。 */
  listScnexusCampaigns(): Promise<ScnexusCampaign[]>;
  /**
   * 把星际枢纽中的一个战役转换进启动器战役库。
   *
   * `removeSource` 为 true 时，转换成功后会删除 SCNexus 中的源副本（源副本处于启用状态时后端会拒绝）。
   */
  convertScnexusCampaign(id: string, removeSource: boolean): Promise<ConvertedScnexus>;

  prepareImport(
    path: string,
    entry?: "campaign" | "custom",
    password?: string | null,
  ): Promise<ImportPreview>;
  /** 按指定战役导入；传入 slot 时以传入值为准，覆盖自动判定结果。 */
  importPackageWith(
    path: string,
    slot: string | null,
    mode: ImportMode,
    password?: string | null,
    name?: string | null,
  ): Promise<ImportedVariant>;
  /** 改一个已导入版本的元数据。 */
  updateVariant(
    slot: string,
    variantId: string,
    changes: {
      name?: string;
      author?: string;
      registrationId?: string;
      description?: string;
      /** 包内声明为依赖的模组键；不传表示这一项不动。 */
      declaredMods?: string[];
    },
  ): Promise<Variant>;

  listPatches(): Promise<Patch[]>;
  listBindings(slot: string, variant: string): Promise<BoundPatch[]>;
  listAvailablePatches(slot: string, variant: string): Promise<BoundPatch[]>;
  importPatch(path: string, password: string | null, slot: string, variant: string, name?: string | null): Promise<Patch>;
  inspectIncrementalPatch(path: string): Promise<IncrementalPatchImport | null>;
  previewIncrementalPatch(path: string, slot: string, variantId: string, targetVersion: string): Promise<IncrementalPatchPreview>;
  applyIncrementalPatch(args: IncrementalPatchApply): Promise<void>;
  listIncrementalPatchBackups(slot?: string, variantId?: string): Promise<IncrementalPatchBackup[]>;
  rollbackIncrementalPatch(slot: string, variantId: string, backupId: string): Promise<void>;
  deleteIncrementalPatchBackup(slot: string, variantId: string, backupId: string): Promise<void>;
  autoBindPatches(): Promise<string[]>;
  bindPatch(slot: string, variant: string, patchId: string): Promise<void>;
  unbindPatch(slot: string, variant: string, patchId: string): Promise<void>;
  configurePatch(
    slot: string,
    variant: string,
    patchId: string,
    enabled: boolean | null,
    priority: number | null,
  ): Promise<unknown>;
  deletePatch(patchId: string): Promise<void>;
  /** 改一个已导入补丁的元数据。 */
  updatePatch(
    patchId: string,
    changes: {
      name?: string;
      author?: string;
      registrationId?: string;
      description?: string;
      priority?: number;
    },
  ): Promise<Patch>;
  /** 单独导出一个补丁包。 */
  exportPatch(patchId: string, destination: string): Promise<ExportReport>;
  previewComposition(slot: string, variantId: string): Promise<Composition>;

  /** 导出前的预检：将包含哪些内容、星际枢纽格式会丢失哪些内容（不写盘）。 */
  previewExportVariant(
    slot: string,
    variantId: string,
    mergePatches: boolean,
    format: ExportFormat,
  ): Promise<ExportPreview>;

  exportVariant(
    slot: string,
    variantId: string,
    destination: string,
    mergePatches: boolean,
    /** 缺省为弥音格式；补丁导出使用 exportPatch。 */
    format?: ExportFormat,
  ): Promise<ExportReport>;
  pickExportPath(defaultName: string): Promise<string | null>;

  /** 当前程序版本。 */
  /** 扫描账号与离线目录下的全部 `.SC2Hotkeys`。 */
  listHotkeyProfiles(): Promise<HotkeyProfileInfo[]>;
  /** 读取共用热键档，不混入已应用的战役覆盖。 */
  readHotkeyProfile(path: string): Promise<HotkeyEntry[]>;
  readCampaignBindings(path: string, slot: string, variantId: string): Promise<CampaignKeyView>;
  /** 指定战役时只更新本版配置。 */
  updateHotkeyProfile(path: string, changes: HotkeyEntry[], expected: HotkeyEntry[], target?: CampaignKeyTarget): Promise<HotkeyEntry[]>;
  /** 指定战役时只撤销本版上次保存，不覆盖全局键。 */
  restoreHotkeyProfile(path: string, expected: HotkeyEntry[], target?: CampaignKeyTarget): Promise<HotkeyEntry[]>;
  /** 解析某个已安装战役自带的默认热键。 */
  listCampaignHotkeys(slot: string, variantId: string): Promise<CampaignHotkeyEntry[]>;
  /** 按单位归组解析战役命令卡与默认键。 */
  listCampaignUnits(slot: string, variantId: string, mode?: "preload" | "refresh"): Promise<CampaignUnit[]>;
  hotkeyDefaults(): Promise<GameGlobalKey[]>;
  hotkeyIcons(items: HotkeyIconRequest[], slot?: string, variantId?: string): Promise<(string | null)[]>;
  releaseHotkeyAssets(): Promise<void>;
  /** 修改战役默认热键；写前备份。 */
  updateCampaignHotkeys(
    slot: string,
    variantId: string,
    changes: CampaignHotkeyEntry[],
  ): Promise<CampaignHotkeyEntry[]>;

  appVersion(): Promise<string>;
  networkSettings(): Promise<NetworkSettings>;
  setNetworkSettings(settings: NetworkSettings): Promise<void>;
  /** 当前自动探测到的代理；直连时为 null。 */
  detectedProxy(): Promise<DetectedProxy | null>;
  checkUpdate(): Promise<UpdateCheck>;
  downloadUpdate(version: string): Promise<Staged>;
  /** 应用新版本并退出程序。 */
  applyUpdate(): Promise<void>;
  latestSc2Video(): Promise<string | null>;
  openUrl(url: string): Promise<void>;
  /** 显示内嵌哔哩哔哩页并同步到指定区域；传 url 时同时导航。 */
  bilibiliShow(bounds: BilibiliBounds): Promise<void>;
  /** 离开哔哩哔哩页时隐藏内嵌 WebView（保留页面与登录态）。 */
  bilibiliHide(): Promise<void>;
  bilibiliNavigate(url: string): Promise<void>;
  bilibiliBack(): Promise<void>;
  bilibiliForward(): Promise<void>;
  bilibiliReload(): Promise<void>;
  /** 重新读取一次 B 站登录状态；尚未创建内嵌页时返回 false。 */
  bilibiliRefreshLogin(): Promise<boolean>;
  /** 当前内嵌页状态（地址、标题、登录信息原始编码）。 */
  bilibiliState(): Promise<BilibiliBrowserState>;
  /** 打开（或唤起）带弹幕的小窗播放器。 */
  openBilibiliMini(url: string, title?: string): Promise<void>;
  /** 订阅内嵌页地址 / 标题 / 加载状态。 */
  onBilibiliState(handler: (state: BilibiliBrowserState) => void): Promise<() => void>;
  /** 订阅 B 站登录信息（`encodeURIComponent(JSON)` 字符串）。 */
  onBilibiliLogin(handler: (raw: string) => void): Promise<() => void>;
  /** 订阅下载进度，返回取消订阅的函数。 */
  onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<() => void>;
  /** 订阅战役包安装进度。后端不提供该事件时可不实现，进度条保持不确定状态。 */
  onImportProgress?(handler: (event: ImportProgressEvent) => void): Promise<() => void>;
  /** 列出版本内的地图。 */
  variantMaps(slot: string, variantId: string): Promise<MapEntry[]>;
  /** 列出版本内的模组与挂载状态。 */
  variantMods(slot: string, variantId: string): Promise<ModEntry[]>;
  /** 修改挂载清单。 */
  setMountedMods(slot: string, variantId: string, mods: string[]): Promise<Variant>;
  /** 修改主地图；传 null 清空。 */
  setMainMap(slot: string, variantId: string, map: string | null): Promise<Variant>;
  /** 该版本作为入口使用的地图。 */
  mainMapChoice(slot: string, variantId: string): Promise<MainMapChoice>;
  /** 挂载模组并用编辑器打开指定地图。 */
  openMapInEditor(slot: string, variantId: string, map: string): Promise<EditorLaunch>;
  /** 探测站点是否支持 HTTPS：支持则返回 https 地址，否则返回 http 地址。 */
  resolveSiteUrl(https: string, http: string): Promise<string>;
  /** 用压缩包更新某个战役（删除原版本并安装新版本；相关记录随之转移）。 */
  updateVariantFromPackage(
    slot: string,
    variantId: string | null,
    path: string,
    password?: string | null,
  ): Promise<UpdateResult>;
  /** 直接启动星际争霸并进入该地图（不经过编辑器）。 */
  launchGameWithMap(slot: string, variantId: string, map: string): Promise<GameLaunch>;
  /** 启动某个战役版本自带的控制面板；后端已在运行时直接复用（`reused`）。 */
  openCompanion(campaignId: string, variantId: string): Promise<CompanionLaunch>;
  /** 在启动器中打开（或唤回）面板窗口；窗口由 Rust 侧管理。 */
  showCompanion(campaignId: string, variantId: string): Promise<void>;
  /** 结束某个版本的面板后端（卡片上的「结束」）。 */
  stopCompanion(campaignId: string, variantId: string): Promise<void>;
  /** 当前运行中的面板后端；界面据此渲染每个版本的状态。 */
  runningCompanions(): Promise<CompanionRunning[]>;
  /** exe 式自定义启动器：独立进程启动，只注入启动参数，不托管进程。 */
  spawnNativeLauncher(campaignId: string, variantId: string): Promise<void>;
  /** 退出启动器（对应确认框中的「退出并结束面板」）：先结束所有面板。 */
  quitLauncher(): Promise<void>;
  /** 最小化到托盘（对应确认框中的「最小化到托盘」）：面板继续在后台运行。 */
  hideLauncher(): Promise<void>;
  /** 该版本可直接阅读的纯文本说明。 */
  variantAuthorNotes(slot: string, variantId: string): Promise<AuthorNote[]>;
  variantGameCommands(slot: string, variantId: string, refresh: boolean): Promise<GameCommands>;
  /** 版本自带的说明文档；不存在时为 null。 */
  variantDoc(slot: string, variantId: string): Promise<DocInfo | null>;
  /** 读出说明文档的字节，交给 PDF 渲染器。 */
  readDoc(slot: string, variantId: string): Promise<ArrayBuffer>;

  /** 可选工具的清单与安装状态。 */
  /** 平台能力查询（契约见 docs/macos-port.md §6）。 */
  platformCapabilities(): Promise<PlatformCapabilities>;
  listTools(): Promise<ToolStatus[]>;
  /** 把内置的弥音鼠标指针安装到当前用户并立即启用；返回结果说明。 */
  installMiyinCursor(): Promise<string>;
  /** 最小化窗口。 */
  windowMinimize(): Promise<void>;
  /** 最大化 / 还原；返回操作后是否为最大化。 */
  windowToggleMaximize(): Promise<boolean>;
  /** 关闭窗口。 */
  windowClose(): Promise<void>;
  /** 当前是否为最大化。 */
  windowIsMaximized(): Promise<boolean>;

  /** 启动时调用：未安装则静默安装；已有失败记录的跳过。 */
  ensureTool(id: string): Promise<ToolEnsure>;
  /** 某个工具可安装的版本列表。 */
  toolReleases(id: string): Promise<ToolRelease[]>;
  /** 安装一个工具；version 传 null 表示安装最新版本。 */
  installTool(id: string, version: string | null): Promise<ToolStatus>;
  /** 卸载一个工具。 */
  uninstallTool(id: string): Promise<void>;
  /** 在浏览器中打开工具的仓库。 */
  openToolRepo(id: string): Promise<void>;
  /** 诊断归档 CLI，尚未就绪时重新尝试准备。 */
  diagnoseSevenZip(): Promise<SevenZipStatus>;
  /** 修复内置 7-Zip：清空缓存后重新释放，返回诊断结果。 */
  repairSevenZip(): Promise<SevenZipStatus>;

  /** 全库模组汇总。 */
  listLibraryMods(): Promise<LibraryMod[]>;
  /** 游戏目录 Mods/ 中实际存在的模组。 */
  listGameMods(): Promise<GameModEntry[]>;
  /** 独立模组库。 */
  listStandaloneMods(): Promise<StandaloneMod[]>;
  /** 选择一个模组包：file（压缩包 / .SC2Mod）或 folder。 */
  pickModSource(kind: "file" | "folder"): Promise<string | null>;
  /** 导入前的预检：包的身份，以及库中是否存在同族模组。 */
  previewMod(path: string, password?: string): Promise<ModPreview>;
  /** 导入模组包。 */
  importMod(path: string, mode?: ModImportMode, password?: string): Promise<ModImport>;
  /** 修改模组信息。 */
  updateMod(id: string, changes: ModChanges): Promise<StandaloneMod>;
  /**
   * 修改一个模组的元数据。
   *
   * 独立模组与战役包带来的模组使用同一条路径：修改的都是记录，不改动包内原始文件。
   * 战役模组首次编辑时会先创建一条记录。
   */
  editMod(
    recordId: string | null,
    identity: ModIdentity | null,
    changes: ModChanges,
  ): Promise<StandaloneMod>;

  /** 删除模组。 */
  removeMod(id: string): Promise<string[]>;
  /** 比较两个模组版本的差异。 */
  compareMods(before: string, after: string): Promise<ModComparison>;
  /** 把选中的若干模组版本打包成一个 zip，返回结果说明。 */
  exportMods(ids: string[]): Promise<string>;
  /** 导出模组包，返回输出路径。 */
  exportMod(id: string): Promise<string>;
  /** 启用 / 停用独立模组（启用会立即铺进游戏目录）。 */
  setModEnabled(id: string, enabled: boolean): Promise<string[]>;

  /** 订阅更新过程的日志（界面渲染成内嵌终端），返回取消订阅的函数。 */
  onUpdateLog(handler: (line: string) => void): Promise<() => void>;

  /**
   * 取出启动时自动挂载模组产生的提示（取一次即清空）。
   *
   * 空数组表示全部挂载成功；非空表示有模组未挂载，界面需提示用户，避免其误以为已生效。
   */
  takeMountWarnings(): Promise<string[]>;
}
