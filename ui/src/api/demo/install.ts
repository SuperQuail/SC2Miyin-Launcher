// 演示后端：可选外部工具。
import type { LauncherApi, SevenZipStatus, ToolEnsure, ToolStatus } from "../types";

import { delay } from "./fixtures";

export const installDemo = {
  ensureTool: () => delay({ id: "sc2diff", name: "SC2Diff", ready: false, action: "skipped", error: null, message: null } as ToolEnsure),
  listTools: () =>
    delay([
      {
        id: "sc2diff",
        name: "SC2Diff",
        about: "对地图与模组做语义 diff 与版本控制，模组的「只存差异」依赖此工具",
        repo: "SuperQuail/SC2Diff",
        installed: false,
        version: null,
        path: null,
        size_bytes: 0,
        auto_failed: false,
        auto_error: null,
        supported: true,
        unsupported_reason: null,
      },
    ]),
  toolReleases: () =>
    delay([
      {
        version: "0.1.0a2",
        tag: "v0.1.0a2",
        published_at: "2026-10-08T05:21:12Z",
        prerelease: true,
        download_url: "https://example.invalid/sc2diff.exe",
        size: 1_410_000,
        has_asset: true,
      },
    ]),
  installTool: () =>
    delay({
      id: "sc2diff",
      name: "SC2Diff",
      about: "演示",
      repo: "SuperQuail/SC2Diff",
      installed: true,
      version: "0.1.0a2",
      path: "D:\\demo\\sc2diff.exe",
      size_bytes: 1_410_000,
      auto_failed: false,
      auto_error: null,
      supported: true,
      unsupported_reason: null,
    } as ToolStatus),
  uninstallTool: () => delay(undefined),
  openToolRepo: () => delay(undefined),
  installMiyinCursor: () =>
    delay("演示模式：已模拟安装「Miyin Crimson Air v0.1.0」鼠标指针（17 项光标）。"),
  diagnoseSevenZip: () =>
    delay({
      ok: true,
      checks: [
        "当前可用：D:\\demo\\miyin_launcher_data\\tools\\7zip-2409-cli\\7z.exe",
        "D:\\demo\\miyin_launcher_data\\tools\\7zip-2409-cli：就绪",
        "日志：D:\\demo\\miyin_launcher_data\\logs\\sevenzip.log",
      ],
      console: "D:\\demo\\miyin_launcher_data\\tools\\7zip-2409-cli\\7z.exe",
      file_manager: false,
    } as SevenZipStatus),
  repairSevenZip: () =>
    delay({ ok: true, checks: ["当前可用：演示模式"], console: null, file_manager: false } as SevenZipStatus),
  // 演示模式不执行真实挂载，因此没有启动挂载警告
  takeMountWarnings: () => delay([]),
} satisfies Partial<LauncherApi>;
