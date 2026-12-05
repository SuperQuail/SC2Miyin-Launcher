import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Variant } from "../../../api/types";

/**
 * 自制战役信息条上的「更新战役包」接线。
 *
 * 链路是 native 选择框 → 确认框 → 写库，任何一段没接上都会变成假按钮；
 * 类型和编译都看不出来，只能挂载之后真点。
 */

const pickPackage = vi.fn<() => Promise<string | null>>();
const updateVariantFromPackage = vi.fn<
  (_slot: string, _variantId: string | null, _path: string) => Promise<unknown>
>();
const refresh = vi.fn();
const notify = vi.fn();

vi.mock("../../../api/bridge", () => ({
  api: {
    variantMaps: async () => [],
    variantMods: async () => [],
    mainMapChoice: async () => ({ path: null, automatic: false, warning: null }),
    variantDoc: async () => null,
    variantCover: async () => null,
    pickPackage: () => pickPackage(),
    updateVariantFromPackage: (slot: string, variantId: string | null, path: string) =>
      updateVariantFromPackage(slot, variantId, path),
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
  pickPackage.mockReset();
  updateVariantFromPackage.mockReset();
  updateVariantFromPackage.mockResolvedValue({ variant, addedMods: [], warnings: [] });
  refresh.mockReset();
  notify.mockReset();
});

/** 挂出面板；数据读取都是上面的空 mock，挂载就绪后返回容器。 */
async function mountPanel(): Promise<HTMLElement> {
  const element = document.createElement("div");
  document.body.appendChild(element);
  const root = createRoot(element);
  await act(async () => {
    root.render(
      createElement(CustomCampaignPanel, {
        slot: "custom",
        variant,
        active: false,
        refresh,
        notify,
        showMenu: () => undefined,
        onOpenDoc: () => undefined,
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

it("选包 → 确认 → 用正确的参数更新，并刷新、提示", async () => {
  pickPackage.mockResolvedValue("D:\\pkg\\kill.zip");
  const panel = await mountPanel();

  await click(buttonByText(panel, "更新战役包"));
  expect(pickPackage).toHaveBeenCalledTimes(1);
  expect(document.body.textContent).toContain("覆盖当前版本的文件");
  expect(document.body.textContent).toContain(".miyin-data");

  await click(buttonByText(document.body, "覆盖更新"));

  expect(updateVariantFromPackage).toHaveBeenCalledWith("custom", "kill", "D:\\pkg\\kill.zip");
  expect(refresh).toHaveBeenCalledTimes(1);
  expect(notify).toHaveBeenCalledWith("success", "已更新「杀戮际霸」");
});

it("取消选包不弹确认框，也不报错", async () => {
  pickPackage.mockResolvedValue(null);
  const panel = await mountPanel();

  await click(buttonByText(panel, "更新战役包"));

  expect(document.querySelector(".sheet")).toBeNull();
  expect(updateVariantFromPackage).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

it("更新失败只提示错误，不抛异常", async () => {
  pickPackage.mockResolvedValue("D:\\pkg\\locked.zip");
  updateVariantFromPackage.mockRejectedValue(new Error("压缩包需要密码"));
  const panel = await mountPanel();

  await click(buttonByText(panel, "更新战役包"));
  await click(buttonByText(document.body, "覆盖更新"));

  expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("压缩包需要密码"));
  expect(refresh).not.toHaveBeenCalled();
});
