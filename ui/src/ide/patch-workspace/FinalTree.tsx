import { useMemo, useState, type KeyboardEvent } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import Checkbox from "@jetbrains/ring-ui-built/components/checkbox/checkbox";
import Input from "@jetbrains/ring-ui-built/components/input/input";
import addIcon from "@jetbrains/icons/add";
import caretDownIcon from "@jetbrains/icons/caret-down";
import caretRightIcon from "@jetbrains/icons/caret-right";
import moveIcon from "@jetbrains/icons/move";
import pencilIcon from "@jetbrains/icons/pencil";
import undoIcon from "@jetbrains/icons/undo";

import {
  buildFinalTree, createFolder, moveNode, renameNode, resetNode,
  type FinalEntry, type FinalNode, type PathEdits, type ProblemKind,
} from "./pathEdits";
import { EmptyState, focusedRowPath, moveRowFocus, StatusTag } from "./widgets";

const PROBLEM_TEXT: Record<ProblemKind, string> = {
  invalid: "名称无效",
  duplicate: "路径重复",
  conflict: "路径冲突",
};

const parentOf = (path: string) => {
  const cut = path.lastIndexOf("/");
  return cut < 0 ? "" : path.slice(0, cut);
};

const join = (parent: string, name: string) => (parent ? `${parent}/${name}` : name);

const hasCreated = (node: FinalNode): boolean => node.created || node.children.some(hasCreated);

function findNode(tree: FinalNode, path: string): FinalNode | null {
  let node: FinalNode | null = tree;
  for (const name of path.split("/").filter(Boolean)) {
    node = node?.children.find((child) => child.name === name) ?? null;
  }
  return node;
}

export type FinalTreeProps = {
  entries: FinalEntry[];
  edits: PathEdits;
  problems: Map<string, ProblemKind>;
  selected: ReadonlySet<string>;
  disabled: boolean;
  canUndo: boolean;
  canResetAll: boolean;
  onToggle: (paths: string[], checked: boolean) => void;
  onEdits: (next: PathEdits) => void;
  onUndo: () => void;
  onResetAll: () => void;
};

/**
 * 最终包内路径树：勾选导出范围，就地改名 / 新建文件夹 / 从树里挑目标文件夹移动。
 * 删除项固定在原路径，不参与任何调整。
 */
export function FinalTree({
  entries, edits, problems, selected, disabled, canUndo, canResetAll, onToggle, onEdits, onUndo, onResetAll,
}: FinalTreeProps) {
  const tree = useMemo(() => buildFinalTree(entries, edits), [entries, edits]);
  const [focus, setFocus] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [renaming, setRenaming] = useState<string | null>(null);
  const [creating, setCreating] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [picking, setPicking] = useState(false);
  const [problem, setProblem] = useState("");

  const focused = useMemo(() => (focus === null ? null : findNode(tree, focus)), [tree, focus]);
  // 根节点与纯删除节点不可调整；新建的空文件夹可以改名或移动。
  const movable = !!focused && focused.path !== "" &&
    (focused.entries.some((entry) => entry.kind === "write") || hasCreated(focused));
  const canReset = !!focused && focused.path !== "" && resetNode(edits, entries, focused.path) !== null;
  const total = tree.entries.length;
  const chosen = tree.entries.filter((entry) => selected.has(entry.from)).length;

  function apply(next: PathEdits | null, failure: string) {
    if (!next) {
      setProblem(failure);
      return false;
    }
    setProblem("");
    onEdits(next);
    return true;
  }

  function startRename(path = focus) {
    const node = path === null ? null : findNode(tree, path);
    if (!node || node.path === "" || disabled) return;
    if (!node.entries.some((entry) => entry.kind === "write") && !hasCreated(node)) return;
    setPicking(false);
    setCreating(null);
    setDraft(node.name);
    setRenaming(node.path);
    setFocus(node.path);
  }

  function commitRename() {
    if (renaming === null) return;
    const name = draft.trim();
    const next = renameNode(edits, entries, renaming, name);
    if (apply(next, "名称不可用：不能为空、不能含路径分隔符或保留字。")) setFocus(join(parentOf(renaming), name));
    setRenaming(null);
  }

  function startCreate() {
    const parent = focused ? (focused.folder ? focused.path : parentOf(focused.path)) : "";
    setPicking(false);
    setRenaming(null);
    setDraft("");
    setCreating(parent);
    setCollapsed((previous) => {
      if (!parent || !previous.has(parent)) return previous;
      const next = new Set(previous);
      next.delete(parent);
      return next;
    });
  }

  function commitCreate() {
    if (creating === null) return;
    const name = draft.trim();
    const next = createFolder(edits, entries, creating, name);
    if (apply(next, "文件夹名称不可用：不能为空、不能与已有条目重名。")) setFocus(join(creating, name));
    setCreating(null);
  }

  function pick(targetFolder: string) {
    if (focus === null) return;
    const name = focus.slice(focus.lastIndexOf("/") + 1);
    if (apply(moveNode(edits, entries, focus, targetFolder), "目标文件夹不能位于所选节点内部。")) {
      setFocus(join(targetFolder, name));
      setPicking(false);
    }
  }

  function reset() {
    if (focused) apply(resetNode(edits, entries, focused.path), "所选节点没有可还原的调整。");
  }

  function toggleCollapse(path: string, open: boolean) {
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (open) next.delete(path); else next.add(path);
      return next;
    });
  }

  function canMoveInto(target: string) {
    return focus !== null && target !== focus && !target.startsWith(`${focus}/`);
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const container = event.currentTarget;
    if (moveRowFocus(container, event)) {
      event.preventDefault();
      return;
    }
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      const path = focusedRowPath(container);
      const node = path === null ? null : findNode(tree, path);
      if (node?.folder) {
        toggleCollapse(node.path, event.key === "ArrowRight");
        event.preventDefault();
      }
      return;
    }
    if (event.key === "F2" && renaming === null && creating === null) {
      startRename(focusedRowPath(container) ?? focus);
      event.preventDefault();
      return;
    }
    if (event.key === "Escape") {
      setPicking(false);
      setRenaming(null);
      setCreating(null);
      setProblem("");
    }
  }

  const editor = (label: string, commit: () => void, cancel: () => void) => (
    <span className="pw-editor">
      <Input aria-label={label} autoFocus value={draft} disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit();
          if (event.key === "Escape") cancel();
        }} />
      <Button disabled={disabled} onClick={commit}>确定</Button>
      <Button disabled={disabled} onClick={cancel}>取消</Button>
    </span>
  );

  const row = (node: FinalNode, depth: number) => {
    const open = !collapsed.has(node.path);
    const picked = node.entries.filter((entry) => selected.has(entry.from)).length;
    const kind = problems.get(node.path);
    const entry = node.entry;
    return (
      <li key={node.path}>
        <div
          className={"pw-node" + (focus === node.path ? " is-active" : "") + (kind ? " is-problem" : "")}
          style={{ paddingLeft: 6 + depth * 16 }}
        >
          {node.folder ? (
            <Button className="pw-caret" icon={open ? caretDownIcon : caretRightIcon}
              aria-label={`${open ? "折叠" : "展开"} ${node.name}`} aria-expanded={open}
              onClick={() => toggleCollapse(node.path, !open)} />
          ) : <span className="pw-caret pw-caret--leaf" />}
          <Checkbox containerClassName="pw-check"
            checked={node.entries.length > 0 && picked === node.entries.length}
            indeterminate={picked > 0 && picked < node.entries.length}
            disabled={disabled || node.entries.length === 0}
            aria-label={`导出 ${node.path}`}
            onChange={(event) => onToggle(node.entries.map((item) => item.from), event.target.checked)} />
          {renaming === node.path
            ? editor(`重命名 ${node.path}`, commitRename, () => setRenaming(null))
            : (
              <Button className="pw-node__name pw-node__name--btn" title={node.path}
                data-row-name data-row-path={node.path}
                onClick={() => { setFocus(node.path); setProblem(""); }}>
                {node.name}{node.folder ? "/" : ""}
              </Button>
            )}
          {entry?.kind === "write" && <StatusTag>写入</StatusTag>}
          {entry?.kind === "delete" && <StatusTag tone="error">删除</StatusTag>}
          {entry?.moved && <StatusTag tone="main">已调整</StatusTag>}
          {node.created && <StatusTag>新建</StatusTag>}
          {kind && <StatusTag tone="error">{PROBLEM_TEXT[kind]}</StatusTag>}
          {entry?.moved && <span className="pw-node__origin" title={entry.from}>原 {entry.from}</span>}
          {picking && node.folder && (
            <Button className="pw-node__pick" aria-label={`移动到 ${node.path}`} disabled={disabled || !canMoveInto(node.path)}
              onClick={() => pick(node.path)}>移到这里</Button>
          )}
        </div>
        {node.folder && open && (
          <ul className="pw-nodes">
            {creating === node.path && (
              <li>
                <div className="pw-node" style={{ paddingLeft: 6 + (depth + 1) * 16 }}>
                  <span className="pw-caret pw-caret--leaf" />
                  {editor("新建文件夹名称", commitCreate, () => setCreating(null))}
                </div>
              </li>
            )}
            {node.children.map((child) => row(child, depth + 1))}
          </ul>
        )}
      </li>
    );
  };

  const empty = tree.children.length === 0 && creating === null;

  return (
    <div className="pw-pane">
      <div className="pw-pane__bar">
        <span className="pw-pane__title">最终包内路径</span>
        <span className="pw-pane__count">已选 {chosen} / {total}</span>
        <span className="pw-spacer" />
        {picking ? (
          <Button disabled={disabled} onClick={() => setPicking(false)}>取消选择</Button>
        ) : (
          <>
            <Button short icon={moveIcon} title="移动到…" aria-label="移动到…" disabled={disabled || !movable}
              onClick={() => { setPicking(true); setProblem(""); }} />
            <Button short icon={pencilIcon} title="重命名" aria-label="重命名" disabled={disabled || !movable}
              onClick={() => startRename()} />
            <Button short icon={addIcon} title="新建文件夹" aria-label="新建文件夹" disabled={disabled} onClick={startCreate} />
            <Button disabled={disabled || !canReset} onClick={reset}>还原</Button>
            <Button short icon={undoIcon} title="撤销上一步调整" aria-label="撤销" disabled={disabled || !canUndo} onClick={onUndo} />
            <Button disabled={disabled || !canResetAll} onClick={onResetAll}>全部还原</Button>
          </>
        )}
      </div>
      {picking && (
        <p className="pw-pane__note">
          正在为「{focus}」选择目标文件夹：点击树中的「移到这里」，或选择包根目录。
        </p>
      )}
      {problem && <p role="alert" className="pw-pane__note pw-problem-text">{problem}</p>}
      <div className={`pw-pane__body${empty ? " pw-pane__body--center" : ""}`} role="region" aria-label="最终包内路径树"
        tabIndex={0} onKeyDown={onKeyDown}>
        {empty ? (
          <EmptyState
            title="本次预览没有文件变化"
            hint="基线与目标版本之间没有差异。确认目标版本后重新预览，或返回上一步调整扫描模式。"
          />
        ) : (
          <ul className="pw-nodes">
            <li>
              <div className={"pw-node" + (focus === "" ? " is-active" : "")}>
                <span className="pw-caret pw-caret--leaf" />
                <Checkbox containerClassName="pw-check" checked={total > 0 && chosen === total}
                  indeterminate={chosen > 0 && chosen < total} disabled={disabled || total === 0} aria-label="导出全部变更"
                  onChange={(event) => onToggle(tree.entries.map((entry) => entry.from), event.target.checked)} />
                <Button className="pw-node__name pw-node__name--btn" data-row-name data-row-path=""
                  onClick={() => { setFocus(""); setProblem(""); }}>包根目录</Button>
                {picking && (
                  <Button className="pw-node__pick" aria-label="移动到包根目录" disabled={disabled}
                    onClick={() => pick("")}>移到这里</Button>
                )}
              </div>
            </li>
            {creating === "" && (
              <li>
                <div className="pw-node" style={{ paddingLeft: 22 }}>
                  <span className="pw-caret pw-caret--leaf" />
                  {editor("新建文件夹名称", commitCreate, () => setCreating(null))}
                </div>
              </li>
            )}
            {tree.children.map((node) => row(node, 1))}
          </ul>
        )}
      </div>
    </div>
  );
}
