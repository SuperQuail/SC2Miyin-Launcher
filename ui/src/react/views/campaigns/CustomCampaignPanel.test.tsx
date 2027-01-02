import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Variant } from "../../../api/types";

/** 版本历史由统一管理入口负责，面板不提供直接覆盖的入口。 */
const manage = vi.fn();
const refresh = vi.fn();
const notify = vi.fn();

vi.mock("../../../api/bridge", () => ({
  api: {
    variantMaps: async () => [],
    variantMods: async () => [],
    mainMapChoice: async () => ({ path: null, automatic: false, warning: null }),
    variantDoc: async () => null,
    variantCover: async () => null,
  },
}));
vi.mock("../../state/usePermission", () => ({
  usePermissionGate: () => ({ run: (action: () => Promise<unknown>) => action() }),
}));

import { CustomCampaignPanel } from "./CustomCampaignPanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const variant = {
  id: "kill",
  name: "杀戮际霸",
  author: null,
  version: "1.0",
  description: null,
  format: "ccm",
  imported_at: 0,
  source: "kill.zip",
  map_count: 83,
  mod_count: 0,
  size_bytes: 0,
  target_sub: null,
  cover: null,
  tags: [],
  registration_id: null,
  declared_mods: [],
  doc: null,
} satisfies Variant;

const mounted: Array<() => Promise<void>> = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

beforeEach(() => {
  manage.mockReset();
  refresh.mockReset();
  notify.mockReset();
});

/** 挂出面板；数据读取都是上面的空 mock，挂载就绪后返回容器。 */
async function mountPanel(companion?: Variant["companion"], active = false): Promise<HTMLElement> {
  const element = document.createElement("div");
  document.body.appendChild(element);
  const root = createRoot(element);
  await act(async () => {
    root.render(
      createElement(CustomCampaignPanel, {
        slot: "custom",
        variant: { ...variant, companion },
        active,
        refresh,
        notify,
        showMenu: () => undefined,
        onOpenDoc: () => undefined,
        onManage: manage,
      }),
    );
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    element.remove();
  });
  return element;
}

function buttonByText(root: ParentNode, text: string): HTMLButtonElement | undefined {
  return [...root.querySelectorAll("button")].find(
    (button) => button.textContent?.trim() === text,
  ) as HTMLButtonElement | undefined;
}

async function click(target: Element | undefined): Promise<void> {
  expect(target, "按钮应当渲染出来").not.toBeUndefined();
  await act(async () => {
    target?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
}

it("点击管理此 Mod 进入统一管理页，保留当前游戏内容", async () => {
  const panel = await mountPanel();
  expect(buttonByText(panel, "更新战役包")).toBeUndefined();
  expect(buttonByText(panel, "回退版本")).toBeUndefined();
  await click(buttonByText(panel, "管理此 Mod"));
  expect(manage).toHaveBeenCalledOnce();
  expect(refresh).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

it.each([
  { kind: "Web 面板", companion: { panel: true }, active: true },
  { kind: "原生启动器", companion: { panel: false, exe: "launcher.exe" }, active: false },
])("自带启动器时只显示对应入口，不要求设置主地图（$kind）", async ({ companion, active }) => {
  const panel = await mountPanel({ version: 1, manifest: "package.json", ...companion }, active);
  expect(buttonByText(panel, "启动")).toBeUndefined();
  expect(buttonByText(panel, "启动启动器")?.disabled).toBe(!active);
  expect(panel.textContent).not.toContain("尚未设置主地图");
});

it.each([null, { version: 1, manifest: "package.json", panel: false }])(
  "没有自带启动器入口时保留启动按钮和主地图提示（%j）",
  async (companion) => {
    const panel = await mountPanel(companion);
    expect(buttonByText(panel, "启动")).toBeDefined();
    expect(buttonByText(panel, "启动启动器")).toBeUndefined();
    expect(panel.textContent).toContain("尚未设置主地图");
  },
);
