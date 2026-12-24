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

/** 启用前查到的冲突：这个战役要写、但已经被**另一个已启用**的战役占着。 */
export interface ActivationConflict {
  /** 相对游戏根目录，`/` 分隔。 */
  target: string;
  /** 占着它的那个战役槽位。 */
  slot: string;
  /** 槽位显示名（后端已经映射好了）。 */
  slot_name: string;
  /** 那个战役当前启用的版本 id。 */
  variant: string;
  variant_name: string;
}

/** 一个 `.SC2Hotkeys` 文件。 */
export interface HotkeyProfileInfo {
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

/** 战役命令卡上的一格。 */
export interface CampaignUnitCommand {
  button: string;
  name: string;
  key: string;
  slot: number;
  /** 同一命令可能在当前单位的多个卡页上出现。 */
  positions?: { card: string; slot: number }[];
  /** 有别名或通用键时，使用实际的 Commands 条目。 */
  binding_id?: string;
  hotkey_set?: string;
  missing_default?: boolean;
}

/** 战役里的一个单位及其命令卡按键。 */
export interface CampaignUnit {
  id: string;
  name: string;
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
 * 导入进度阶段：解压 → 安装（把文件搬进库目录）→ 铺进游戏目录（只在对已启用版本
 * 导入时才有）→ 完成。只有 finish 是真正的 100%。
 */
export type ImportStage = "extract" | "install" | "install-to-game" | "finish";

/** 导入进度：解压阶段有百分比，安装阶段只有已处理文件数。 */
export interface ImportProgressEvent {
  /** 阶段名；老后端没有这一项。 */
  stage?: ImportStage | null;
  /** 7-Zip 报的解压百分比（0–100）；目录导入与安装阶段没有这一项。 */
  percent?: number | null;
  /** 已处理文件数 / 清单里的文件总数。 */
  files?: number;
  totalFiles?: number;
  bytes?: number;
}

export interface LauncherApi {
  listVariantVersions(slot: string, variantId: string): Promise<VariantVersions>;
  previewVariantVersion(slot: string, variantId: string, path: string, targetVersion?: string, password?: string): Promise<VersionPreview>;
  manageVariantVersion(request: VersionRequest): Promise<string[]>;
  detectInstallation(): Promise<Installation | null>;
  /** 拉起（或复用）管理员助手；返回是否已就绪（用户取消 UAC 时是 false）。 */
  requestPrivilegedWorker(): Promise<boolean>;
  /**
   * 把一个写操作转给管理员助手执行（按需提权，docs/design/storage-and-elevation.md §3）。
   *
   * `op` 与参数与同名命令一致；返回值不保证与普通命令同形，
   * 界面做完这一步应当重新读一遍状态。
   */
  privilegedOp(op: string, args: unknown): Promise<unknown>;
  /** 启动时查一次有没有另一份数据要并；没有返回 null。 */
  mergeStatus(): Promise<MergeStatus | null>;
  /** 按 `<slot>/<variant>` 的选择应用合并；空对象 = 冲突全保留游戏目录那份。 */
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

  /** 打开 / 关掉隔离。**打开时会把现在这份 Banks 收成「原版」。** */
  setSaveIsolation(enabled: boolean): Promise<SaveIsolation>;

  /** 把现在这份存档存回它所属的组。 */
  saveCurrentSaves(): Promise<SaveIsolation>;

  /** 切到某个存档组（先存回现在这份）。 */
  switchSaveProfile(name: string): Promise<SaveIsolation>;

  /** 手动改归属：指给某个战役，或 null 表示算原版。 */
  assignSaveProfile(name: string, slot: string | null): Promise<SaveIsolation>;

  /** 现在的存档里有什么（我的文档 / StarCraft II / Banks）。 */
  listSaves(): Promise<SaveSet>;

  /** 把现在的存档备份一份。label 是备注（一般填战役名）。 */
  backupSaves(label: string): Promise<string>;

  /** 已经备份了哪些。 */
  listSaveBackups(): Promise<SaveBackup[]>;

  /** 还原一份备份；还原前会先把现在的存档另存一份，返回那份的名字。 */
  restoreSaves(name: string): Promise<string>;
  /** 把游戏里这份存档存进**指定的组**（存档页的「设为当前」），并把它记为当前组。 */
  saveIntoProfile(name: string): Promise<SaveIsolation>;
  /** 归属下拉的候选（键的算法在后端，界面别自己拼）。 */
  savesTargets(): Promise<SaveTarget[]>;
  /** 扫一遍**真实**存档目录（`Accounts/<账号>/<地域>/Saves` 与 `Banks`）。只读。 */
  scanSaves(): Promise<SaveInventory>;
  /** 一个存档组里有哪些存档文件（组详情用）。 */
  saveGroupFiles(name: string): Promise<SaveFile[]>;
  /** 把某一份存档挪到另一个组（= 改它归到哪个战役）。同名不覆盖。 */
  moveSaveFile(from: string, file: string, to: string): Promise<void>;
  /**
   * 把某一份存档挪到**某个战役 / 版本名下**（键来自 [savesTargets]）。
   *
   * 组是自动生成的：有现成组就挪进去，没有就新建并自动绑定。返回挪进去的组名。
   */
  moveSaveToKey(from: string, file: string, key: string): Promise<string>;

  /** 游戏是不是正跑着；跑着就返回进程名。切换前先问它。 */

  /** 启用前先看：会往游戏目录里放什么、覆盖什么、删什么（不写盘）。 */
  previewActivation(slot: string, variantId: string): Promise<Preview | null>;

  activateVariant(slot: string, variantId: string | null): Promise<string[]>;
  /** 停用全部战役：撤掉启动器写进游戏目录的全部战役文件（索引与存档组回原版）。 */
  deactivateAll(): Promise<string[]>;
  deleteVariant(slot: string, variantId: string): Promise<string[]>;
  launchGame(slot?: string): Promise<void>;
  revealPath(path: string): Promise<void>;
  pickPackage(): Promise<string | null>;
  /** 选一个**文件夹**当战役包（作者直接发的解开的包）。 */
  pickPackageFolder(): Promise<string | null>;
  /** 当前数据目录（战役库 / 工具 / 日志 / 临时文件都在它下面）。 */
  dataRootPath(): Promise<string>;
  /** 选一个数据目录；取消返回 null。 */
  pickDataRoot(): Promise<string | null>;
  /** 记住数据目录；重启启动器后生效。传 null 表示恢复默认。 */
  setDataRoot(path: string | null): Promise<void>;
  pickGameDirectory(): Promise<string | null>;
  /** 读取某个版本自带的封面图（data URL）；没有则返回 null。 */
  variantCover(slot: string, variantId: string): Promise<string | null>;

  /** 选完文件后的第一步：预检、判断归属、查冲突。不写任何文件。 */
  /**
   * 预检一个包。
   *
   * `entry` 是**用户从哪个入口点的导入**：`custom` 表示站在「自制战役」页 ——
   * 那就不再判断它属于哪部原版战役，直接按自制战役来。
   */
  /** 游戏目录里已经装着的自制战役（收编进库用）。 */
  listInstalledCampaigns(): Promise<InstalledCampaign[]>;

  /** 星际枢纽（SCNexus）托管目录里的战役；没装 SCNexus 时是空数组。 */
  listScnexusCampaigns(): Promise<ScnexusCampaign[]>;
  /**
   * 把星际枢纽里的一个战役转进启动器战役库。
   *
   * `removeSource` 为 true 时转换成功后会删除 SCNexus 里的源副本（它正在启用时后端会拒绝）。
   */
  convertScnexusCampaign(id: string, removeSource: boolean): Promise<ConvertedScnexus>;

  prepareImport(
    path: string,
    entry?: "campaign" | "custom",
    password?: string | null,
  ): Promise<ImportPreview>;
  /** 按指定战役导入；传了 slot 就按传的来，覆盖自动判定。 */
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

  /** 导出前的预检：会带走什么、星际枢纽格式会丢什么（不写盘）。 */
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
    /** 不传按弥音格式（兼容旧调用）；补丁导出走 exportPatch。 */
    format?: ExportFormat,
  ): Promise<ExportReport>;
  pickExportPath(defaultName: string): Promise<string | null>;

  /** 当前程序版本。 */
  /** 扫描账号与离线目录下的全部 `.SC2Hotkeys`。 */
  listHotkeyProfiles(): Promise<HotkeyProfileInfo[]>;
  /** 读取并解析一个热键档。 */
  readHotkeyProfile(path: string): Promise<HotkeyEntry[]>;
  /** 只改点名的条目；写前备份。 */
  updateHotkeyProfile(path: string, changes: HotkeyEntry[], expected: HotkeyEntry[]): Promise<HotkeyEntry[]>;
  /** 只恢复同账号同档案最后一次保存前的备份。 */
  restoreHotkeyProfile(path: string, expected: HotkeyEntry[]): Promise<HotkeyEntry[]>;
  /** 解析某个已安装战役自带的默认热键。 */
  listCampaignHotkeys(slot: string, variantId: string): Promise<CampaignHotkeyEntry[]>;
  /** 按单位归组解析战役命令卡与默认键。 */
  listCampaignUnits(slot: string, variantId: string, mode?: "preload" | "refresh"): Promise<CampaignUnit[]>;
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
  /** 换上新版本并退出程序。 */
  applyUpdate(): Promise<void>;
  latestSc2Video(): Promise<string | null>;
  openUrl(url: string): Promise<void>;
  /** 订阅下载进度，返回取消订阅的函数。 */
  onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<() => void>;
  /** 订阅战役包安装进度。后端没有这个事件时可以不实现，进度条停在不确定态。 */
  onImportProgress?(handler: (event: ImportProgressEvent) => void): Promise<() => void>;
  /** 列出版本里的地图。 */
  variantMaps(slot: string, variantId: string): Promise<MapEntry[]>;
  /** 列出版本里的模组与挂载状态。 */
  variantMods(slot: string, variantId: string): Promise<ModEntry[]>;
  /** 改挂载清单。 */
  setMountedMods(slot: string, variantId: string, mods: string[]): Promise<Variant>;
  /** 改主地图；传 null 清空。 */
  setMainMap(slot: string, variantId: string, map: string | null): Promise<Variant>;
  /** 这个版本该用哪张地图作为入口。 */
  mainMapChoice(slot: string, variantId: string): Promise<MainMapChoice>;
  /** 铺模组并用编辑器打开某张地图。 */
  openMapInEditor(slot: string, variantId: string, map: string): Promise<EditorLaunch>;
  /** 探一下站点支不支持 HTTPS：支持返回 https 那份，不支持返回 http 那份。 */
  resolveSiteUrl(https: string, http: string): Promise<string>;
  /** 用压缩包更新某个战役（删旧的装新的；该跟着走的记录会带过去）。 */
  updateVariantFromPackage(
    slot: string,
    variantId: string | null,
    path: string,
    password?: string | null,
  ): Promise<UpdateResult>;
  /** 直接启动星际争霸并进这张地图（不经过编辑器）。 */
  launchGameWithMap(slot: string, variantId: string, map: string): Promise<GameLaunch>;
  /** 启动某个战役版本自带的控制面板；后端已经在跑时直接复用（`reused`）。 */
  openCompanion(campaignId: string, variantId: string): Promise<CompanionLaunch>;
  /** 在启动器里打开（或唤回）面板窗口；窗口由 Rust 侧管理。 */
  showCompanion(campaignId: string, variantId: string): Promise<void>;
  /** 结束某个版本的面板后端（卡片上的「结束」）。 */
  stopCompanion(campaignId: string, variantId: string): Promise<void>;
  /** 当前在跑的面板后端；界面用它画每个版本的状态。 */
  runningCompanions(): Promise<CompanionRunning[]>;
  /** exe 式自定义启动器：托管进我们的窗口。 */
  openNativeLauncher(campaignId: string, variantId: string): Promise<void>;
  /** exe 式自定义启动器：只启动它自己的进程，不托管。 */
  spawnNativeLauncher(campaignId: string, variantId: string): Promise<void>;
  /** 结束启动器子进程（托管与独立进程一起收）。 */
  stopNativeLauncher(): Promise<void>;
  /** 退出启动器（确认框里选了「退出并结束面板」）：先收掉所有面板。 */
  quitLauncher(): Promise<void>;
  /** 最小化到托盘（确认框里选了「最小化到托盘」）：面板继续在后台运行。 */
  hideLauncher(): Promise<void>;
  /** 该版本可直接阅读的纯文本说明。 */
  variantAuthorNotes(slot: string, variantId: string): Promise<AuthorNote[]>;
  variantGameCommands(slot: string, variantId: string, refresh: boolean): Promise<GameCommands>;
  /** 版本自带的说明文档；没有就是 null。 */
  variantDoc(slot: string, variantId: string): Promise<DocInfo | null>;
  /** 读出说明文档的字节，交给 PDF 渲染器。 */
  readDoc(slot: string, variantId: string): Promise<ArrayBuffer>;

  /** 可选工具的清单与安装状态。 */
  /** 平台能力查询（跨任务契约：docs/macos-port.md §6）。 */
  platformCapabilities(): Promise<PlatformCapabilities>;
  listTools(): Promise<ToolStatus[]>;
  /** 把内置的弥音鼠标指针安装到当前用户并立即启用；返回结果说明。 */
  installMiyinCursor(): Promise<string>;
  /** 最小化窗口。 */
  windowMinimize(): Promise<void>;
  /** 最大化 / 还原；返回操作后是不是最大化。 */
  windowToggleMaximize(): Promise<boolean>;
  /** 关窗口。 */
  windowClose(): Promise<void>;
  /** 现在是不是最大化。 */
  windowIsMaximized(): Promise<boolean>;

  /** 启动时调：没装就静默装上；之前失败过就不再试。 */
  ensureTool(id: string): Promise<ToolEnsure>;
  /** 某个工具有哪些版本可装。 */
  toolReleases(id: string): Promise<ToolRelease[]>;
  /** 装一个工具；version 传 null 表示装最新的。 */
  installTool(id: string, version: string | null): Promise<ToolStatus>;
  /** 卸载一个工具。 */
  uninstallTool(id: string): Promise<void>;
  /** 在浏览器里打开工具的仓库。 */
  openToolRepo(id: string): Promise<void>;
  /** 诊断归档 CLI，尚未就绪时重新尝试准备。 */
  diagnoseSevenZip(): Promise<SevenZipStatus>;
  /** 修复内置 7-Zip：丢掉缓存重新释放一遍，再返回诊断结果。 */
  repairSevenZip(): Promise<SevenZipStatus>;

  /** 全库模组汇总。 */
  listLibraryMods(): Promise<LibraryMod[]>;
  /** 游戏目录 Mods/ 里实际放着的模组。 */
  listGameMods(): Promise<GameModEntry[]>;
  /** 独立模组库。 */
  listStandaloneMods(): Promise<StandaloneMod[]>;
  /** 选一个模组包：file（压缩包 / .SC2Mod）或 folder。 */
  pickModSource(kind: "file" | "folder"): Promise<string | null>;
  /** 导入前的预检：这个包是谁、库里有没有同族的。 */
  previewMod(path: string, password?: string): Promise<ModPreview>;
  /** 导入模组包。 */
  importMod(path: string, mode?: ModImportMode, password?: string): Promise<ModImport>;
  /** 改模组信息。 */
  updateMod(id: string, changes: ModChanges): Promise<StandaloneMod>;
  /**
   * 改一个模组的元数据。
   *
   * 独立模组和战役包带来的模组走同一条路 —— 改的都是记录，不动包里的原始文件。
   * 战役模组第一次编辑时会先建一条记录。
   */
  editMod(
    recordId: string | null,
    identity: ModIdentity | null,
    changes: ModChanges,
  ): Promise<StandaloneMod>;

  /** 删掉模组。 */
  removeMod(id: string): Promise<string[]>;
  /** 比两个模组版本差在哪。 */
  compareMods(before: string, after: string): Promise<ModComparison>;
  /** 把选中的若干模组版本打包成一个 zip，返回结果说明。 */
  exportMods(ids: string[]): Promise<string>;
  /** 导出模组包，返回写到哪了。 */
  exportMod(id: string): Promise<string>;
  /** 启用 / 停用独立模组（启用会立刻铺进游戏目录）。 */
  setModEnabled(id: string, enabled: boolean): Promise<string[]>;

  /** 订阅更新过程的日志（界面渲染成内嵌终端），返回取消订阅的函数。 */
  onUpdateLog(handler: (line: string) => void): Promise<() => void>;

  /**
   * 取走启动时自动挂载模组攒下的提示（取一次就清空）。
   *
   * 空数组表示一切正常；非空说明上次模组没挂全，界面该告诉用户，别让他以为已经生效。
   */
  takeMountWarnings(): Promise<string[]>;
}
