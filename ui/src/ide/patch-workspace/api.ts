import { invoke } from "@tauri-apps/api/core";

export type TrackedPath = { path: string; is_dir: boolean };
export type PrefixRemap = { from: string; to: string };
export type WorkspaceSpec = {
  mod_name: string;
  source_root: string;
  selections: TrackedPath[];
  remaps: PrefixRemap[];
};
export type WorkspaceSummary = { workspace: WorkspaceSpec; version: string; file_count: number };
/** 界面上「已打开的基线索引」：摘要 + 索引文件路径。 */
export type OpenWorkspace = WorkspaceSummary & { indexPath: string };
export type HashMode = "strict" | "fast";
/**
 * 一次路径调整：`from` 是基线比对得到的原映射包内路径，`to` 是补丁里最终写入的路径。
 * 只作用于写入项；删除项始终留在原路径。
 */
export type PathEdit = { from: string; to: string };
export type PatchManifest = {
  mod_name: string;
  from_version: string;
  to_version: string;
  writes: { path: string; sha256: string; size: number }[];
  deletes: string[];
};
export type PatchAsset = { path: string; mod_name: string; from_version: string; to_version: string };
export type AggregateManifest = {
  mod_name: string;
  to_version: string;
  patches: { path: string; from_version: string; to_version: string }[];
  plans: { from_version: string; patches: string[] }[];
};

/** 没带路径调整时就不发这个键 —— 后端把它当可选参数，缺省即「不调整」。 */
function withPathEdits(pathEdits?: PathEdit[]) {
  return pathEdits?.length ? { pathEdits } : {};
}

export const patchWorkspaceApi = {
  pickIndex: (create: boolean) => invoke<string | null>("dev_patch_pick_index", { create }),
  pickSource: (root: string | null, directory: boolean) =>
    invoke<string | null>("dev_patch_pick_source", { root, directory }),
  listSourceChildren: (root: string, relative: string) =>
    invoke<TrackedPath[]>("dev_patch_list_source_children", { root, relative }),
  readIgnore: (root: string) => invoke<string>("dev_patch_read_ignore", { root }),
  writeIgnore: (root: string, contents: string) => invoke<void>("dev_patch_write_ignore", { root, contents }),
  pickInputs: () => invoke<string[]>("dev_patch_pick_inputs"),
  pickOutputDirectory: (directory: string | null) =>
    invoke<string | null>("dev_patch_pick_output_directory", { directory }),
  scanOutputDirectory: (directory: string) =>
    invoke<PatchAsset[]>("dev_patch_scan_output_directory", { directory }),
  exportPatchToDirectory: (
    indexPath: string,
    version: string,
    mode: HashMode,
    directory: string,
    selectedPaths?: string[],
    pathEdits?: PathEdit[],
  ) =>
    invoke<{ manifest: PatchManifest; path: string }>("dev_patch_export_to_directory", {
      indexPath, version, mode, directory,
      ...(selectedPaths ? { selectedPaths } : {}),
      ...withPathEdits(pathEdits),
    }),
  pickExport: (defaultName: string) => invoke<string | null>("dev_pick_export_path", { defaultName }),
  initialize: (indexPath: string, workspace: WorkspaceSpec, version: string) =>
    invoke<WorkspaceSummary>("dev_patch_initialize", { indexPath, workspace, version }),
  load: (indexPath: string) => invoke<WorkspaceSummary>("dev_patch_load", { indexPath }),
  /** 不带选中与路径调整的完整比对结果 —— 界面上的最终路径树由它推出来。 */
  preview: (indexPath: string, version: string, mode: HashMode) =>
    invoke<PatchManifest>("dev_patch_preview", { indexPath, version, mode }),
  /** 按选中项与路径调整重算，拿到补丁里真正会出现的写入与删除。 */
  previewSelected: (
    indexPath: string,
    version: string,
    mode: HashMode,
    selectedPaths?: string[],
    pathEdits?: PathEdit[],
  ) =>
    invoke<PatchManifest>("dev_patch_preview", {
      indexPath, version, mode,
      ...(selectedPaths ? { selectedPaths } : {}),
      ...withPathEdits(pathEdits),
    }),
  exportPatch: (
    indexPath: string,
    version: string,
    mode: HashMode,
    dest: string,
    selectedPaths?: string[],
    pathEdits?: PathEdit[],
  ) =>
    invoke<PatchManifest>("dev_patch_export", {
      indexPath, version, mode, dest,
      ...(selectedPaths ? { selectedPaths } : {}),
      ...withPathEdits(pathEdits),
    }),
  planAggregate: (inputs: string[], starts: string[]) =>
    invoke<AggregateManifest>("dev_patch_plan_aggregate", { inputs, starts }),
  exportAggregate: (inputs: string[], starts: string[], dest: string) =>
    invoke<AggregateManifest>("dev_patch_export_aggregate", { inputs, starts, dest }),
};
