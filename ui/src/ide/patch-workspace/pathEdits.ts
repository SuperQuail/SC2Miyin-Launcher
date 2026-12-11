import type { PatchManifest, PathEdit } from "./api";

/**
 * 最终包内路径的纯计算层：把「基线比对结果 + 路径调整」折成一棵可编辑的树，
 * 并给出与后端一致的路径校验。所有操作都是纯函数，界面只负责把结果显示出来。
 */

export type { PathEdit };

/** 全部路径调整。`moves` 以原包内路径为键；`folders` 是新建的空文件夹。 */
export type PathEdits = {
  moves: Record<string, string>;
  folders: string[];
};

export const NO_EDITS: PathEdits = { moves: {}, folders: [] };

export type FinalEntry = {
  /** 基线比对得到的原映射包内路径，也是勾选与 `selectedPaths` 的键。 */
  from: string;
  /** 调整后的最终包内路径。 */
  to: string;
  kind: "write" | "delete";
  size: number;
  moved: boolean;
};

export type FinalNode = {
  name: string;
  /** 最终包内路径；文件夹不带结尾斜杠，根节点为空串。 */
  path: string;
  folder: boolean;
  /** 新建的空文件夹。 */
  created: boolean;
  entry: FinalEntry | null;
  children: FinalNode[];
  /** 子树内的全部条目（含自身），用于整棵子树勾选。 */
  entries: FinalEntry[];
};

export type ProblemKind = "invalid" | "duplicate" | "conflict";

const RESERVED = new Set(["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]);

/** 与后端 `validate_relative` 同规则：单段路径名是否不可用（改名只接受单段，故含 `/` 也算）。 */
export function invalidSegment(part: string): boolean {
  if (!part || part.endsWith(".") || part.endsWith(" ")) return true;
  if (/[\u0000-\u001f\u007f-\u009f\\:<>"|?*/]/.test(part)) return true;
  const stem = part.split(".")[0].replace(/ +$/, "").toUpperCase();
  return RESERVED.has(stem) || /^(COM|LPT)[0-9¹²³]$/.test(stem);
}

/** 折出最终条目：写入项跟随调整，删除项永远停在原路径。 */
export function finalEntries(manifest: PatchManifest, edits: PathEdits): FinalEntry[] {
  return [
    ...manifest.writes.map(({ path, size }) => {
      const to = edits.moves[path] ?? path;
      return { from: path, to, kind: "write" as const, size, moved: to !== path };
    }),
    ...manifest.deletes.map((path) => ({ from: path, to: path, kind: "delete" as const, size: 0, moved: false })),
  ];
}

function compare(left: FinalNode, right: FinalNode): number {
  if (left.folder !== right.folder) return left.folder ? -1 : 1;
  return left.name.localeCompare(right.name, "zh-Hans-CN");
}

/** 按最终路径建树；同名冲突时两条都会留在同一节点上，由 `findProblems` 标出来。 */
export function buildFinalTree(entries: FinalEntry[], edits: PathEdits): FinalNode {
  const root: FinalNode = { name: "", path: "", folder: true, created: false, entry: null, children: [], entries: [] };
  const child = (parent: FinalNode, name: string, folder: boolean) => {
    const path = parent.path ? `${parent.path}/${name}` : name;
    let node = parent.children.find((item) => item.name === name);
    if (!node) {
      node = { name, path, folder, created: false, entry: null, children: [], entries: [] };
      parent.children.push(node);
    }
    return node;
  };
  for (const folder of edits.folders) {
    let node = root;
    for (const name of folder.split("/")) node = child(node, name, true);
    node.created = true;
  }
  for (const entry of entries) {
    const parts = entry.to.split("/");
    let node = root;
    root.entries.push(entry);
    for (const [index, name] of parts.entries()) {
      node = child(node, name, index < parts.length - 1);
      node.entries.push(entry);
    }
    node.entry = entry;
  }
  const sort = (node: FinalNode): FinalNode => {
    node.children.sort(compare);
    node.children.forEach(sort);
    return node;
  };
  return sort(root);
}

/**
 * 最终路径里的问题，键是节点路径。规则与后端 `validate_file_paths` 对齐：
 * 非法段名、大小写不一致、同一路径既是文件又是目录、两个条目落在同一路径。
 */
export function findProblems(entries: FinalEntry[], edits: PathEdits): Map<string, ProblemKind> {
  const problems = new Map<string, ProblemKind>();
  const seen = new Map<string, { path: string; file: boolean }>();
  const mark = (path: string, kind: ProblemKind) => {
    if (!problems.has(path)) problems.set(path, kind);
  };
  const claim = (path: string, file: boolean) => {
    const previous = seen.get(path.toUpperCase());
    if (!previous) {
      seen.set(path.toUpperCase(), { path, file });
      return;
    }
    // 同一个目录被反复经过是正常的；只要有一边是文件就算冲突。
    if (previous.path === path && !file && !previous.file) return;
    const kind: ProblemKind = previous.file && file ? "duplicate" : "conflict";
    mark(path, kind);
    mark(previous.path, kind);
  };
  const walk = (path: string, file: boolean) => {
    const parts = path.split("/");
    for (let index = 0; index < parts.length; index += 1) {
      const component = parts.slice(0, index + 1).join("/");
      if (invalidSegment(parts[index])) mark(component, "invalid");
      claim(component, file && index === parts.length - 1);
    }
  };
  for (const folder of edits.folders) walk(folder, false);
  for (const entry of entries) walk(entry.to, true);
  return problems;
}

const under = (path: string, node: string) => path === node || path.startsWith(`${node}/`);

/** 把节点（文件或文件夹）连同子树挪到 `target` 下，返回新的调整；没有变化时返回 null。 */
function relocate(edits: PathEdits, entries: FinalEntry[], nodePath: string, target: string): PathEdits | null {
  const moves = { ...edits.moves };
  let changed = false;
  for (const entry of entries) {
    if (entry.kind !== "write" || !under(entry.to, nodePath)) continue;
    const next = target + entry.to.slice(nodePath.length);
    if (next === entry.to) continue;
    changed = true;
    if (next === entry.from) delete moves[entry.from];
    else moves[entry.from] = next;
  }
  const folders = edits.folders.map((folder) => (under(folder, nodePath) ? target + folder.slice(nodePath.length) : folder));
  if (!changed && folders.every((folder, index) => folder === edits.folders[index])) return null;
  return { moves, folders: [...new Set(folders)] };
}

/** 移动到目标文件夹（空串 = 包根目录），名称保持不变。 */
export function moveNode(
  edits: PathEdits,
  entries: FinalEntry[],
  nodePath: string,
  targetFolder: string,
): PathEdits | null {
  if (!nodePath) return null;
  if (targetFolder === nodePath || targetFolder.startsWith(`${nodePath}/`)) return null;
  const name = nodePath.slice(nodePath.lastIndexOf("/") + 1);
  return relocate(edits, entries, nodePath, targetFolder ? `${targetFolder}/${name}` : name);
}

/** 就地改名：只改最后一段，前面的目录不动。 */
export function renameNode(edits: PathEdits, entries: FinalEntry[], nodePath: string, name: string): PathEdits | null {
  if (!nodePath || invalidSegment(name)) return null;
  const cut = nodePath.lastIndexOf("/");
  const parent = cut < 0 ? "" : nodePath.slice(0, cut);
  const target = parent ? `${parent}/${name}` : name;
  if (target === nodePath) return null;
  return relocate(edits, entries, nodePath, target);
}

/** 在 `parentFolder` 下新建空文件夹；与已有条目或文件夹重名时拒绝。 */
export function createFolder(edits: PathEdits, entries: FinalEntry[], parentFolder: string, name: string): PathEdits | null {
  if (invalidSegment(name)) return null;
  const path = parentFolder ? `${parentFolder}/${name}` : name;
  const folded = path.toUpperCase();
  const taken = [...entries.map((entry) => entry.to), ...edits.folders].some((existing) => {
    const other = existing.toUpperCase();
    return other === folded || other.startsWith(`${folded}/`);
  });
  if (taken) return null;
  return { moves: edits.moves, folders: [...edits.folders, path] };
}

/** 还原节点子树里的全部调整；新建的文件夹随之消失。 */
export function resetNode(edits: PathEdits, entries: FinalEntry[], nodePath: string): PathEdits | null {
  const moves = { ...edits.moves };
  let changed = false;
  for (const entry of entries) {
    if (entry.kind === "write" && entry.moved && under(entry.to, nodePath)) {
      delete moves[entry.from];
      changed = true;
    }
  }
  const folders = edits.folders.filter((folder) => !under(folder, nodePath));
  if (!changed && folders.length === edits.folders.length) return null;
  return { moves, folders };
}

/** 交给后端的路径调整：只带勾选中的写入项。 */
export function pathEditsFor(entries: FinalEntry[], selected: ReadonlySet<string>): PathEdit[] {
  return entries
    .filter((entry) => entry.kind === "write" && entry.moved && selected.has(entry.from))
    .map(({ from, to }) => ({ from, to }));
}

export function hasEdits(edits: PathEdits): boolean {
  return Object.keys(edits.moves).length > 0 || edits.folders.length > 0;
}
