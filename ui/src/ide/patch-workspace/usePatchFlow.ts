import { useEffect, useMemo, useState } from "react";

import { isDesktop } from "../api";
import { patchWorkspaceApi as api, type HashMode, type OpenWorkspace, type PatchManifest } from "./api";
import { DEMO_MANIFEST, demoSelect } from "./demo";
import {
  findProblems, finalEntries, hasEdits, NO_EDITS, pathEditsFor,
  type FinalEntry, type PathEdits, type ProblemKind,
} from "./pathEdits";
import type { WorkspaceAction } from "./useAction";

type OutputState = { key: string; manifest: PatchManifest | null; error: string };

export type PatchFlow = {
  version: string;
  mode: HashMode;
  /** 不带勾选与调整的完整比对结果 —— 最终路径树由它推出来。 */
  manifest: PatchManifest | null;
  /** 预览结果与当前基线版本不一致（索引被换过）。 */
  staleBaseline: boolean;
  entries: FinalEntry[];
  problems: Map<string, ProblemKind>;
  selected: ReadonlySet<string>;
  edits: PathEdits;
  canUndo: boolean;
  canResetAll: boolean;
  /** 按当前勾选与调整重算出来的实际输出；`stale` 表示算完之后又变了。 */
  output: { manifest: PatchManifest | null; error: string; stale: boolean; computed: boolean };
  exported: boolean;
  counts: { writes: number; deletes: number; chosen: number; total: number; moved: number; folders: number };
  setVersion: (value: string) => void;
  setMode: (mode: HashMode) => void;
  scan: () => void;
  refreshOutput: () => void;
  toggle: (paths: string[], checked: boolean) => void;
  applyEdits: (next: PathEdits) => void;
  undo: () => void;
  resetAll: () => void;
  exportPatch: () => void;
};

/**
 * 补丁流程的全部状态：目标版本、预览结果、勾选、路径调整与实际输出。
 * 提升到这一层，分步指示、中部路径树与右侧检查器才能读到同一份进度。
 */
export function usePatchFlow({ current, action, outputDirectory = "", onExported, onOpen }: {
  current: OpenWorkspace | null;
  action: WorkspaceAction;
  outputDirectory?: string;
  onExported?: () => void;
  onOpen: (workspace: OpenWorkspace | null) => void;
}): PatchFlow {
  const [version, setVersionState] = useState("");
  const [mode, setModeState] = useState<HashMode>("strict");
  const [manifest, setManifest] = useState<PatchManifest | null>(null);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [edits, setEdits] = useState<PathEdits>(NO_EDITS);
  const [history, setHistory] = useState<PathEdits[]>([]);
  const [output, setOutput] = useState<OutputState | null>(null);
  const [computed, setComputed] = useState(false);
  const [exported, setExported] = useState(false);

  const indexPath = current?.indexPath ?? "";
  const baselineVersion = current?.version ?? "";
  const { setMessage } = action;

  // 换索引或索引版本变了：旧预览一律作废。
  useEffect(() => {
    setManifest(null);
    setSelected(new Set());
    setEdits(NO_EDITS);
    setHistory([]);
    setOutput(null);
    setComputed(false);
  }, [indexPath, baselineVersion]);

  const entries = useMemo(() => (manifest ? finalEntries(manifest, edits) : []), [manifest, edits]);
  const problems = useMemo(() => findProblems(entries, edits), [entries, edits]);
  const selectedPaths = useMemo(() => [...selected], [selected]);
  const pathEdits = useMemo(() => pathEditsFor(entries, selected), [entries, selected]);
  const requestKey = useMemo(
    () => JSON.stringify([indexPath, version.trim(), mode, selectedPaths, pathEdits]),
    [indexPath, version, mode, selectedPaths, pathEdits],
  );
  const outputState = output?.key === requestKey ? output : null;

  function clearPreview() {
    setManifest(null);
    setSelected(new Set());
    setEdits(NO_EDITS);
    setHistory([]);
    setOutput(null);
    setComputed(false);
  }

  function toggle(paths: string[], checked: boolean) {
    setSelected((previous) => {
      const next = new Set(previous);
      for (const path of paths) {
        if (checked) next.add(path);
        else next.delete(path);
      }
      return next;
    });
  }

  function applyEdits(next: PathEdits) {
    setHistory((previous) => [...previous, edits]);
    setEdits(next);
  }

  function undo() {
    const previous = history[history.length - 1];
    if (!previous) return;
    setHistory(history.slice(0, -1));
    setEdits(previous);
  }

  function resetAll() {
    if (!hasEdits(edits)) return;
    applyEdits(NO_EDITS);
  }

  function scan() {
    clearPreview();
    setExported(false);
    void action.run("预览文件变化", async () => {
      const result = isDesktop ? await api.preview(indexPath, version.trim(), mode) : DEMO_MANIFEST;
      setManifest(result);
      setSelected(new Set([...result.writes.map(({ path }) => path), ...result.deletes]));
    });
  }

  function refreshOutput() {
    void action.run("计算实际输出", async () => {
      setComputed(true);
      try {
        const result = isDesktop
          ? await api.previewSelected(indexPath, version.trim(), mode, selectedPaths, pathEdits)
          : demoSelect(DEMO_MANIFEST, selectedPaths, pathEdits);
        setOutput({ key: requestKey, manifest: result, error: "" });
      } catch (error) {
        setOutput({ key: requestKey, manifest: null, error: String(error) });
      }
    });
  }

  function exportPatch() {
    if (!manifest || !selected.size || manifest.from_version !== baselineVersion || problems.size) return;
    const { from_version, to_version } = manifest;
    void action.run("导出补丁", async () => {
      const result = outputDirectory
        ? await api.exportPatchToDirectory(indexPath, to_version, mode, outputDirectory, selectedPaths, pathEdits)
        : await (async () => {
          const path = await api.pickExport(`patch-${from_version}-${to_version}.zip`);
          if (!path) return null;
          return { path, manifest: await api.exportPatch(indexPath, to_version, mode, path, selectedPaths, pathEdits) };
        })();
      if (!result) return;
      clearPreview();
      setExported(true);
      onExported?.();
      try {
        onOpen({ ...await api.load(indexPath), indexPath });
      } catch (error) {
        onOpen(null);
        setMessage({ text: `补丁已导出，重新读取索引失败：${String(error)}`, error: true });
        return;
      }
      setMessage({ text: `已导出 ${result.manifest.from_version} → ${result.manifest.to_version}：${result.path}` });
    });
  }

  const counts = useMemo(() => ({
    writes: entries.filter((entry) => entry.kind === "write").length,
    deletes: entries.filter((entry) => entry.kind === "delete").length,
    chosen: entries.filter((entry) => selected.has(entry.from)).length,
    total: entries.length,
    moved: entries.filter((entry) => entry.moved).length,
    folders: edits.folders.length,
  }), [entries, selected, edits]);

  return {
    version,
    mode,
    manifest,
    staleBaseline: !!manifest && manifest.from_version !== baselineVersion,
    entries,
    problems,
    selected,
    edits,
    canUndo: history.length > 0,
    canResetAll: hasEdits(edits),
    output: {
      manifest: outputState?.manifest ?? null,
      error: outputState?.error ?? "",
      stale: manifest !== null && outputState === null,
      computed,
    },
    exported,
    counts,
    setVersion: (value) => { setVersionState(value); clearPreview(); },
    setMode: (next) => { setModeState(next); clearPreview(); },
    scan,
    refreshOutput,
    toggle,
    applyEdits,
    undo,
    resetAll,
    exportPatch,
  };
}
