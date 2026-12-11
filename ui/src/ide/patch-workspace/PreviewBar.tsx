import Button from "@jetbrains/ring-ui-built/components/button/button";
import Checkbox from "@jetbrains/ring-ui-built/components/checkbox/checkbox";
import Input from "@jetbrains/ring-ui-built/components/input/input";

import type { PatchFlow } from "./usePatchFlow";
import { Card, StatusTag } from "./widgets";
import type { WorkspaceAction } from "./useAction";

/** 第二步：目标版本与扫描模式，执行预览并给出变更概览。 */
export function PreviewBar({ flow, action, hasBaseline }: {
  flow: PatchFlow;
  action: WorkspaceAction;
  hasBaseline: boolean;
}) {
  const busy = action.busy !== null;
  const { counts, manifest } = flow;
  const ready = hasBaseline && flow.version.trim().length > 0;

  return (
    <Card
      title="预览变更"
      id="pw-step-preview"
      actions={
        <Button primary={!manifest} disabled={busy || !ready} loader={action.busy === "预览文件变化"} onClick={flow.scan}>
          预览文件变化
        </Button>
      }
    >
      <div className="pw-form">
        <div className="pw-field">
          <label htmlFor="pw-target-version">目标版本</label>
          <Input id="pw-target-version" aria-label="目标版本" placeholder="例如：1.1.0" value={flow.version} disabled={busy}
            onChange={(event) => flow.setVersion(event.target.value)} />
        </div>
        <div className="pw-field pw-field--grow">
          <span className="pw-label">扫描模式</span>
          <Checkbox label="快速扫描" title="复用大小与修改时间均未变化的指纹" checked={flow.mode === "fast"} disabled={busy}
            onChange={(event) => flow.setMode(event.target.checked ? "fast" : "strict")} />
          <span className="pw-hint">快速扫描复用大小与修改时间均未变化的文件指纹；严格扫描逐个重新计算哈希。</span>
        </div>
      </div>
      {!hasBaseline && <p className="pw-hint">需先在左侧打开或新建基线索引。</p>}
      {hasBaseline && !flow.version.trim() && <p className="pw-hint">填写目标版本后即可预览文件变化。</p>}
      {flow.staleBaseline && (
        <p role="alert" className="pw-problem-text">基线索引已变更，请重新打开索引后再预览。</p>
      )}
      {manifest && (
        <div className="pw-stats" aria-label="变更概览">
          <StatusTag>写入 {counts.writes}</StatusTag>
          <StatusTag>删除 {counts.deletes}</StatusTag>
          <StatusTag>已选 {counts.chosen} / {counts.total}</StatusTag>
          <StatusTag>路径调整 {counts.moved}</StatusTag>
          <StatusTag>新建文件夹 {counts.folders}</StatusTag>
          <span className="pw-stats__version">{manifest.from_version} → {manifest.to_version}</span>
        </div>
      )}
    </Card>
  );
}
