import type { AggregateManifest, PatchAsset, PatchManifest, PathEdit, WorkspaceSummary } from "./api";

const sha = (seed: string) => seed.repeat(64).slice(0, 64);

/**
 * 浏览器演示模式下的比对结果：桌面版永远走后端，这里只是让界面在没有 IPC 时也能把
 * 最终路径树画出来（`pnpm -C ui dev` 打开 ide.html 时用）。
 */
export const DEMO_MANIFEST: PatchManifest = {
  mod_name: "演示模组",
  from_version: "1.0.0",
  to_version: "1.1.0",
  writes: [
    { path: "Mods/演示模组.SC2Mod/Base.SC2Data/GameData.xml", sha256: sha("a1"), size: 20480 },
    { path: "Mods/演示模组.SC2Mod/Base.SC2Data/UnitData.xml", sha256: sha("b2"), size: 131072 },
    { path: "Mods/演示模组.SC2Mod/Base.SC2Data/UI/Frame.xml", sha256: sha("c3"), size: 8192 },
    { path: "Maps/演示战役/01.SC2Map", sha256: sha("d4"), size: 1284096 },
    { path: "Maps/演示战役/说明.txt", sha256: sha("e5"), size: 4096 },
  ],
  deletes: [
    "Mods/演示模组.SC2Mod/Base.SC2Data/旧数据.xml",
    "Maps/演示战役/旧封面.png",
  ],
};

/** 浏览器演示模式下预置的基线索引摘要 —— 没有它增量补丁那一栏不会渲染出来。 */
export const DEMO_WORKSPACE: WorkspaceSummary & { indexPath: string } = {
  workspace: {
    mod_name: "演示模组",
    source_root: "D:\\演示\\源目录",
    selections: [{ path: "", is_dir: true }],
    remaps: [{ from: "Mods", to: "Mods" }],
  },
  version: "1.0.0",
  file_count: 5,
  indexPath: "D:\\演示\\patch-workspace.json",
};

/**
 * 演示模式下的「按勾选与路径调整重算」：与后端同一套规则的本地近似 ——
 * 只留勾选项，写入项跟随调整，删除项停在原路径。
 */
export function demoSelect(manifest: PatchManifest, selectedPaths: string[], pathEdits: PathEdit[]): PatchManifest {
  const chosen = new Set(selectedPaths);
  const moves = new Map(pathEdits.map(({ from, to }) => [from, to]));
  return {
    ...manifest,
    writes: manifest.writes
      .filter(({ path }) => chosen.has(path))
      .map((write) => ({ ...write, path: moves.get(write.path) ?? write.path })),
    deletes: manifest.deletes.filter((path) => chosen.has(path)),
  };
}

/** 演示模式下的聚合资产源。 */
export const DEMO_ASSETS: PatchAsset[] = [
  { path: "D:\\演示\\输出\\patch-1.0.0-1.1.0.zip", mod_name: "演示模组", from_version: "1.0.0", to_version: "1.1.0" },
  { path: "D:\\演示\\输出\\patch-1.1.0-1.2.0.zip", mod_name: "演示模组", from_version: "1.1.0", to_version: "1.2.0" },
];

/** 演示模式下的聚合规划。 */
export const DEMO_PLAN: AggregateManifest = {
  mod_name: "演示模组",
  to_version: "1.2.0",
  patches: [
    { path: "D:\\演示\\输出\\patch-1.0.0-1.1.0.zip", from_version: "1.0.0", to_version: "1.1.0" },
    { path: "D:\\演示\\输出\\patch-1.1.0-1.2.0.zip", from_version: "1.1.0", to_version: "1.2.0" },
  ],
  plans: [
    {
      from_version: "1.0.0",
      patches: ["D:\\演示\\输出\\patch-1.0.0-1.1.0.zip", "D:\\演示\\输出\\patch-1.1.0-1.2.0.zip"],
    },
  ],
};
