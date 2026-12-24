// 平台能力（docs/macos-port.md §2.12 / §6）：bootstrap 时向后端获取一次，
// 各入口按能力隐藏或禁用，避免各组件自行判断平台。
//
// `null` 表示尚未读取（或读取失败）。消费方统一使用 `can*` 辅助函数：
// 未读到时按「可用」处理，保持 Windows 上的现有行为，避免按钮闪现后消失。
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

import { api } from "../../api/bridge";
import type { PlatformCapabilities, ToolStatus } from "../../api/types";

const CapabilitiesContext = createContext<PlatformCapabilities | null>(null);

/** 供外壳使用：获取一次能力并挂载到 context。失败时保持 null（各入口按可用处理）。 */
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
        // 读取失败时忽略：界面按「全能力」渲染，真实后端拒绝时由命令层报错
      });
    return () => {
      alive = false;
    };
  }, []);

  return <CapabilitiesContext.Provider value={capabilities}>{children}</CapabilitiesContext.Provider>;
}

/** 读取当前平台能力；尚未读取时为 null。 */
export function useCapabilities(): PlatformCapabilities | null {
  return useContext(CapabilitiesContext);
}

/**
 * 是否可以把战役自带的启动器托管到本程序窗口。
 * `caps == null`（尚未读取）按可用处理：Windows 上能力表会立即到达，避免入口闪现后消失。
 */
export function canHostNativeLauncher(caps: PlatformCapabilities | null): boolean {
  return caps?.native_launcher !== false;
}

/** 是否可以启动管理员助手（提权重放）。 */
export function canElevate(caps: PlatformCapabilities | null): boolean {
  return caps?.privileged_worker !== false;
}

/** 是否支持应用内自动更新。 */
export function canSelfUpdate(caps: PlatformCapabilities | null): boolean {
  return caps?.self_update !== false;
}

/** 工具在当前平台不支持时的展示文案；支持时返回 null。 */
export function toolUnsupportedLabel(tool: ToolStatus): string | null {
  if (tool.supported !== false) return null;
  return "不支持：" + (tool.unsupported_reason ?? "当前平台没有可用构建");
}
