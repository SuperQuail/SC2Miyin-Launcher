/**
 * 与 Rust 后端通信的桥接层。
 *
 * 真实桌面桥只做一件事：把命令名与参数原样交给 Tauri 的 `invoke`。
 * 没有 Tauri 运行时（例如直接用浏览器打开 `vite dev`）时退回 `./demo` 的演示后端，
 * 界面可以脱离桌面壳独立开发与截图验证；演示数据在 `./demo/` 里按域拆分。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import {
  delay,
  demo,
  demoActivationConflicts,
  demoClearMapsAndMods,
  demoDeploymentConflicts,
  demoDisableDeployConflicts,
} from "./demo";
import type {
  AuthorNote,
  BilibiliBrowserState,
  GameCommands,
  BoundPatch,
  CompanionLaunch,
  CompanionRunning,
  Composition,
  ConvertedScnexus,
  DetectedProxy,
  ExportPreview,
  ScnexusCampaign,
  DocInfo,
  EditorLaunch,
  ExportReport,
  GameLaunch,
  GameModEntry,
  ImportPreview,
  ImportedVariant,
  ImportProgressEvent,
  CampaignHotkeyEntry,
  CampaignKeyView,
  CampaignUnit,
  GameGlobalKey,
  HotkeyEntry,
  HotkeyProfileInfo,
  Installation,
  InstalledCampaign,
  LauncherApi,
  LibraryMod,
  MainMapChoice,
  MapEntry,
  MergeStatus,
  ModComparison,
  ModEntry,
  ModImport,
  ModPreview,
  NetworkSettings,
  PackageInspection,
  Patch,
  Preview,
  SaveBackup,
  SaveFile,
  SaveInventory,
  SaveIsolation,
  SaveSet,
  SaveTarget,
  SevenZipStatus,
  SlotView,
  StandaloneMod,
  Staged,
  ToolEnsure,
  ToolRelease,
  ToolStatus,
  PlatformCapabilities,
  UpdateCheck,
  UpdateProgress,
  UpdateResult,
  Variant,
  ActivationConflict,
  DeployConflict,
} from "./types";

export type { ActivationConflict, DeployConflict } from "./types";

/** 是否运行在 Tauri 桌面壳里。 */
export const isDesktop =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** 真实后端。 */
const desktop: LauncherApi = {
  detectInstallation: () => invoke<Installation | null>("detect_installation"),
  requestPrivilegedWorker: () => invoke<boolean>("request_privileged_worker"),
  privilegedOp: (op, args) => invoke<unknown>("privileged_op", { op, args }),
  setInstallation: (path) => invoke<Installation>("set_installation", { path }),
  libraryRoot: () => invoke<string>("library_root"),
  listSlots: () => invoke<SlotView[]>("list_slots"),
  mergeStatus: () => invoke<MergeStatus | null>("merge_status"),
  mergeApply: (choices) => invoke<void>("merge_apply", { choices }),
  inspectPackage: (path) => invoke<PackageInspection>("inspect_package", { path }),
  saveIsolation: () => invoke<SaveIsolation>("save_isolation"),
  setSaveIsolation: (enabled) => invoke<SaveIsolation>("set_save_isolation", { enabled }),
  saveCurrentSaves: () => invoke<SaveIsolation>("save_current_saves"),
  switchSaveProfile: (name) => invoke<SaveIsolation>("switch_save_profile", { name }),
  assignSaveProfile: (name, slot) => invoke<SaveIsolation>("assign_save_profile", { name, slot }),
  listSaves: () => invoke<SaveSet>("list_saves"),
  backupSaves: (label) => invoke<string>("backup_saves", { label }),
  listSaveBackups: () => invoke<SaveBackup[]>("list_save_backups"),
  restoreSaves: (name) => invoke<string>("restore_saves", { name }),
  saveIntoProfile: (name) => invoke<SaveIsolation>("save_into_profile", { name }),
  scanSaves: () => invoke<SaveInventory>("scan_saves"),
  savesTargets: () => invoke<SaveTarget[]>("saves_targets"),
  saveGroupFiles: (name) => invoke<SaveFile[]>("save_group_files", { name }),
  moveSaveFile: (from, file, to) => invoke<void>("move_save_file", { from, file, to }),
  moveSaveToKey: (from, file, key) => invoke<string>("move_save_to_key", { from, file, key }),

  /** 启用前预览：将向游戏目录写入、覆盖、删除哪些文件（不写盘）。 */
  previewActivation: (slot, variantId) =>
    invoke<Preview>("preview_activation", { slot, variantId }),
  activateVariant: (slot, variantId) =>
    invoke<string[]>("activate_variant", { slot, variantId }),
  deactivateAll: () => invoke<string[]>("deactivate_all_campaigns"),
  listVariantVersions: (slot, variantId) => invoke("list_variant_versions", { slot, variantId }),
  previewVariantVersion: (slot, variantId, path, targetVersion, password) => invoke("preview_variant_version", { slot, variantId, path, targetVersion, password }),
  manageVariantVersion: (request) => invoke("manage_variant_version", { ...request }),
  deleteVariant: (slot, variantId) => invoke<string[]>("delete_variant", { slot, variantId }),
  launchGame: (slot) => invoke<void>("launch_game", { slot: slot ?? null }),
  revealPath: (path) => invoke<void>("reveal_path", { path }),
  pickPackage: () => invoke<string | null>("pick_package"),
  pickPackageFolder: () => invoke<string | null>("pick_package_folder"),
  dataRootPath: () => invoke<string>("data_root_path"),
  pickDataRoot: () => invoke<string | null>("pick_data_root"),
  setDataRoot: (path) => invoke<void>("set_data_root", { path }),
  pickGameDirectory: () => invoke<string | null>("pick_game_directory"),
  pickCustomWallpaper: () => invoke<string>("pick_custom_wallpaper"),
  loadCustomWallpaper: () => invoke<string>("load_custom_wallpaper"),
  variantCover: (slot, variantId) => invoke<string | null>("variant_cover", { slot, variantId }),

  listInstalledCampaigns: () => invoke<InstalledCampaign[]>("list_installed_campaigns"),
  listScnexusCampaigns: () => invoke<ScnexusCampaign[]>("list_scnexus_campaigns"),
  convertScnexusCampaign: (id, removeSource) =>
    invoke<ConvertedScnexus>("convert_scnexus_campaign", { id, removeSource }),
  prepareImport: (path, entry, password) =>
    invoke<ImportPreview>("prepare_import", { path, entry: entry ?? null, password: password ?? null }),
  importPackageWith: (path, slot, mode, password, name) =>
    invoke<ImportedVariant>("import_package", {
      path,
      slot,
      mode,
      password: password ?? null,
      name: name ?? null,
    }),
  updateVariant: (slot, variantId, changes) =>
    invoke<Variant>("update_variant", { slot, variantId, changes }),

  listPatches: () => invoke<Patch[]>("list_patches"),
  listBindings: (slot, variant) =>
    invoke<BoundPatch[]>("list_bindings", { slot, variant }),
  listAvailablePatches: (slot, variant) =>
    invoke<BoundPatch[]>("list_available_patches", { slot, variant }),
  importPatch: (path, password, slot, variant, name) =>
    invoke<Patch>("import_patch", { path, password, slot, variant, name: name ?? null }),
  inspectIncrementalPatch: (path) => invoke("inspect_incremental_patch", { path }),
  previewIncrementalPatch: (path, slot, variantId, targetVersion) =>
    invoke("preview_incremental_patch", { path, slot, variantId, targetVersion }),
  applyIncrementalPatch: ({ path, ...confirmed }) => invoke("apply_incremental_patch", { path, confirmed }),
  listIncrementalPatchBackups: (slot, variantId) =>
    invoke("list_incremental_patch_backups", { slot: slot ?? null, variantId: variantId ?? null }),
  rollbackIncrementalPatch: (slot, variantId, backupId) =>
    invoke("rollback_incremental_patch", { slot, variantId, backupId }),
  deleteIncrementalPatchBackup: (slot, variantId, backupId) =>
    invoke("delete_incremental_patch_backup", { slot, variantId, backupId }),
  autoBindPatches: () => invoke<string[]>("auto_bind_patches"),
  bindPatch: (slot, variant, patchId) =>
    invoke<void>("bind_patch", { slot, variant, patchId }),
  unbindPatch: (slot, variant, patchId) =>
    invoke<void>("unbind_patch", { slot, variant, patchId }),
  configurePatch: (slot, variant, patchId, enabled, priority) =>
    invoke<unknown>("configure_patch", { slot, variant, patchId, enabled, priority }),
  deletePatch: (patchId) => invoke<void>("delete_patch", { patchId }),
  updatePatch: (patchId, changes) => invoke<Patch>("update_patch", { patchId, changes }),
  exportPatch: (patchId, destination) =>
    invoke<ExportReport>("export_patch", { patchId, destination }),
  previewComposition: (slot, variantId) =>
    invoke<Composition>("preview_composition", { slot, variantId }),

  previewExportVariant: (slot, variantId, mergePatches, format) =>
    invoke<ExportPreview>("preview_export_variant", { slot, variantId, mergePatches, format }),
  exportVariant: (slot, variantId, destination, mergePatches, format) =>
    invoke<ExportReport>("export_variant", {
      slot,
      variantId,
      destination,
      mergePatches,
      format: format ?? "miyin",
    }),
  pickExportPath: (defaultName) => invoke<string | null>("pick_export_path", { defaultName }),

  variantMaps: (slot, variantId) => invoke<MapEntry[]>("variant_maps", { slot, variantId }),
  variantMods: (slot, variantId) => invoke<ModEntry[]>("variant_mods", { slot, variantId }),
  setMountedMods: (slot, variantId, mods) =>
    invoke<Variant>("set_mounted_mods", { slot, variantId, mods }),
  setMainMap: (slot, variantId, map) =>
    invoke<Variant>("set_main_map", { slot, variantId, map }),
  mainMapChoice: (slot, variantId) =>
    invoke<MainMapChoice>("main_map_choice", { slot, variantId }),
  openMapInEditor: (slot, variantId, map) =>
    invoke<EditorLaunch>("open_map_in_editor", { slot, variantId, map }),
  launchGameWithMap: (slot, variantId, map) =>
    invoke<GameLaunch>("launch_game_with_map", { slot, variantId, map }),
  openCompanion: (campaignId, variantId) =>
    invoke<CompanionLaunch>("companion_open", { campaignId, variantId }),
  showCompanion: (campaignId, variantId) =>
    invoke<void>("companion_show", { campaignId, variantId }),
  stopCompanion: (campaignId, variantId) =>
    invoke<void>("companion_stop", { campaignId, variantId }),
  runningCompanions: () => invoke<CompanionRunning[]>("companion_running"),
  /** exe 式自定义启动器：独立进程启动，只注入启动参数，不托管进程。 */
  spawnNativeLauncher: (campaignId, variantId) =>
    invoke<void>("native_launcher_spawn", { campaignId, variantId }),
  quitLauncher: () => invoke<void>("quit_launcher"),
  hideLauncher: () => invoke<void>("hide_launcher"),
  resolveSiteUrl: (https, http) => invoke<string>("resolve_site_url", { https, http }),
  updateVariantFromPackage: (slot, variantId, path, password) =>
    invoke<UpdateResult>("update_variant_from_package", {
      slot,
      variantId,
      path,
      password: password ?? null,
    }),
  variantAuthorNotes: (slot, variantId) =>
    invoke<AuthorNote[]>("variant_author_notes", { slot, variantId }),
  variantGameCommands: (slot, variantId, refresh) =>
    invoke<GameCommands>("variant_game_commands", { slot, variantId, refresh }),
  variantDoc: (slot, variantId) => invoke<DocInfo | null>("variant_doc", { slot, variantId }),
  listLibraryMods: () => invoke<LibraryMod[]>("list_library_mods"),
  listGameMods: () => invoke<GameModEntry[]>("list_game_mods"),
  listStandaloneMods: () => invoke<StandaloneMod[]>("list_standalone_mods"),
  windowMinimize: () => invoke<void>("window_minimize"),
  windowToggleMaximize: () => invoke<boolean>("window_toggle_maximize"),
  windowClose: () => invoke<void>("window_close"),
  windowIsMaximized: () => invoke<boolean>("window_is_maximized"),

  platformCapabilities: () => invoke<PlatformCapabilities>("get_platform_capabilities"),
  listTools: () => invoke<ToolStatus[]>("list_tools"),
  installMiyinCursor: () => invoke<string>("install_miyin_cursor"),
  diagnoseSevenZip: () => invoke<SevenZipStatus>("diagnose_sevenzip"),
  repairSevenZip: () => invoke<SevenZipStatus>("repair_sevenzip"),
  ensureTool: (id) => invoke<ToolEnsure>("ensure_tool", { id }),
  toolReleases: (id) => invoke<ToolRelease[]>("tool_releases", { id }),
  installTool: (id, version) => invoke<ToolStatus>("install_tool", { id, version }),
  uninstallTool: (id) => invoke<void>("uninstall_tool", { id }),
  openToolRepo: (id) => invoke<void>("open_tool_repo", { id }),
  pickModSource: (kind) => invoke<string | null>("pick_mod_source", { kind }),
  previewMod: (path, password) => invoke<ModPreview>("preview_mod", { path, password }),
  importMod: (path, mode, password) => invoke<ModImport>("import_mod", { path, mode: mode ?? null, password }),
  updateMod: (id, changes) => invoke<StandaloneMod>("update_mod", { id, changes }),
  editMod: (recordId, identity, changes) =>
    invoke<StandaloneMod>("edit_mod", { recordId, identity, changes }),
  removeMod: (id) => invoke<string[]>("remove_mod", { id }),
  exportMod: (id) => invoke<string>("export_mod", { id }),
  exportMods: (ids) => invoke<string>("export_mods", { ids }),
  compareMods: (before, after) => invoke<ModComparison>("compare_mods", { before, after }),
  setModEnabled: (id, enabled) => invoke<string[]>("set_mod_enabled", { id, enabled }),
  readDoc: (slot, variantId) =>
    invoke<ArrayBuffer>("read_doc", { slot, variantId }),

  listHotkeyProfiles: () => invoke<HotkeyProfileInfo[]>("list_hotkey_profiles"),
  readHotkeyProfile: (path) => invoke<CampaignKeyView>("read_hotkey_profile", { path }).then((v) => v.entries),
  readCampaignBindings: (path, slot, variantId) =>
    invoke<CampaignKeyView>("read_hotkey_profile", { path, target: { slot, variant_id: variantId } }),
  updateHotkeyProfile: (path, changes, expected, target) =>
    invoke<HotkeyEntry[]>("update_hotkey_profile", { path, changes, expected, target }),
  restoreHotkeyProfile: (path, expected, target) =>
    invoke<HotkeyEntry[]>("restore_hotkey_profile", { path, expected, target }),
  listCampaignHotkeys: (slot, variantId) =>
    invoke<CampaignHotkeyEntry[]>("list_campaign_hotkeys", { slot, variantId }),
  listCampaignUnits: (slot, variantId, mode) =>
    invoke<CampaignUnit[]>("list_campaign_units", { slot, variantId, mode }),
  hotkeyDefaults: () => invoke<GameGlobalKey[]>("hotkey_defaults"),
  hotkeyIcons: (items, slot, variantId) =>
    invoke<(string | null)[]>("hotkey_icons", { items, slot, variantId }),
  releaseHotkeyAssets: () => invoke<void>("release_hotkey_assets"),
  updateCampaignHotkeys: (slot, variantId, changes) =>
    invoke<CampaignHotkeyEntry[]>("update_campaign_hotkeys", { slot, variantId, changes }),

  appVersion: () => invoke<string>("app_version"),
  takeMountWarnings: () => invoke<string[]>("take_mount_warnings"),
  networkSettings: () => invoke<NetworkSettings>("network_settings"),
  setNetworkSettings: (settings) => invoke<void>("set_network_settings", { settings }),
  detectedProxy: () => invoke<DetectedProxy | null>("detected_proxy"),
  checkUpdate: () => invoke<UpdateCheck>("check_update"),
  downloadUpdate: (version) => invoke<Staged>("download_update", { version }),
  applyUpdate: () => invoke<void>("apply_update"),
  latestSc2Video: () => invoke<string | null>("latest_sc2_video"),
  openUrl: (url) => invoke<void>("open_url", { url }),
  bilibiliShow: (bounds) =>
    invoke<void>("bilibili_show", {
      x: bounds.x,
      y: bounds.y,
      width: bounds.width,
      height: bounds.height,
      url: bounds.url ?? null,
    }),
  bilibiliHide: () => invoke<void>("bilibili_hide"),
  bilibiliNavigate: (url) => invoke<void>("bilibili_navigate", { url }),
  bilibiliBack: () => invoke<void>("bilibili_back"),
  bilibiliForward: () => invoke<void>("bilibili_forward"),
  bilibiliReload: () => invoke<void>("bilibili_reload"),
  bilibiliRefreshLogin: () => invoke<boolean>("bilibili_refresh_login"),
  bilibiliState: () => invoke<BilibiliBrowserState>("bilibili_state"),
  openBilibiliMini: (url, title) =>
    invoke<void>("bilibili_open_mini", { url, title: title ?? null }),
  onBilibiliState: async (handler) =>
    listen<BilibiliBrowserState>("bilibili://state", (event) => handler(event.payload)),
  onBilibiliLogin: async (handler) =>
    listen<string>("bilibili://login", (event) => handler(event.payload)),
  onUpdateProgress: async (handler) =>
    listen<UpdateProgress>("update://progress", (event) => handler(event.payload)),
  onUpdateLog: async (handler) =>
    listen<string>("update://log", (event) => handler(event.payload)),
  // 解压阶段上报 7-Zip 的百分比，铺放阶段上报已完成文件数；事件不可用时界面保持不确定状态。
  onImportProgress: async (handler) =>
    listen<ImportProgressEvent>("import://progress", (event) => handler(event.payload)),
};

/** 当前可用的后端实现。 */
export const api: LauncherApi = isDesktop ? desktop : demo;

/**
 * 启用前检查：是否会覆盖**其他已启用战役**的文件。
 *
 * **只读**：后端该命令不写入任何文件，界面必须在写盘之前调用。
 * 单独导出而未纳入 `LauncherApi`：该函数只在启用流程中使用一次，无须扩展接口表。
 */
export async function activationConflicts(
  slot: string,
  variantId: string,
): Promise<ActivationConflict[]> {
  if (isDesktop) {
    return invoke<ActivationConflict[]>("activation_conflicts", { slot, variantId });
  }
  return delay(demoActivationConflicts(slot, variantId));
}

/**
 * 部署前快速冲突检查：目标被其他已启用 Mod 占用，或已有未托管文件。
 *
 * **只读**，只比较目标路径与文件是否存在，不读取包内容。
 */
export async function deploymentConflicts(
  slot: string,
  variantId: string,
): Promise<DeployConflict[]> {
  if (isDesktop) {
    return invoke<DeployConflict[]>("deployment_conflicts", { slot, variantId });
  }
  return delay(demoDeploymentConflicts(slot, variantId));
}

/** 停用与部署目标冲突的已启用 Mod：只撤下其文件并停用，保留 Mod 内容。 */
export async function disableDeployConflicts(slot: string, variantId: string): Promise<string[]> {
  if (isDesktop) {
    return invoke<string[]>("disable_deploy_conflicts", { slot, variantId });
  }
  return delay(demoDisableDeployConflicts(slot, variantId));
}

/** 清空游戏目录的 Maps 与 Mods 文件夹：`recycle` 移入回收站，`delete` 直接删除。 */
export async function clearMapsAndMods(mode: "recycle" | "delete"): Promise<string[]> {
  if (isDesktop) {
    return invoke<string[]>("clear_maps_and_mods", { mode });
  }
  return delay(demoClearMapsAndMods(mode));
}
