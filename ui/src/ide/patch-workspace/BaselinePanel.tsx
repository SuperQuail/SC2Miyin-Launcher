import { useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import Input from "@jetbrains/ring-ui-built/components/input/input";

import { isDesktop } from "../api";
import { patchWorkspaceApi as api, type OpenWorkspace, type PrefixRemap, type WorkspaceSpec } from "./api";
import { IgnoreRules } from "./IgnoreRules";
import { RemapPicker } from "./RemapPicker";
import { TrackedTree } from "./TrackedTree";
import { Card, EmptyState } from "./widgets";
import type { WorkspaceAction } from "./useAction";

const EMPTY_SPEC: WorkspaceSpec = { mod_name: "", source_root: "", selections: [], remaps: [] };

/**
 * 左栏上下文：基线索引、跟踪范围、忽略规则与路径映射。
 * 索引打开后这些内容只读 —— 改了就得重新建基线。
 */
export function BaselinePanel({ current, onOpen, action, initial, onDraft }: {
  initial?: { draft: WorkspaceSpec; version: string };
  onDraft?: (draft: WorkspaceSpec, version: string) => void;
  current: OpenWorkspace | null;
  onOpen: (workspace: OpenWorkspace | null) => void;
  action: WorkspaceAction;
}) {
  const [draft, updateDraft] = useState(initial?.draft ?? EMPTY_SPEC);
  const [version, updateVersion] = useState(initial?.version ?? "");
  const [treeRevision, setTreeRevision] = useState(0);
  const busy = action.busy !== null;
  const unavailable = busy || !isDesktop;
  const spec = current?.workspace ?? draft;

  function setDraft(next: WorkspaceSpec) {
    updateDraft(next);
    onDraft?.(next, version);
  }
  function setVersion(next: string) {
    updateVersion(next);
    onDraft?.(draft, next);
  }

  function chooseSource() {
    void action.run("选择源目录", async () => {
      const source_root = await api.pickSource(null, true);
      if (source_root && source_root !== draft.source_root) {
        setDraft({ ...draft, source_root, selections: [], remaps: [] });
      }
    });
  }

  function track(directory: boolean) {
    void action.run("选择跟踪路径", async () => {
      const path = await api.pickSource(draft.source_root, directory);
      if (path === null || draft.selections.some((item) => item.path === path)) return;
      setDraft({ ...draft, selections: [...draft.selections, { path, is_dir: directory }] });
    });
  }

  function addRemap(remap: PrefixRemap) {
    setDraft({ ...draft, remaps: [...draft.remaps, remap] });
  }

  function openIndex(create: boolean) {
    void action.run(create ? "创建基线索引" : "打开基线索引", async () => {
      const indexPath = await api.pickIndex(create);
      if (!indexPath) return;
      const summary = create
        ? await api.initialize(indexPath, draft, version.trim())
        : await api.load(indexPath);
      onOpen({ ...summary, indexPath });
    });
  }

  const missing: string[] = [];
  if (!draft.mod_name.trim()) missing.push("模组名称");
  if (!version.trim()) missing.push("基线版本");
  if (!draft.source_root) missing.push("源目录");
  if (!draft.selections.length) missing.push("跟踪范围");

  return (
    <>
      {!isDesktop && (
        <Card title="浏览器预览模式" tone="muted">
          <p className="pw-hint">
            当前没有桌面外壳，文件操作不可用；源目录树、忽略规则与路径映射需在桌面版中编辑。
            右侧流程使用演示数据展示。
          </p>
        </Card>
      )}

      <Card
        title="基线索引"
        id="pw-step-baseline"
        actions={current ? (
          <>
            <Button disabled={unavailable} onClick={() => openIndex(false)}>打开其他索引…</Button>
            <Button disabled={busy} onClick={() => onOpen(null)}>关闭索引</Button>
          </>
        ) : undefined}
      >
        {current ? (
          <dl className="pw-facts">
            <dt>模组名称</dt><dd>{spec.mod_name}</dd>
            <dt>基线版本</dt><dd>{current.version} · {current.file_count} 个文件</dd>
            <dt>源目录</dt><dd>{spec.source_root}</dd>
            <dt>索引文件</dt><dd>{current.indexPath}</dd>
          </dl>
        ) : (
          <>
            <div className="pw-field">
              <label htmlFor="pw-mod-name">模组名称</label>
              <Input id="pw-mod-name" aria-label="模组名称" placeholder="例如：演示模组" value={draft.mod_name} disabled={busy}
                onChange={(event) => setDraft({ ...draft, mod_name: event.target.value })} />
            </div>
            <div className="pw-field">
              <label htmlFor="pw-base-version">基线版本</label>
              <Input id="pw-base-version" aria-label="基线版本" placeholder="例如：1.0.0" value={version} disabled={busy}
                onChange={(event) => setVersion(event.target.value)} />
            </div>
            <div className="pw-field">
              <label htmlFor="pw-source-root">源目录</label>
              <div className="pw-inline">
                <span className="pw-path" title={draft.source_root}>{draft.source_root || "尚未选择源目录"}</span>
                <Button id="pw-source-root" disabled={unavailable} onClick={chooseSource}>选择源目录…</Button>
              </div>
            </div>
            <div className="pw-actions">
              <Button primary disabled={unavailable || missing.length > 0} onClick={() => openIndex(true)}>新建基线索引…</Button>
              <Button disabled={unavailable} onClick={() => openIndex(false)}>打开已有索引…</Button>
            </div>
            <p className="pw-hint">
              {missing.length > 0
                ? `新建基线前需补全：${missing.join("、")}。`
                : "新建基线索引会记录当前源目录的文件指纹，作为后续增量补丁的比对起点。"}
            </p>
          </>
        )}
      </Card>

      <Card
        title="跟踪范围"
        actions={!current && isDesktop ? (
          <>
            <Button disabled={unavailable || !draft.source_root} onClick={() => track(false)}>添加文件…</Button>
            <Button disabled={unavailable || !draft.source_root} onClick={() => track(true)}>添加目录…</Button>
            <Button disabled={unavailable || !draft.source_root || draft.selections.some(({ path }) => path === "")}
              onClick={() => setDraft({ ...draft, selections: [{ path: "", is_dir: true }] })}>整个源目录</Button>
          </>
        ) : undefined}
      >
        {current && (
          <p className="pw-hint">基线索引已建立，跟踪范围为只读；如需调整，请关闭索引后重新创建基线。</p>
        )}
        {!isDesktop && !current && (
          <p className="pw-hint">选择源目录后，可在此勾选需要纳入基线的文件与目录。</p>
        )}
        {isDesktop && !spec.source_root && (
          <EmptyState title="尚未选择源目录" hint="选择源目录后，此处会显示可勾选的文件树。" />
        )}
        {isDesktop && spec.source_root && (
          <TrackedTree key={`${spec.source_root}:${treeRevision}`} root={spec.source_root} paths={spec.selections}
            disabled={busy || !!current}
            onChange={(selections) => setDraft({ ...draft, selections })} />
        )}
        {spec.selections.length > 0 ? (
          <ul className="pw-list" aria-label="已选跟踪项">
            {spec.selections.map(({ path, is_dir }) => (
              <li key={path}>
                <span className="pw-path" title={path}>{path ? `${path}${is_dir ? "/" : ""}` : "整个源目录"}</span>
                {!current && (
                  <Button disabled={busy} aria-label={`移除跟踪项 ${path || "整个源目录"}`}
                    onClick={() => setDraft({ ...draft, selections: draft.selections.filter((item) => item.path !== path) })}>移除</Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="pw-hint">尚未选择跟踪项。至少需要一项，基线才能建立。</p>
        )}
      </Card>

      {isDesktop && spec.source_root && (
        <IgnoreRules key={spec.source_root} root={spec.source_root} action={action}
          onSaved={() => setTreeRevision((revision) => revision + 1)} />
      )}

      <Card title="路径映射">
        {spec.remaps.length > 0 ? (
          <ul className="pw-list" aria-label="已添加的路径映射">
            {spec.remaps.map(({ from, to }) => (
              <li key={from}>
                <span className="pw-path">{from || "源根目录"} → {to || "包根目录"}</span>
                {!current && (
                  <Button disabled={busy} aria-label={`移除映射 ${from || "源根目录"}`}
                    onClick={() => setDraft({ ...draft, remaps: draft.remaps.filter((item) => item.from !== from) })}>移除</Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="pw-hint">
            {current
              ? "本次基线未设置路径映射，源路径按原样进入包内。"
              : "未设置路径映射时，源路径按原样进入包内。"}
          </p>
        )}
        {!current && isDesktop && spec.source_root && (
          <RemapPicker root={spec.source_root} remaps={draft.remaps} disabled={busy} onAdd={addRemap} />
        )}
        {!current && isDesktop && !spec.source_root && (
          <p className="pw-hint">选择源目录后，可在此把源目录前缀映射到包内落点。</p>
        )}
      </Card>
    </>
  );
}
