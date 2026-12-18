import { beforeEach, describe, expect, it, vi } from "vitest";

import { eligibleAnnouncements, parseStartupAnnouncements } from "./announcements";
import shippedAnnouncements from "./startup-announcements.json";

const item = {
  id: "notice",
  title: "公告",
  frequency: "once",
  blocks: [{ type: "paragraph", spans: [{ text: "正文" }] }],
};

beforeEach(() => {
  vi.resetModules();
  localStorage.clear();
  sessionStorage.clear();
});

function matches(minVersion: string | undefined, maxVersion: string | undefined, version: string) {
  return eligibleAnnouncements(
    parseStartupAnnouncements([{ ...item, minVersion, maxVersion }]),
    version, new Set(), new Set(),
  ).length === 1;
}

describe("startup announcement eligibility", () => {
  it("shows the shipped maintenance notice once and only in 1.0.1", async () => {
    const config = parseStartupAnnouncements(shippedAnnouncements);
    const id = "maintenance-pause-2026-12";
    expect(shippedAnnouncements.find((notice) => notice.id === id)).toMatchObject({
      minVersion: "1.0.1",
      maxVersion: "1.0.1",
      frequency: "once",
    });
    const { startupQueue, recordShown } = await import("./startupQueue");
    for (const version of ["1.0.0", "1.0.1a4", "1.0.1-rc.1", "1.0.2"]) {
      expect(startupQueue(config, version).some((notice) => notice.id === id)).toBe(false);
    }
    const notice = startupQueue(config, "1.0.1").find((entry) => entry.id === id);
    expect(notice).toBeDefined();
    recordShown(notice!);
    sessionStorage.clear();
    vi.resetModules();
    const fresh = await import("./startupQueue");
    expect(fresh.startupQueue(config, "1.0.1").some((entry) => entry.id === id)).toBe(false);
  });
  it("首次打开时介绍本版功能并致谢原作者", async () => {
    const { startupQueue } = await import("./startupQueue");
    const shipped = parseStartupAnnouncements(shippedAnnouncements);
    const release = startupQueue(shipped, "2.0.0");
    expect(release).toHaveLength(1);
    expect(release[0]).toMatchObject({ title: "弥音启动器新功能", frequency: "once" });
    for (const text of ["更新说明", "性能", "战役库", "搜索", "存档隔离", "跨账号", "1 份 .SC2Save",
      "永久删除", "备份", "新手引导", "原作者", "唐天"]) {
      expect(JSON.stringify(release[0].blocks)).toContain(text);
    }
    expect(startupQueue(shipped, "1.0.1").map(n => n.id)).toEqual(["maintenance-pause-2026-12", release[0].id]);
    expect(startupQueue(shipped, "1.0.0")).toEqual([]);
    expect(eligibleAnnouncements(shipped, "v2.0.0", new Set([release[0].id]), new Set())).toEqual([]);
  });

  it("matches inclusive ranges using launcher and SemVer prerelease ordering", () => {
    expect(matches("1.0.1a9", "v1.0.1-alpha.10", "1.0.1a9")).toBe(true);
    expect(matches("1.0.1a9", "v1.0.1-alpha.10", "1.0.1a10+build.7")).toBe(true);
    expect(matches("1.0.1a9", "v1.0.1-alpha.10", "1.0.1a8")).toBe(false);
    expect(matches("1.0.1a9", "v1.0.1-alpha.10", "1.0.1b1")).toBe(false);
    expect(matches(undefined, "1.0.1rc1", "1.0.1")).toBe(false);
    expect(matches("1.0.1-rc.1", undefined, "1.0.1rc1")).toBe(true);
    expect(matches("1.0.1-rc.1", undefined, "1.0.1")).toBe(true);
    expect(matches(undefined, undefined, "")).toBe(true);
    expect(matches("1.0.1", undefined, "unknown")).toBe(false);
    expect(matches("1.0.1-alpha.01", undefined, "1.0.1")).toBe(false);
    expect(matches("2.0.0", "1.0.0", "1.0.0")).toBe(false);
  });

  it("skips malformed entries and preserves the order of the first valid distinct IDs", () => {
    expect(parseStartupAnnouncements([
      null, { ...item, minVersion: "1.0.wrong" }, { ...item, blocks: [{ type: "html" }] },
      item, { ...item, title: "重复" }, { ...item, id: "second" },
    ]).map(({ id, title }) => [id, title])).toEqual([["notice", "公告"], ["second", "公告"]]);
  });

  it("persists once by ID across versions, but repeats each-startup in a fresh session", async () => {
    const config = parseStartupAnnouncements([
      { ...item, minVersion: "1.0.1a4", maxVersion: "1.0.2" },
      { ...item, id: "repeat", frequency: "each-startup" },
      { ...item, id: "pending" },
    ]);
    const ids = (entries: typeof config) => entries.map(({ id }) => id);
    let { startupQueue, recordShown } = await import("./startupQueue");
    expect(ids(startupQueue(config, "1.0.0"))).toEqual(["repeat", "pending"]);
    const [once, repeat] = startupQueue(config, "1.0.1-alpha.4");
    recordShown(once);
    recordShown(repeat);
    expect(ids(startupQueue(config, "1.0.1-alpha.4"))).toEqual(["pending"]);

    vi.resetModules(); // Launcher document loads again after leaving the IDE.
    ({ startupQueue } = await import("./startupQueue"));
    expect(ids(startupQueue(config, "1.0.1-alpha.4"))).toEqual(["pending"]);

    sessionStorage.clear();
    vi.resetModules(); // New window, same user profile, next matching version.
    ({ startupQueue } = await import("./startupQueue"));
    expect(ids(startupQueue(config, "1.0.2"))).toEqual(["repeat", "pending"]);
  });

  it("keeps the app usable with corrupt or blocked storage", async () => {
    localStorage.setItem("miyin.startup-announcements.seen.v1", "not JSON");
    const config = parseStartupAnnouncements([item]);
    const { startupQueue, recordShown } = await import("./startupQueue");
    expect(startupQueue(config, "1.0.1")).toEqual(config);
    const setItem = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("blocked"); });
    try {
      expect(() => recordShown(config[0])).not.toThrow();
      expect(startupQueue(config, "1.0.1")).toEqual([]);
    } finally {
      setItem.mockRestore();
    }
  });
});
