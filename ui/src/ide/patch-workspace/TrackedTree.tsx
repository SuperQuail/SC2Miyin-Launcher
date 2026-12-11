import { useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import Checkbox from "@jetbrains/ring-ui-built/components/checkbox/checkbox";
import caretDownIcon from "@jetbrains/icons/caret-down";
import caretRightIcon from "@jetbrains/icons/caret-right";
import updateIcon from "@jetbrains/icons/update";

import type { TrackedPath } from "./api";
import { useSourceChildren } from "./useSourceChildren";
import { ErrorState, Loading, moveRowFocus } from "./widgets";

/** 源目录树：勾选跟踪范围。目录勾选覆盖整棵子树，父目录已跟踪时子项不可再改。 */
export function TrackedTree({ root, paths, disabled, onChange }: {
  root: string;
  paths: TrackedPath[];
  disabled: boolean;
  onChange: (paths: TrackedPath[]) => void;
}) {
  const [revision, setRevision] = useState(0);
  return (
    <div className="pw-tree">
      <div className="pw-tree__bar">
        <span className="pw-tree__title">源目录树</span>
        <span className="pw-spacer" />
        <Button short icon={updateIcon} title="重新读取源目录" aria-label="重新读取源目录" disabled={disabled}
          onClick={() => setRevision((value) => value + 1)} />
      </div>
      <div className="pw-tree__body" role="region" aria-label="源目录文件树" tabIndex={0}
        onKeyDown={(event) => { if (moveRowFocus(event.currentTarget, event)) event.preventDefault(); }}>
        <Branch key={`${root}:${revision}`} root={root} parent="" depth={0} revision={revision}
          paths={paths} disabled={disabled} onChange={onChange} />
      </div>
    </div>
  );
}

function Branch({ root, parent, depth, revision, paths, disabled, onChange }: {
  root: string;
  parent: string;
  depth: number;
  revision: number;
  paths: TrackedPath[];
  disabled: boolean;
  onChange: (paths: TrackedPath[]) => void;
}) {
  const [retry, setRetry] = useState(0);
  const { entries, error } = useSourceChildren(root, parent, revision + retry);
  const [expanded, setExpanded] = useState<string[]>([]);
  const [limit, setLimit] = useState(100);

  if (error) {
    return (
      <ErrorState label="无法读取源目录" detail={error}
        action={<Button onClick={() => setRetry((value) => value + 1)}>重试</Button>} />
    );
  }
  if (!entries) return <Loading label="正在读取源目录…" />;
  if (!entries.length) {
    return <p className="pw-hint pw-tree__note">{parent ? "此目录下没有可追踪的文件。" : "源目录为空，没有可追踪的文件。"}</p>;
  }

  return (
    <ul className="pw-nodes">
      {entries.slice(0, limit).map((entry) => {
        const chosen = paths.some(({ path }) => path === entry.path);
        const inherited = paths.some(({ path, is_dir }) => is_dir && path !== entry.path &&
          (path === "" || entry.path.startsWith(`${path}/`)));
        const partial = entry.is_dir && paths.some(({ path }) => path.startsWith(`${entry.path}/`));
        const open = expanded.includes(entry.path);
        const name = entry.path.split("/").at(-1) ?? entry.path;
        return (
          <li key={entry.path}>
            <div className="pw-node" style={{ paddingLeft: 6 + depth * 16 }}>
              {entry.is_dir ? (
                <Button className="pw-caret" icon={open ? caretDownIcon : caretRightIcon}
                  aria-label={`${open ? "折叠" : "展开"} ${name}`} aria-expanded={open}
                  onClick={() => setExpanded((old) => open ? old.filter((item) => item !== entry.path) : [...old, entry.path])} />
              ) : <span className="pw-caret pw-caret--leaf" />}
              <Checkbox containerClassName="pw-check" checked={chosen || inherited}
                indeterminate={!chosen && !inherited && partial} disabled={disabled || inherited}
                aria-label={`跟踪 ${name}`}
                onChange={() => onChange(chosen ? paths.filter(({ path }) => path !== entry.path)
                  : [...paths.filter(({ path }) => !entry.is_dir || !path.startsWith(`${entry.path}/`)), entry])} />
              <Button className="pw-node__name pw-node__name--btn" title={entry.path} data-row-name data-row-path={entry.path}
                disabled={disabled && !entry.is_dir}
                aria-label={entry.is_dir ? `${open ? "折叠" : "展开"} ${name}` : `跟踪 ${name}`}
                onClick={() => {
                  if (entry.is_dir) {
                    setExpanded((old) => open ? old.filter((item) => item !== entry.path) : [...old, entry.path]);
                    return;
                  }
                  if (inherited) return;
                  onChange(chosen ? paths.filter(({ path }) => path !== entry.path)
                    : [...paths.filter(({ path }) => !entry.is_dir || !path.startsWith(`${entry.path}/`)), entry]);
                }}>
                {name}{entry.is_dir ? "/" : ""}
              </Button>
            </div>
            {open && entry.is_dir && (
              <Branch root={root} parent={entry.path} depth={depth + 1} revision={revision}
                paths={paths} disabled={disabled} onChange={onChange} />
            )}
          </li>
        );
      })}
      {entries.length > limit && (
        <li className="pw-tree__more">
          <Button onClick={() => setLimit(limit + 100)}>显示更多条目（剩余 {entries.length - limit} 项）</Button>
        </li>
      )}
    </ul>
  );
}
