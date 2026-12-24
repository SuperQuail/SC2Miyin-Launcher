import { describe, expect, it } from "vitest";

import type { PlatformCapabilities, ToolStatus } from "../../api/types";
import { canElevate, canHostNativeLauncher, canSelfUpdate, toolUnsupportedLabel } from "./useCapabilities";

const windowsCaps: PlatformCapabilities = {
  os: "windows",
  privileged_worker: true,
  native_launcher: true,
  sevenzip_file_manager: true,
  self_update: true,
  battle_net: true,
};

const macCaps: PlatformCapabilities = { ...windowsCaps, os: "macos", privileged_worker: false, native_launcher: false, sevenzip_file_manager: false };
// 应用内更新在两个平台均支持（macOS 替换 .app 包，见 docs/macos-port.md §2.5）
const otherCaps: PlatformCapabilities = { ...windowsCaps, os: "other", self_update: false };

function tool(partial: Partial<ToolStatus>): ToolStatus {
  return {
    id: "sc2diff",
    name: "SC2Diff",
    about: "",
    repo: "",
    installed: false,
    version: null,
    path: null,
    size_bytes: 0,
    auto_failed: false,
    auto_error: null,
    supported: true,
    unsupported_reason: null,
    ...partial,
  };
}

describe("useCapabilities helpers", () => {
  it("能力表尚未读取时按可用处理（避免入口闪现后消失）", () => {
    expect(canHostNativeLauncher(null)).toBe(true);
    expect(canElevate(null)).toBe(true);
    expect(canSelfUpdate(null)).toBe(true);
  });

  it("macOS 能力表关闭 Windows 专属入口", () => {
    expect(canHostNativeLauncher(macCaps)).toBe(false);
    expect(canElevate(macCaps)).toBe(false);
    // 应用内更新在 macOS 上同样可用（下载 zip → 替换 .app → 重启）
    expect(canSelfUpdate(macCaps)).toBe(true);
    expect(canHostNativeLauncher(windowsCaps)).toBe(true);
    expect(canElevate(windowsCaps)).toBe(true);
    expect(canSelfUpdate(windowsCaps)).toBe(true);
  });

  it("不支持应用内更新的平台隐藏安装入口", () => {
    expect(canSelfUpdate(otherCaps)).toBe(false);
  });

  it("支持的工具不返回「不支持」文案", () => {
    expect(toolUnsupportedLabel(tool({}))).toBeNull();
    expect(toolUnsupportedLabel(tool({ supported: false, unsupported_reason: "SC2Diff 只提供 Windows 构建" }))).toBe(
      "不支持：SC2Diff 只提供 Windows 构建",
    );
    // reason 缺失时也须返回可读文案
    expect(toolUnsupportedLabel(tool({ supported: false, unsupported_reason: null }))).toBe("不支持：当前平台没有可用构建");
  });
});
