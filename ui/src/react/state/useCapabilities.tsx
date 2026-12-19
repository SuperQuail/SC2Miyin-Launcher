// 平台能力（docs/macos-port.md §2.12 / §6）：bootstrap 时向后端取一次，
// 各入口按能力隐藏或禁用 —— 而不是每个组件自己猜平台。
//
// `null` = 还没读到（或读失败）。消费方一律走 `can*` 辅助函数：
// 没读到时按「可用」对待，保持 Windows 上的现有行为，不让按钮闪没。
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

import { api } from "../../api/bridge";
import type { PlatformCapabilities, ToolStatus } from "../../api/types";

const CapabilitiesContext = createContext<PlatformCapabilities | null>(null);

/** 外壳用：取一次能力并挂进 context。失败时留在 null（各入口按可用处理）。 */
export function CapabilitiesProvider({ children }: { children: ReactNode }) {
  const [capabilities, setCapabilities] = useState<PlatformCapabilities | null>(null);

  useEffect(() => {
    let alive = true;
    api
      .platformCapabilities()
      .then((value) => {
        if (alive) setCapabilities(value);
      })
      .catch(() => {
        // 读不到就算了：界面按「全能力」渲染，真实后端拒绝时命令层还会兜底报错
      });
    return () => {
      alive = false;
    };
  }, []);

  return <CapabilitiesContext.Provider value={capabilities}>{children}</CapabilitiesContext.Provider>;
}

/** 读当前平台能力；还没读到就是 null。 */
export function useCapabilities(): PlatformCapabilities | null {
  return useContext(CapabilitiesContext);
}

/**
 * 能不能把战役自带启动器托管进我们的窗口。
 * `caps == null`（还没读到）按可用对待：Windows 上能力表一到就位，不该闪没入口。
 */
export function canHostNativeLauncher(caps: PlatformCapabilities | null): boolean {
  return caps?.native_launcher !== false;
}

/** 能不能拉起管理员助手（提权重放）。 */
export function canElevate(caps: PlatformCapabilities | null): boolean {
  return caps?.privileged_worker !== false;
}

/** 能不能应用内自动更新。 */
export function canSelfUpdate(caps: PlatformCapabilities | null): boolean {
  return caps?.self_update !== false;
}

/** 工具在当前平台不支持时的展示文案；支持时返回 null。 */
export function toolUnsupportedLabel(tool: ToolStatus): string | null {
  if (tool.supported !== false) return null;
  return "不支持：" + (tool.unsupported_reason ?? "当前平台没有可用构建");
}
