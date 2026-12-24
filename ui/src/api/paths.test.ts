import { describe, expect, it } from "vitest";

import { joinWith } from "./paths";

/**
 * 界面中拼接出的路径需原样交给 Rust 侧 `open`：分隔符错误时 macOS 会得到
 * 名字中携带反斜杠的无效路径（提示「路径不存在」）。Windows 接受任意分隔符，
 * 因此该问题在 Windows 上无法复现。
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
