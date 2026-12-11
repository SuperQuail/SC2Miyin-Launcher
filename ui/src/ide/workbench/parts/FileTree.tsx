import Button from "@jetbrains/ring-ui-built/components/button/button";
import Checkbox from "@jetbrains/ring-ui-built/components/checkbox/checkbox";
import Tag from "@jetbrains/ring-ui-built/components/tag/tag";
import Tooltip from "@jetbrains/ring-ui-built/components/tooltip/tooltip";
import caretDownIcon from "@jetbrains/icons/caret-down";
import caretRightIcon from "@jetbrains/icons/caret-right";

import type { DevEntry } from "../../api";
import { formatBytes } from "../../lib/format";
import { bytesUnder, filesUnder, isDirNode, type TreeNode } from "../../lib/tree";

export type FileTreeProps = {
  tree: TreeNode[];
  /** 已勾选的路径 */
  picked: string[];
  expanded: string[];
  active: string | null;
  search: string;
  /** 每个节点"勾了它等于勾了哪些路径"—— 在 Workbench 里预计算好了 */
  selections: Map<string, string[]>;
  pickedBytes: number;
  /** 正在重新扫描 —— 刷新按钮转 loader */
  scanning: boolean;
  onRefresh: () => void;
  onToggleExpand: (path: string) => void;
  onToggleNode: (node: TreeNode) => void;
  onToggleFile: (path: string) => void;
  onOpen: (entry: DevEntry) => void;
  onContextMenu: (node: TreeNode, event: { clientX: number; clientY: number }) => void;
};

/** 左栏：游戏目录的文件树（勾选 / 展开 / 打开 / 右键）。 */
export function FileTree({
  tree,
  picked,
  expanded,
  active,
  search,
  selections,
  pickedBytes,
  scanning,
  onRefresh,
  onToggleExpand,
  onToggleNode,
  onToggleFile,
  onOpen,
  onContextMenu,
}: FileTreeProps) {
  const renderNode = (node: TreeNode, depth: number) => {
    const isDir = isDirNode(node);
    const selection = selections.get(node.path) ?? [node.path];
    const files = filesUnder(node);
    const selected = selection.filter((path) => picked.includes(path)).length;
    const isEmpty = isDir && files.length === 0;
    const isOpen = !isDir || expanded.includes(node.path) || search.trim().length > 0;

    return (
      <div key={node.path} className="tnode">
        <div
          className={
            "trow2" +
            (active && node.entry && active === node.entry.abs ? " is-open" : "") +
            (isEmpty ? " trow2--empty" : "")
          }
          title={isEmpty ? "这个目录里没有文件（可能只有空壳子目录），所以没什么可勾的" : node.path}
          style={{ paddingLeft: 6 + depth * 14 }}
          onContextMenu={(event) => {
            event.preventDefault();
            event.stopPropagation();
            onContextMenu(node, event);
          }}
        >
          {isDir && node.children.length > 0 ? (
            <Button
              className="tcaret"
              icon={isOpen ? caretDownIcon : caretRightIcon}
              title={isOpen ? "收起" : "展开"}
              onClick={(event) => {
                event.stopPropagation();
                onToggleExpand(node.path);
              }}
            />
          ) : (
            <span className="tcaret tcaret--leaf" />
          )}
          {/* 勾选框：目录要显示"部分选中"，所以用 Ring UI Checkbox 的 indeterminate */}
          <Tooltip
            title={
              isDir
                ? "整棵子树一起选（" + files.length + " 个文件" + (isEmpty ? "，这是个空目录" : "") + "）"
                : "选它"
            }
          >
            <Checkbox
              containerClassName="tcheck"
              checked={selection.length > 0 && selected === selection.length}
              indeterminate={selected > 0 && selected < selection.length}
              onChange={() => (isDir ? onToggleNode(node) : onToggleFile(node.path))}
            />
          </Tooltip>
          {isEmpty && (
            <Tooltip title="里面一个文件都没有（但空目录本身可以打包）">
              <Tag>空</Tag>
            </Tooltip>
          )}
          {/* 行本身只是布局容器；「打开 / 展开」这个动作由 Ring UI Button 承担（键盘可达） */}
          <Button
            className={"tname tname--btn" + (node.entry?.external ? " tname--ext" : "")}
            title={node.path}
            onClick={() => {
              if (isDir) {
                onToggleExpand(node.path);
              } else if (node.entry) {
                onOpen(node.entry);
              }
            }}
          >
            {node.name}
          </Button>
          {node.entry?.external && <Tag tagType={Tag.Type.WARNING}>外部</Tag>}
          <span className="tsize">
            {isDir && node.children.length > 0 ? formatBytes(bytesUnder(node)) : formatBytes(node.entry?.bytes ?? 0)}
          </span>
        </div>
        {isOpen && node.children.map((child) => renderNode(child, depth + 1))}
      </div>
    );
  };

  return (
    <section className="pane pane--tree">
      <header className="pbar">
        <span className="ptitle">游戏目录</span>
        <span className="psub">勾 {picked.length} 项 · {formatBytes(pickedBytes) || "0 B"}</span>
        <span className="ptools">
          <Button loader={scanning} onClick={onRefresh}>刷新</Button>
        </span>
      </header>
      <div className="pbody pbody--tree" tabIndex={0} role="region" aria-label="游戏目录文件树">
        {tree.length === 0 ? (
          /* 空状态：一句话 + 一个 Ring UI Button。不用 Message —— 那是个带尾巴的气泡弹层，
             摆在这儿会浮到隔壁面板上去 */
          <div className="empty">
            <p>还没有内容。</p>
            <p>先确认设置页里指定了星际争霸 II 的安装目录，或者点上面「添加目录…」加一个进来。</p>
            <Button loader={scanning} onClick={onRefresh}>重新扫描</Button>
          </div>
        ) : (
          tree.map((node) => renderNode(node, 0))
        )}
      </div>
    </section>
  );
}
