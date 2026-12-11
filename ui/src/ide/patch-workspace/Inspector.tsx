import Button from "@jetbrains/ring-ui-built/components/button/button";
import updateIcon from "@jetbrains/icons/update";

import { formatBytes } from "../lib/format";
import type { ProblemKind } from "./pathEdits";
import type { PatchFlow } from "./usePatchFlow";
import { Card, EmptyState, ErrorState, StatusTag } from "./widgets";
import type { WorkspaceAction } from "./useAction";

const PROBLEM_TEXT: Record<ProblemKind, string> = {
  invalid: "名称无效",
  duplicate: "路径重复",
  conflict: "路径冲突",
};

/** 检查器第一块：按当前勾选与路径调整重算出的、补丁里真正会出现的写入与删除。 */
export function OutputCard({ flow, action }: { flow: PatchFlow; action: WorkspaceAction }) {
  const busy = action.busy !== null;
  const { output, manifest } = flow;
  const available = !!manifest && !flow.staleBaseline;

  const refresh = (
    <Button icon={updateIcon} disabled={busy || !available} loader={action.busy === "计算实际输出"} onClick={flow.refreshOutput}>
      {output.computed ? "重新计算" : "计算实际输出"}
    </Button>
  );

  return (
    <Card
      title="实际输出"
      actions={manifest && output.computed ? refresh : undefined}
      tone={output.error ? "problem" : undefined}
    >
      {!manifest && (
        <EmptyState title="尚未预览文件变化" hint="完成预览后，可在此按当前勾选与路径调整重算补丁的实际内容。" />
      )}
      {manifest && !output.computed && (
        <EmptyState
          title="尚未计算实际输出"
          hint="勾选范围或路径调整变化后，需重新计算以确认补丁中真正写入与删除的内容。"
          action={refresh}
        />
      )}
      {manifest && output.computed && output.error && (
        <ErrorState label="无法计算实际输出" detail={output.error} action={refresh} />
      )}
      {manifest && output.computed && !output.error && output.manifest && (
        <>
          {output.stale && (
            <p className="pw-note pw-note--warning">
              <StatusTag tone="warning">待刷新</StatusTag>
              勾选范围或路径调整已变化，以下内容已过期。
            </p>
          )}
          <p className="pw-hint">
            {output.manifest.from_version} → {output.manifest.to_version} · 写入 {output.manifest.writes.length} · 删除 {output.manifest.deletes.length}
          </p>
          <ul className="pw-list" aria-label="实际输出条目">
            {output.manifest.writes.map(({ path, size }) => (
              <li key={`write:${path}`}>
                <StatusTag>写入</StatusTag>
                <span className="pw-path" title={path}>{path}</span>
                <span className="pw-muted">{formatBytes(size)}</span>
              </li>
            ))}
            {output.manifest.deletes.map((path) => (
              <li key={`delete:${path}`}>
                <StatusTag tone="error">删除</StatusTag>
                <span className="pw-path" title={path}>{path}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      {manifest && output.computed && !output.error && !output.manifest && output.stale && (
        <div className="pw-note pw-note--warning">
          <p><StatusTag tone="warning">待刷新</StatusTag> 勾选范围或路径调整已变化。</p>
          {refresh}
        </div>
      )}
      {manifest && output.computed && !output.error && !output.manifest && !output.stale && (
        <EmptyState title="实际输出为空" hint="当前勾选与路径调整下没有可导出的变更。" />
      )}
    </Card>
  );
}

/** 检查器第二块：最终路径的校验结果，冲突逐条列出。 */
export function ProblemsCard({ flow }: { flow: PatchFlow }) {
  const items = [...flow.problems.entries()];
  if (!flow.manifest) {
    return (
      <Card title="冲突与校验">
        <p className="pw-hint">预览后在此显示最终包内路径的校验结果。</p>
      </Card>
    );
  }
  return (
    <Card title="冲突与校验" tone={items.length ? "problem" : undefined}>
      {items.length === 0 ? (
        <p className="pw-hint">未发现路径冲突，最终路径可以直接导出。</p>
      ) : (
        <>
          <p role="alert" className="pw-problem-text">
            最终路径存在 {items.length} 处冲突，需消除后方可导出。
          </p>
          <ul className="pw-list" aria-label="路径冲突">
            {items.map(([path, kind]) => (
              <li key={path}>
                <StatusTag tone="error">{PROBLEM_TEXT[kind]}</StatusTag>
                <span className="pw-path" title={path}>{path || "包根目录"}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

/** 检查器第三块：导出摘要、输出目录与导出动作。 */
export function ExportCard({ flow, action, outputDirectory, blockReason, onPickOutput, onClearOutput }: {
  flow: PatchFlow;
  action: WorkspaceAction;
  outputDirectory: string;
  blockReason: string;
  onPickOutput: () => void;
  onClearOutput: () => void;
}) {
  const busy = action.busy !== null;
  const { manifest, counts } = flow;
  return (
    <Card
      title="导出"
      id="pw-step-export"
      actions={
        <Button primary disabled={busy || !!blockReason} loader={action.busy === "导出补丁"} onClick={flow.exportPatch}>
          导出补丁…
        </Button>
      }
    >
      <dl className="pw-facts">
        <dt>版本</dt>
        <dd>{manifest ? `${manifest.from_version} → ${manifest.to_version}` : "尚未预览"}</dd>
        <dt>写入</dt>
        <dd>{manifest ? `${counts.chosen} / ${counts.total} 项已勾选` : "—"}</dd>
        <dt>路径调整</dt>
        <dd>{manifest ? `${counts.moved} 项移动或改名 · ${counts.folders} 个新建文件夹` : "—"}</dd>
      </dl>
      <div className="pw-field">
        <span className="pw-label">输出目录</span>
        <div className="pw-inline">
          <span className="pw-path" title={outputDirectory}>{outputDirectory || "尚未设置"}</span>
          <Button disabled={busy} onClick={onPickOutput}>{outputDirectory ? "更改…" : "选择…"}</Button>
          {outputDirectory && <Button disabled={busy} onClick={onClearOutput}>清除</Button>}
        </div>
        <p className="pw-hint">
          设置输出目录后，补丁写入该目录并自动进入下方聚合资产源；未设置时在导出时另选 ZIP 路径。
        </p>
      </div>
      {blockReason && <p className="pw-note pw-note--warning">{blockReason}</p>}
    </Card>
  );
}
