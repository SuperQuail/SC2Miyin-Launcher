import { describe, expect, it } from "vitest";

import catalog from "../../app/catalog.json";
import { categories, type Entry } from "../../app/librarySearch";
import { LIBRARY_ENTRIES, libraryWheelItems } from "./wheelLibrary";

function entry(id: number, name: string, category: number): Entry {
  return {
    id,
    name,
    category,
    author: "作者",
    family: "",
    series: "",
    description: "",
    note: "",
    aliases: "",
    shareUrl: "https://pan.example.com/s/abc",
    videoUrl: "",
    videoTitle: "",
  } as Entry;
}

describe("libraryWheelItems", () => {
  it("直接使用完整战役库，并按分类映射类型标签", () => {
    expect(LIBRARY_ENTRIES).toBe(catalog);
    const items = libraryWheelItems(LIBRARY_ENTRIES);
    expect(items).toHaveLength(catalog.length);
    for (const item of items) {
      expect(item.id).toBe("library:" + item.entry.id);
      expect(item.type).toBe("category-" + item.entry.category);
      expect(item.typeLabel).toBe(categories[item.entry.category]);
    }
  });

  it("按战役库分类顺序排列，同类按名称排序", () => {
    const items = libraryWheelItems([
      entry(1, "自制乙", 5),
      entry(2, "虚空条目", 3),
      entry(3, "自由条目", 1),
      entry(4, "自制甲", 5),
    ]);
    expect(items.map((item) => item.entry.name)).toEqual([
      "自由条目",
      "虚空条目",
      "自制甲",
      "自制乙",
    ]);
  });
});
