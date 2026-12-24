import type { ImportPreview } from "../../../api/types";
import type { IncrementalPatchSelection } from "./IncrementalPatchOptions";

/** 一个待安装的包（一行 = 单包那张卡片 / 清单里的一行）。 */
export interface Row {
  /** 行自己的编号 —— 同一个文件被添加两次也算两行，别拿 path 当身份。 */
  id: number;
  group?: import("../../lib/volumes").PackageGroup;
  path: string;
  /** 预检结果；null = 还在预检（或者预检本身就失败了）。 */
  preview: ImportPreview | null;
  incremental: IncrementalPatchSelection | null;
  /** 预检失败的原因。 */
  error: string | null;
  /** 装到哪部战役（可改；认不出归属的包就靠它）。 */
  target: string;
  /** 用户改过的战役名；null = 用预检里的名字。 */
  name: string | null;
  /** 自己这一份的结果 —— 一个失败不影响别的包。 */
  state: "idle" | "ok" | "failed";
  failure: string | null;
  /** 加密包用过的密码（没加密就是 null）。 */
  password: string | null;
}

/** 文件名（路径的最后一段），预检失败时当名字用。 */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** 预检里带来的显示名；没有就用文件名。 */
export function autoName(row: Row): string {
  return row.incremental?.info.mod_name ?? row.preview?.inspection.name ?? fileName(row.path);
}

/** 用户改过且非空的显示名；null = 交给后端沿用包内标题。 */
export function customName(row: Row): string | null {
  const edited = row.name?.trim();
  return edited ? edited : null;
}

/** 归属判定的可信度档位（AGENTS §14.7：包内声明 = 确定；目录结构 / 地图依赖 = 较可靠；文件名前缀 = 推测）。 */
type Tier = "exact" | "reliable" | "guess" | null;

export function tierOf(preview: ImportPreview | null): Tier {
  if (!preview) return null;
  const evidence = preview.inspection.identification?.evidence ?? null;
  if (preview.source === "metadata" || evidence === "metadata") return "exact";
  return evidence === "map_name_prefix" ? "guess" : "reliable";
}

export function tierText(tier: Tier): string {
  return tier === "exact"
    ? "确定（包内声明）"
    : tier === "reliable"
      ? "较可靠（目录结构或地图依赖）"
      : tier === "guess"
        ? "推测（地图文件名前缀）"
        : "";
}
