import catalog from "../../app/catalog.json";
import { categories, type Entry } from "../../app/librarySearch";
import { shortLabel, type WheelEntry } from "./wheelData";

/** 转盘上的战役库候选，资料卡直接复用 `LibraryDetail`。 */
export interface LibraryWheelItem extends WheelEntry {
  type: string;
  typeLabel: string;
  entry: Entry;
}

const categoryOrder = new Map<number, number>([
  [1, 0],
  [2, 1],
  [3, 2],
  [4, 3],
  [5, 4],
  [6, 5],
]);

/** 按战役库分类顺序展开条目；分类编号与 `categories` 一致。 */
export function libraryWheelItems(entries: readonly Entry[]): LibraryWheelItem[] {
  return [...entries]
    .sort(
      (a, b) =>
        (categoryOrder.get(a.category) ?? categoryOrder.size) -
          (categoryOrder.get(b.category) ?? categoryOrder.size) ||
        a.name.localeCompare(b.name, "zh-CN"),
    )
    .map((entry) => ({
      id: "library:" + entry.id,
      label: entry.name,
      short: shortLabel(entry.name, 5),
      type: "category-" + entry.category,
      typeLabel: categories[entry.category] ?? categories[categories.length - 1],
      entry,
    }));
}

/** 构建时打包进来的完整战役库条目。 */
export const LIBRARY_ENTRIES: readonly Entry[] = catalog;
