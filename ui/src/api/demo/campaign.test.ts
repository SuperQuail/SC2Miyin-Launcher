import { existsSync, readFileSync } from "node:fs";

import { beforeEach, describe, expect, it } from "vitest";

import { campaignDemo } from "./campaign";

/** 演示后端也要真的记运行状态，否则卡片永远显示未运行。 */
const fixture = (name: string): unknown =>
  JSON.parse(readFileSync(new URL("../../../../testdata/companion-demo/" + name, import.meta.url), "utf8"));

describe("companion 演示状态", () => {
  it("演示包使用 format 3 与嵌套 companion v1 清单", () => {
    expect(fixture("metadata.json")).toMatchObject({
      miyin: { format: 3, companion: { version: 1, manifest: "package.json" } },
    });
    expect(fixture("package.json")).toMatchObject({
      content: { root: "." },
      launcher: { dir: "panel", ui: "panel" },
      panel: {
        url: "http://127.0.0.1:{port}/index.html",
        health: { path: "/health.json", expect: { ok: true } },
      },
      requirements: { os: [], arch: [], network: false },
    });
    expect(fixture("panel/health.json")).toEqual({ ok: true });
    expect(JSON.stringify(fixture("package.json"))).not.toContain("{root}");
    const root = process.cwd() + "/../testdata/companion-demo/";
    expect(existsSync(root + "Maps")).toBe(true);
    expect(existsSync(root + "Mods")).toBe(true);
    expect(existsSync(root + "panel/index.html")).toBe(true);
  });

  beforeEach(async () => {
    for (const running of await campaignDemo.runningCompanions()) {
      await campaignDemo.stopCompanion(running.campaign_id, running.variant_id);
    }
  });

  it("首次启动、复用与结束都更新 Map", async () => {
    const first = await campaignDemo.openCompanion("wol", "wol-reborn-150");
    expect(first.reused).toBe(false);
    expect(await campaignDemo.runningCompanions()).toEqual([
      expect.objectContaining({ campaign_id: "wol", variant_id: "wol-reborn-150", pid: first.pid }),
    ]);

    const second = await campaignDemo.openCompanion("wol", "wol-reborn-150");
    expect(second).toEqual({ url: first.url, pid: first.pid, reused: true });

    await campaignDemo.stopCompanion("wol", "wol-reborn-150");
    expect(await campaignDemo.runningCompanions()).toEqual([]);
  });
});
