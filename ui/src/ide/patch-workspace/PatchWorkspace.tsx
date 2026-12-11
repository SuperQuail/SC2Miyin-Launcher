import { useEffect, useRef, useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import arrowLeftIcon from "@jetbrains/icons/arrow-left";

import { api as launcher } from "../../api/bridge";
import { closeWindow, isDesktop } from "../api";
import type { PatchSettings } from "../lib/settings";
import { startWindowDrag, WindowControls } from "../workbench/parts/Toolbar";
import { AggregatePanel } from "./AggregatePanel";
import { BaselinePanel } from "./BaselinePanel";
import { DEMO_WORKSPACE } from "./demo";
import { FinalTree } from "./FinalTree";
import { ExportCard, OutputCard, ProblemsCard } from "./Inspector";
import { PreviewBar } from "./PreviewBar";
import { patchWorkspaceApi, type OpenWorkspace } from "./api";
import { Splitter } from "./Splitter";
import { StepBar } from "./StepBar";
import { deriveSteps, exportBlockReason, type StepId } from "./steps";
import { useAction } from "./useAction";
import { usePatchFlow } from "./usePatchFlow";
import { EmptyState, Loading } from "./widgets";

type PatchWorkspaceProps = {
  projectId: string;
  initial: PatchSettings;
  onIndexPath: (id: string, path: string) => void;
  onOutputDirectory: (id: string, path: string) => void;
  onDraft: (id: string, draft: PatchSettings["draft"], version: string) => void;
  onProjects: () => void;
};

const LEFT_WIDTH = 360;
const RIGHT_WIDTH = 380;

export function PatchWorkspace({ projectId, initial, onIndexPath, onOutputDirectory, onDraft, onProjects }: PatchWorkspaceProps) {
  const [current, setCurrent] = useState<OpenWorkspace | null>(() => (isDesktop ? null : DEMO_WORKSPACE));
  const [scanRevision, setScanRevision] = useState(0);
  const [leftWidth, setLeftWidth] = useState(LEFT_WIDTH);
  const [rightWidth, setRightWidth] = useState(RIGHT_WIDTH);
  const { outputDirectory } = initial;
  const [maximized, setMaximized] = useState(false);
  const [restoring, setRestoring] = useState(() => isDesktop && !!initial.indexPath);
  const initialIndexPath = useRef(initial.indexPath);
  const action = useAction();
  const { setMessage } = action;
  const busy = restoring || action.busy !== null;

  const flow = usePatchFlow({
    current,
    action,
    outputDirectory,
    onExported: () => setScanRevision((revision) => revision + 1),
    onOpen: (workspace) => {
      setCurrent(workspace);
      onIndexPath(projectId, workspace?.indexPath ?? "");
    },
  });

  const stepInput = {
    hasBaseline: !!current,
    hasPreview: !!flow.manifest && !flow.staleBaseline,
    staleBaseline: flow.staleBaseline,
    problemCount: flow.problems.size,
    selectedCount: flow.counts.chosen,
    exported: flow.exported,
  };
  const steps = deriveSteps(stepInput);
  const blockReason = exportBlockReason({ ...stepInput, desktop: isDesktop });

  useEffect(() => {
    const indexPath = initialIndexPath.current;
    if (!isDesktop || !indexPath) return;
    let mounted = true;
    void patchWorkspaceApi.load(indexPath).then(
      (summary) => { if (mounted) setCurrent({ ...summary, indexPath }); },
      (error) => {
        if (mounted) setMessage({ text: `无法重新打开基线索引 ${indexPath}：${String(error)}`, error: true });
      },
    ).finally(() => { if (mounted) setRestoring(false); });
    return () => { mounted = false; };
  }, [setMessage]);

  function open(workspace: OpenWorkspace | null) {
    setCurrent(workspace);
    onIndexPath(projectId, workspace?.indexPath ?? "");
  }

  function jump(id: StepId) {
    const panel = document.getElementById(`pw-step-${id}`);
    if (!panel) return;
    panel.scrollIntoView({ block: "nearest" });
    panel.querySelector<HTMLElement>("button:not([disabled]), input:not([disabled]), [tabindex='0']")?.focus();
  }

  function chooseOutputDirectory() {
    void action.run("选择输出目录", async () => {
      const path = await patchWorkspaceApi.pickOutputDirectory(outputDirectory || null);
      if (path) {
        onOutputDirectory(projectId, path);
        setScanRevision((revision) => revision + 1);
      }
    });
  }

  useEffect(() => {
    if (!isDesktop) return;
    const sync = () => void launcher.windowIsMaximized().then(setMaximized).catch(() => {});
    sync();
    addEventListener("resize", sync);
    return () => removeEventListener("resize", sync);
  }, []);

  useEffect(() => {
    if (!busy) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = "";
    };
    addEventListener("beforeunload", warn);
    return () => removeEventListener("beforeunload", warn);
  }, [busy]);

  return (
    <div className="ide patch-workspace" onContextMenu={(event) => event.preventDefault()}>
      <header className="tb" data-tauri-drag-region onMouseDown={startWindowDrag}>
        <Button icon={arrowLeftIcon} disabled={busy} onClick={() => (location.hash = "")}>返回工作台</Button>
        <Button disabled={busy} onClick={onProjects}>项目管理</Button>
        <h1>补丁工作区</h1>
        <span className="tspacer" />
        <WindowControls
          maximized={maximized}
          onMinimize={() => { if (isDesktop) void launcher.windowMinimize(); }}
          onToggleMaximize={() => { if (isDesktop) void launcher.windowToggleMaximize().then(setMaximized).catch(() => {}); }}
          onClose={() => void closeWindow()}
          closeDisabled={busy}
        />
      </header>

      <StepBar steps={steps} onJump={jump} />

      {restoring ? (
        <div className="pw-restoring"><Loading label="正在重新打开基线索引…" /></div>
      ) : (
        <div className="pw-body">
          <aside className="pw-col pw-col--context" style={{ width: leftWidth }} aria-label="基线与源目录">
            <BaselinePanel current={current} onOpen={open} action={action} initial={initial}
              onDraft={(draft, version) => onDraft(projectId, draft, version)} />
          </aside>

          <Splitter label="调整左栏宽度" value={leftWidth} min={280} max={520} fallback={LEFT_WIDTH} onChange={setLeftWidth} />

          <main className="pw-col pw-col--work" aria-label="预览与最终包内路径">
            <PreviewBar flow={flow} action={action} hasBaseline={!!current} />
            <div className="pw-pane-wrap" id="pw-step-paths">
              {flow.manifest ? (
                <FinalTree entries={flow.entries} edits={flow.edits} problems={flow.problems} selected={flow.selected}
                  disabled={action.busy !== null} canUndo={flow.canUndo} canResetAll={flow.canResetAll}
                  onToggle={flow.toggle} onEdits={flow.applyEdits} onUndo={flow.undo} onResetAll={flow.resetAll} />
              ) : (
                <div className="pw-pane">
                  <div className="pw-pane__bar">
                    <span className="pw-pane__title">最终包内路径</span>
                  </div>
                  <div className="pw-pane__body pw-pane__body--center">
                    <EmptyState
                      title={current ? "尚未预览文件变化" : "尚未打开基线索引"}
                      hint={current
                        ? "填写目标版本并执行预览后，此处列出将要写入与删除的包内路径，可在此勾选导出范围并调整路径。"
                        : "新建基线或打开已有索引后，方可预览增量补丁。"}
                      action={
                        <Button onClick={() => jump(current ? "preview" : "baseline")}>
                          {current ? "前往填写目标版本" : "前往建立基线"}
                        </Button>
                      }
                    />
                  </div>
                </div>
              )}
            </div>
          </main>

          <Splitter label="调整右栏宽度" value={rightWidth} min={300} max={520} fallback={RIGHT_WIDTH} direction={-1}
            onChange={setRightWidth} />

          <aside className="pw-col pw-col--inspect" style={{ width: rightWidth }} aria-label="检查器">
            <OutputCard flow={flow} action={action} />
            <ProblemsCard flow={flow} />
            <ExportCard flow={flow} action={action} outputDirectory={outputDirectory} blockReason={blockReason}
              onPickOutput={chooseOutputDirectory} onClearOutput={() => onOutputDirectory(projectId, "")} />
            <AggregatePanel action={action} outputDirectory={outputDirectory} scanRevision={scanRevision} />
          </aside>
        </div>
      )}

      <div className="status patch-workspace__status" role={action.message?.error ? "alert" : "status"}>
        {restoring ? "正在重新打开基线索引…" : action.busy ? `正在${action.busy}…` :
          action.message?.text ?? (!isDesktop ? "浏览器预览 · 文件操作仅在桌面版可用" : "就绪")}
      </div>
    </div>
  );
}
