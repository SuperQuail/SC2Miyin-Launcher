import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";
import type { CompanionInfo } from "../../api/types";

export function hasCompanionPanel(companion: CompanionInfo): boolean {
  // 老索引只有 exe 时按纯原生启动器处理。
  return companion.panel ?? !companion.exe;
}

export function usesNativeLauncherOverride(companion?: CompanionInfo | null): boolean {
  return Boolean(companion?.exe && companion.launch === "custom-launcher");
}

/** 版本卡片的主入口：web 控制面板，或独立进程启动的 exe 启动器。 */
export function defaultCompanionLauncher(companion: CompanionInfo): "exe" | "web" | null {
  if (usesNativeLauncherOverride(companion)) return "exe";
  if (hasCompanionPanel(companion)) return "web";
  return companion.exe ? "exe" : null;
}

export function companionPanelIssue(companion: CompanionInfo): string | undefined {
  const error = companion.error?.trim();
  if (error) return error;
  if (companion.version === 1) return undefined;
  return companion.version == null
    ? "控制面板声明缺少契约版本（当前支持 v1）"
    : `控制面板契约版本为 v${companion.version}，当前仅支持 v1`;
}

/**
 * 在启动器里打开某个版本的控制面板。
 *
 * 后端已经在跑就直接复用（不重启、端口不变）；窗口由 Rust 侧建，已经开过就唤回
 * （页面留在后台，不重新加载）。窗口建不出来时退回系统浏览器；
 * 两条路都不通才结束刚启动的后端 —— 复用中的后端不动，用户可能还想从别处用它。
 */
export async function openCompanionPanel(
  notify: (kind: "info" | "error", text: string) => void,
  campaignId: string,
  variantId: string,
): Promise<void> {
  try {
    const launch = await api.openCompanion(campaignId, variantId);
    try {
      await api.showCompanion(campaignId, variantId);
    } catch (error) {
      const reason = errorText(error);
      try {
        await api.openUrl(launch.url);
        notify("info", `控制面板窗口创建失败（${reason}），已改用系统浏览器打开。`);
      } catch {
        if (!launch.reused) {
          await api.stopCompanion(campaignId, variantId).catch(() => undefined);
        }
        throw new Error(`控制面板窗口创建失败（${reason}），且无法通过系统浏览器打开控制面板。`);
      }
    }
  } catch (error) {
    notify("error", errorText(error));
  }
}
