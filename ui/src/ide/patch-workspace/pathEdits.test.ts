import { describe, expect, it } from "vitest";

import type { PatchManifest } from "./api";
import {
  buildFinalTree, createFolder, findProblems, finalEntries, hasEdits, invalidSegment, moveNode,
  NO_EDITS, pathEditsFor, renameNode, resetNode, type FinalEntry, type PathEdits,
} from "./pathEdits";

const manifest: PatchManifest = {
  mod_name: "测试模组",
  from_version: "1",
  to_version: "2",
  writes: [
    { path: "Maps/战役/01.SC2Map", sha256: "a".repeat(64), size: 10 },
    { path: "Mods/包/Base.xml", sha256: "b".repeat(64), size: 20 },
  ],
  deletes: ["Mods/包/旧.xml"],
};

const entriesOf = (edits: PathEdits = NO_EDITS) => finalEntries(manifest, edits);
const pick = (entries: FinalEntry[], from: string) => entries.find((entry) => entry.from === from)!;

describe("最终条目", () => {
  it("写入项跟随调整，删除项停在原路径", () => {
    const entries = entriesOf({ moves: { "Maps/战役/01.SC2Map": "Maps/01.SC2Map" }, folders: [] });
    expect(pick(entries, "Maps/战役/01.SC2Map")).toMatchObject({ to: "Maps/01.SC2Map", moved: true, kind: "write" });
    expect(pick(entries, "Mods/包/旧.xml")).toMatchObject({ to: "Mods/包/旧.xml", moved: false, kind: "delete" });
  });

  it("建树时目录在前、文件在后，新建文件夹也在树里", () => {
    const tree = buildFinalTree(entriesOf(), { moves: {}, folders: ["空目录"] });
    expect(tree.children.map((node) => node.name)).toEqual(["空目录", "Maps", "Mods"]);
    expect(tree.children[0]).toMatchObject({ path: "空目录", folder: true, created: true });
    expect(tree.entries).toHaveLength(3);
  });
});

describe("移动", () => {
  it("整棵子树跟着走，删除项留在原处", () => {
    const entries = entriesOf();
    const next = moveNode(NO_EDITS, entries, "Mods", "Maps")!;
    const moved = entriesOf(next);
    expect(pick(moved, "Mods/包/Base.xml").to).toBe("Maps/Mods/包/Base.xml");
    expect(pick(moved, "Mods/包/旧.xml").to).toBe("Mods/包/旧.xml");
  });

  it("移到包根目录时去掉目录前缀", () => {
    const next = moveNode(NO_EDITS, entriesOf(), "Maps/战役", "")!;
    expect(pick(entriesOf(next), "Maps/战役/01.SC2Map").to).toBe("战役/01.SC2Map");
  });

  it("不能移进自己或自己的子目录，根节点不可移动", () => {
    const entries = entriesOf();
    expect(moveNode(NO_EDITS, entries, "Maps", "Maps")).toBeNull();
    expect(moveNode(NO_EDITS, entries, "Maps", "Maps/战役")).toBeNull();
    expect(moveNode(NO_EDITS, entries, "", "Maps")).toBeNull();
  });

  it("纯删除节点没有可移动的内容", () => {
    const onlyDeletes: FinalEntry[] = [{ from: "旧.xml", to: "旧.xml", kind: "delete", size: 0, moved: false }];
    expect(moveNode(NO_EDITS, onlyDeletes, "旧.xml", "Maps")).toBeNull();
  });

  it("连续移动基于当前最终路径", () => {
    const first = moveNode(NO_EDITS, entriesOf(), "Maps/战役/01.SC2Map", "Mods")!;
    const second = moveNode(first, entriesOf(first), "Mods/01.SC2Map", "Maps/战役")!;
    expect(pick(entriesOf(second), "Maps/战役/01.SC2Map").to).toBe("Maps/战役/01.SC2Map");
    // 回到原路径等于没有调整
    expect(hasEdits(second)).toBe(false);
  });
});

describe("改名", () => {
  it("只改最后一段", () => {
    const next = renameNode(NO_EDITS, entriesOf(), "Maps/战役/01.SC2Map", "02.SC2Map")!;
    expect(pick(entriesOf(next), "Maps/战役/01.SC2Map").to).toBe("Maps/战役/02.SC2Map");
  });

  it("文件夹改名连同子项与新建文件夹一起走", () => {
    const edits: PathEdits = { moves: {}, folders: ["Maps/战役/新建"] };
    const next = renameNode(edits, entriesOf(edits), "Maps/战役", "战役二")!;
    expect(pick(entriesOf(next), "Maps/战役/01.SC2Map").to).toBe("Maps/战役二/01.SC2Map");
    expect(next.folders).toEqual(["Maps/战役二/新建"]);
  });

  it("名称不可用或没变化时拒绝", () => {
    const entries = entriesOf();
    expect(renameNode(NO_EDITS, entries, "Maps/战役/01.SC2Map", "")).toBeNull();
    expect(renameNode(NO_EDITS, entries, "Maps/战役/01.SC2Map", "a/b")).toBeNull();
    expect(renameNode(NO_EDITS, entries, "Maps/战役/01.SC2Map", "..")).toBeNull();
    expect(renameNode(NO_EDITS, entries, "Maps/战役/01.SC2Map", "01.SC2Map")).toBeNull();
  });
});

describe("新建文件夹", () => {
  it("建在指定目录下，重名（忽略大小写）时拒绝", () => {
    const next = createFolder(NO_EDITS, entriesOf(), "Maps", "新建")!;
    expect(next.folders).toEqual(["Maps/新建"]);
    expect(createFolder(next, entriesOf(next), "Maps", "新建")).toBeNull();
    expect(createFolder(NO_EDITS, entriesOf(), "", "maps")).toBeNull();
    expect(createFolder(NO_EDITS, entriesOf(), "", "CON")).toBeNull();
  });
});

describe("还原", () => {
  it("还原节点子树，并清掉它下面的新建文件夹", () => {
    const edits: PathEdits = { moves: { "Maps/战役/01.SC2Map": "Maps/新建/01.SC2Map" }, folders: ["Maps/新建"] };
    const next = resetNode(edits, entriesOf(edits), "Maps/新建")!;
    expect(next).toEqual(NO_EDITS);
    expect(resetNode(NO_EDITS, entriesOf(), "Maps")).toBeNull();
  });
});

describe("交给后端的调整", () => {
  it("只带勾选中的写入项", () => {
    const edits: PathEdits = {
      moves: { "Maps/战役/01.SC2Map": "Maps/01.SC2Map", "Mods/包/Base.xml": "Mods/Base.xml" },
      folders: [],
    };
    const entries = entriesOf(edits);
    expect(pathEditsFor(entries, new Set(["Maps/战役/01.SC2Map", "Mods/包/旧.xml"]))).toEqual([
      { from: "Maps/战役/01.SC2Map", to: "Maps/01.SC2Map" },
    ]);
    expect(pathEditsFor(entries, new Set())).toEqual([]);
    expect(pathEditsFor(entriesOf(), new Set(["Maps/战役/01.SC2Map"]))).toEqual([]);
  });
});

describe("路径校验", () => {
  it("段名规则与后端一致", () => {
    expect(invalidSegment("")).toBe(true);
    expect(invalidSegment("..")).toBe(true);
    expect(invalidSegment("尾随.")).toBe(true);
    expect(invalidSegment("尾随 ")).toBe(true);
    expect(invalidSegment("a\\b")).toBe(true);
    expect(invalidSegment("a:b")).toBe(true);
    expect(invalidSegment("CON")).toBe(true);
    expect(invalidSegment("com1.txt")).toBe(true);
    expect(invalidSegment("01.SC2Map")).toBe(false);
    expect(invalidSegment("演示战役")).toBe(false);
  });

  it("两个条目落在同一路径算重复", () => {
    const entries = entriesOf({ moves: { "Maps/战役/01.SC2Map": "Mods/包/Base.xml" }, folders: [] });
    const problems = findProblems(entries, { moves: { "Maps/战役/01.SC2Map": "Mods/包/Base.xml" }, folders: [] });
    expect(problems.get("Mods/包/Base.xml")).toBe("duplicate");
  });

  it("写入落到删除项的路径算重复", () => {
    const edits: PathEdits = { moves: { "Mods/包/Base.xml": "Mods/包/旧.xml" }, folders: [] };
    const problems = findProblems(entriesOf(edits), edits);
    expect(problems.get("Mods/包/旧.xml")).toBe("duplicate");
  });

  it("文件与同名目录算冲突，非法段名单独标出", () => {
    const edits: PathEdits = { moves: { "Maps/战役/01.SC2Map": "Mods/包" }, folders: [] };
    expect(findProblems(entriesOf(edits), edits).get("Mods/包")).toBe("conflict");
    const bad: PathEdits = { moves: { "Maps/战役/01.SC2Map": "Maps/战役/CON" }, folders: [] };
    expect(findProblems(entriesOf(bad), bad).get("Maps/战役/CON")).toBe("invalid");
  });

  it("未调整时没有冲突", () => {
    expect(findProblems(entriesOf(), NO_EDITS).size).toBe(0);
  });
});
