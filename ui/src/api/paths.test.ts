import { describe, expect, it } from "vitest";

import { joinWith } from "./paths";

/**
 * 界面里拼出来的路径要原样交给 Rust 去 `open` —— 分隔符错了，mac 上得到的是
 * 一个名字里带反斜杠的假路径（"路径不存在"），Windows 上倒是什么都能开，
 * 所以这个问题在 Windows 上永远测不出来。
 */
describe("joinWith", () => {
  it("mac：用 / 拼", () => {
    expect(joinWith("/", "/Applications/StarCraft II", "Mods")).toBe(
      "/Applications/StarCraft II/Mods",
    );
  });

  it("Windows：用 \\ 拼，多段都拼上", () => {
    expect(joinWith("\\", "D:\\SC2", "campaigns", "wolves", "v3")).toBe(
      "D:\\SC2\\campaigns\\wolves\\v3",
    );
  });

  it("空段跳过，不留下多余分隔符", () => {
    expect(joinWith("/", "/Users/a", "", "Mods")).toBe("/Users/a/Mods");
    expect(joinWith("/", "")).toBe("");
  });
});
