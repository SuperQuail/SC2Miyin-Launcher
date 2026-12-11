import { useMemo, useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import Input from "@jetbrains/ring-ui-built/components/input/input";
import addIcon from "@jetbrains/icons/add";
import caretDownIcon from "@jetbrains/icons/caret-down";
import caretRightIcon from "@jetbrains/icons/caret-right";

import type { PrefixRemap } from "./api";
import { buildFinalTree, invalidSegment, type FinalNode } from "./pathEdits";
import { useSourceChildren } from "./useSourceChildren";
import { ErrorState, Loading, moveRowFocus } from "./widgets";

/** 路径映射：左边从源目录树挑前缀，右边从包内目录树挑落点，不手打路径。 */
export function RemapPicker({ root, remaps, disabled, onAdd }: {
  root: string;
  remaps: PrefixRemap[];
  disabled: boolean;
  onAdd: (remap: PrefixRemap) => void;
}) {
  const [source, setSource] = useState<string | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [created, setCreated] = useState<string[]>([]);
  const [creating, setCreating] = useState(false);
  const [draft, setDraft] = useState("");
  const [problem, setProblem] = useState("");

  const folders = useMemo(() => {
    const all = [...remaps.map(({ to }) => to).filter(Boolean), ...created];
    return [...new Set(all)];
  }, [remaps, created]);
  const tree = useMemo(() => buildFinalTree([], { moves: {}, folders }), [folders]);
  const duplicate = source !== null && remaps.some(({ from }) => from.toUpperCase() === source.toUpperCase());
  const parent = target ?? "";

  function addFolder() {
    const name = draft.trim();
    if (invalidSegment(name)) {
      setProblem("文件夹名称不可用");
      return;
    }
    const path = parent ? `${parent}/${name}` : name;
    if (folders.some((folder) => folder.toUpperCase() === path.toUpperCase())) {
      setProblem("同名文件夹已存在");
      return;
    }
    setCreated((previous) => [...previous, path]);
    setTarget(path);
    setCreating(false);
    setDraft("");
    setProblem("");
  }

  function add() {
    if (source === null || target === null || duplicate) return;
    onAdd({ from: source, to: target });
    setSource(null);
    setTarget(null);
    setProblem("");
  }

  return (
    <div className="pw-remap">
      <div className="pw-remap__col">
        <div className="pw-tree__bar">
          <span className="pw-tree__title">源目录前缀</span>
        </div>
        <div className="pw-tree__body" role="region" aria-label="映射源目录树" tabIndex={0}
          onKeyDown={(event) => { if (moveRowFocus(event.currentTarget, event)) event.preventDefault(); }}>
          <ul className="pw-nodes">
            <li>
              <div className="pw-node">
                <span className="pw-caret pw-caret--leaf" />
                <Button className={"pw-node__name pw-node__name--btn" + (source === "" ? " is-active" : "")}
                  data-row-name data-row-path=""
                  aria-label="选择源根目录" disabled={disabled} onClick={() => setSource("")}>源根目录</Button>
              </div>
            </li>
            <SourceBranch root={root} parent="" depth={1} disabled={disabled} source={source} onPick={setSource} />
          </ul>
        </div>
      </div>

      <div className="pw-remap__col">
        <div className="pw-tree__bar">
          <span className="pw-tree__title">包内落点</span>
          <span className="pw-spacer" />
          <Button short icon={addIcon} title="新建包内文件夹" aria-label="新建包内文件夹" disabled={disabled}
            onClick={() => { setCreating(true); setProblem(""); }} />
        </div>
        <div className="pw-tree__body" role="region" aria-label="包内目录树" tabIndex={0}
          onKeyDown={(event) => { if (moveRowFocus(event.currentTarget, event)) event.preventDefault(); }}>
          <ul className="pw-nodes">
            <li>
              <div className="pw-node">
                <span className="pw-caret pw-caret--leaf" />
                <Button className={"pw-node__name pw-node__name--btn" + (target === "" ? " is-active" : "")}
                  data-row-name data-row-path=""
                  aria-label="选择包根目录" disabled={disabled} onClick={() => setTarget("")}>包根目录</Button>
              </div>
            </li>
            {creating && (
              <li>
                <div className="pw-node" style={{ paddingLeft: 22 }}>
                  <span className="pw-caret pw-caret--leaf" />
                  <Input aria-label="新文件夹名称" autoFocus value={draft} disabled={disabled}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") addFolder();
                      if (event.key === "Escape") { setCreating(false); setDraft(""); }
                    }} />
                  <Button disabled={disabled} onClick={addFolder}>创建</Button>
                  <Button disabled={disabled} onClick={() => { setCreating(false); setDraft(""); }}>取消</Button>
                </div>
              </li>
            )}
            {tree.children.length === 0 && !creating && (
              <li>
                <p className="pw-hint pw-tree__note">包内暂无目录。可新建文件夹，或直接选择包根目录。</p>
              </li>
            )}
            {tree.children.map((node) => (
              <PackageBranch key={node.path} node={node} depth={1} disabled={disabled} target={target} onPick={setTarget} />
            ))}
          </ul>
        </div>
      </div>

      <div className="pw-remap__foot">
        <span className="pw-path">
          {source === null ? "尚未选择源前缀" : source || "源根目录"} → {target === null ? "尚未选择包内落点" : target || "包根目录"}
        </span>
        <span className="pw-spacer" />
        {problem && <span role="alert" className="pw-problem-text">{problem}</span>}
        {duplicate && <span role="alert" className="pw-problem-text">该源前缀已有映射</span>}
        <Button primary disabled={disabled || source === null || target === null || duplicate} onClick={add}>添加映射</Button>
      </div>
    </div>
  );
}

function SourceBranch({ root, parent, depth, disabled, source, onPick }: {
  root: string;
  parent: string;
  depth: number;
  disabled: boolean;
  source: string | null;
  onPick: (path: string) => void;
}) {
  const { entries, error } = useSourceChildren(root, parent);
  const [expanded, setExpanded] = useState<string[]>([]);
  if (error) return <li><ErrorState label="无法读取源目录" detail={error} /></li>;
  if (!entries) return <li><Loading label="正在读取源目录…" /></li>;
  if (!entries.length) return <li><p className="pw-hint pw-tree__note">此目录下没有可映射的子目录。</p></li>;
  return (
    <>
      {entries.map((entry) => {
        const name = entry.path.split("/").at(-1) ?? entry.path;
        const open = expanded.includes(entry.path);
        return (
          <li key={entry.path}>
            <div className="pw-node" style={{ paddingLeft: 6 + depth * 16 }}>
              {entry.is_dir ? (
                <Button className="pw-caret" icon={open ? caretDownIcon : caretRightIcon}
                  aria-label={`${open ? "折叠" : "展开"} ${name}`} aria-expanded={open}
                  onClick={() => setExpanded((old) => open ? old.filter((item) => item !== entry.path) : [...old, entry.path])} />
              ) : <span className="pw-caret pw-caret--leaf" />}
              {entry.is_dir ? (
                <Button className={"pw-node__name pw-node__name--btn" + (source === entry.path ? " is-active" : "")}
                  data-row-name data-row-path={entry.path}
                  aria-label={`选择源目录 ${entry.path}`} disabled={disabled} onClick={() => onPick(entry.path)}>
                  {name}/
                </Button>
              ) : (
                <span className="pw-node__name pw-node__name--muted" title={entry.path}>{name}</span>
              )}
            </div>
            {open && entry.is_dir && (
              <SourceBranch root={root} parent={entry.path} depth={depth + 1} disabled={disabled} source={source} onPick={onPick} />
            )}
          </li>
        );
      })}
    </>
  );
}

function PackageBranch({ node, depth, disabled, target, onPick }: {
  node: FinalNode;
  depth: number;
  disabled: boolean;
  target: string | null;
  onPick: (path: string) => void;
}) {
  const [open, setOpen] = useState(true);
  return (
    <li>
      <div className="pw-node" style={{ paddingLeft: 6 + depth * 16 }}>
        <Button className="pw-caret" icon={open ? caretDownIcon : caretRightIcon}
          aria-label={`${open ? "折叠" : "展开"} ${node.name}`} aria-expanded={open} onClick={() => setOpen(!open)} />
        <Button className={"pw-node__name pw-node__name--btn" + (target === node.path ? " is-active" : "")}
          data-row-name data-row-path={node.path}
          aria-label={`选择包内目录 ${node.path}`} disabled={disabled} onClick={() => onPick(node.path)}>
          {node.name}/
        </Button>
      </div>
      {open && node.children.length > 0 && (
        <ul className="pw-nodes">
          {node.children.map((child) => (
            <PackageBranch key={child.path} node={child} depth={depth + 1} disabled={disabled} target={target} onPick={onPick} />
          ))}
        </ul>
      )}
    </li>
  );
}
