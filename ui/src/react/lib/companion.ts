import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";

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
        notify("info", `面板窗口创建失败（${reason}），已改用系统浏览器打开。`);
      } catch {
        if (!launch.reused) {
          await api.stopCompanion(campaignId, variantId).catch(() => undefined);
        }
        throw new Error(`面板窗口创建失败（${reason}），系统浏览器也无法打开。`);
      }
    }
  } catch (error) {
    notify("error", errorText(error));
  }
}
