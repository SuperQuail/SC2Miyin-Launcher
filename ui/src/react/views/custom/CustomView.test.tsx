import { createElement, type MouseEvent as ReactMouseEvent } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { SlotView, Variant } from "../../../api/types";

/**
 * 自制战役页的**接线**测试。
 *
 * 为什么专门测这个：版本卡片会回调 drop（卡片上就有删除按钮）和 menu（右键），
 * 而自制战役页曾经两个都没接 —— 于是「删除」点了没反应（假按钮）、右键也没菜单。
 *
 * 这类 bug **编译过了、类型也过了**（回调是合法的，只是没人听），
 * 单测后端更测不到。只能在挂载之后真的点一下。
 *
 * 没有 @testing-library/react（也不许装），所以自己用 createRoot + act 挂。
 */

const deactivate = vi.fn(async (_args: unknown) => []);
const removeVariant = vi.fn(async (_slot: string, _variantId: string) => true);
const activate = vi.fn(async (_slot: string, _variantId: string | null) => true);

/** 最近一次弹出来的菜单项与回调 —— 省得去翻 mock.calls（那里是 any）。 */
let lastItems: CampaignMenuItem[] | null = null;
let lastPick: ((id: string) => void) | null = null;
const showMenu = vi.fn(
  (_event: ReactMouseEvent, items: CampaignMenuItem[], onPick: (id: string) => void) => {
    lastItems = items;
    lastPick = onPick;
  },
);

vi.mock("../../../api/bridge", () => ({
  api: {
    variantCover: async () => null,
    listVariantVersions: async () => ({ current: { id: "current" } }),
    manageVariantVersion: (args: unknown) => deactivate(args),
    variantMods: async () => [],
  },
}));

import type { CampaignMenuItem } from "../campaigns/host";
import { setLayoutMode } from "../../state/useLayout";
import { CustomView } from "./CustomView";
import type { CustomHost } from "./host";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const variant = {
  id: "scmr",
  name: "SCMR8.0",
  author: null,
  version: "8.0",
  description: null,
  format: "ccm",
  imported_at: 0,
  source: "x.rar",
  map_count: 138,
  mod_count: 4,
  size_bytes: 0,
  target_sub: null,
  cover: null,
  tags: [],
  registration_id: null,
  declared_mods: [],
  doc: null,
} satisfies Variant;

const customSlot = {
  slug: "custom",
  display_name: "自制战役",
  sub_directory: null,
  active: null,
  active_name: null,
  variants: [variant],
  notice: null,
} satisfies SlotView;

function makeHost(overrides?: Partial<CustomHost>): CustomHost {
  return {
    installation: null,
    reveal: () => undefined,
    chooseGameDirectory: () => undefined,
    droppedPackage: null,
    consumeDropped: () => undefined,
    launch: () => undefined,
    openSettings: () => undefined,
    openInstall: () => undefined,
    openInstallFolder: () => undefined,
    slots: [customSlot],
    libraryRoot: "D:\\launcher",
    loading: false,
    busy: false,
    notify: () => undefined,
    bootstrap: () => undefined,
    refresh: () => undefined,
    activate,
    pendingActivation: null,
    confirmActivation: async () => false,
    cancelActivation: () => undefined,
    removeVariant,
    showMenu,
    companions: [],
    companionOpen: () => undefined,
    companionOpenInBrowser: () => undefined,
    companionStop: async () => undefined,
    openCheats: () => undefined,
    ...overrides,
  };
}

const mounted: Array<() => Promise<void>> = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  setLayoutMode("default");
  document.body.innerHTML = "";
});

beforeEach(() => {
  deactivate.mockClear();
  removeVariant.mockClear();
  activate.mockClear();
  showMenu.mockClear();
  lastItems = null;
  lastPick = null;
});

/** 挂一页出来，返回它所在的容器。 */
async function mountView(host: CustomHost): Promise<HTMLElement> {
  const element = document.createElement("div");
  document.body.appendChild(element);
  const root = createRoot(element);
  await act(async () => {
    root.render(createElement(CustomView, host));
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    element.remove();
  });
  return element;
}

/** 在 act 里派发一个鼠标事件。 */
async function fire(target: Element, type: string): Promise<void> {
  await act(async () => {
    target.dispatchEvent(new MouseEvent(type, { bubbles: true }));
  });
}

describe("自制战役页的卡片接线", () => {
  it("卡片上的删除按钮真的会去删（不是假按钮）", async () => {
    const view = await mountView(makeHost());

    const drop = view.querySelector(".variant__drop");
    expect(drop, "应当渲染出一张版本卡片").not.toBeNull();
    await fire(drop as Element, "click");

    expect(document.querySelector(".sheet")).toBeNull();
    expect(removeVariant).not.toHaveBeenCalled();
    const confirm = view.querySelector(".variant__remove-all");
    expect(confirm?.textContent).toBe("删除整个 Mod");
    await fire(confirm as Element, "click");

    expect(removeVariant).toHaveBeenCalledWith("custom", "scmr");
  });

  it("卡片的右键菜单能编辑信息", async () => {
    const view = await mountView(makeHost());

    const card = view.querySelector("article.variant");
    await fire(card as Element, "contextmenu");
    expect((lastItems as CampaignMenuItem[]).some((item) => item.id === "edit")).toBe(true);

    await act(async () => {
      lastPick?.("edit");
    });
    expect(document.body.textContent).toContain("编辑「SCMR8.0」");
  });

  it("卡片的右键菜单能进入管理此 Mod 页", async () => {
    const view = await mountView(makeHost());

    const card = view.querySelector("article.variant");
    await fire(card as Element, "contextmenu");
    expect((lastItems as CampaignMenuItem[]).some((item) => item.id === "manage")).toBe(true);

    await act(async () => {
      lastPick?.("manage");
    });
    expect(document.body.textContent).toContain("基本信息");
    await fire(view.querySelector(".ve-edit") as Element, "click");
    expect(document.body.textContent).toContain("编辑「SCMR8.0」");
  });

  it("卡片的右键菜单能打开导出向导", async () => {
    const view = await mountView(makeHost());

    const card = view.querySelector("article.variant");
    await fire(card as Element, "contextmenu");
    expect((lastItems as CampaignMenuItem[]).some((item) => item.id === "export")).toBe(true);

    await act(async () => {
      lastPick?.("export");
    });
    expect(document.body.textContent).toContain("导出「SCMR8.0」");
    expect(document.body.textContent).toContain("弥音包格式");
  });

  it("卡片的右键真的会弹菜单，可在卡片上取消删除", async () => {
    const view = await mountView(makeHost());

    const card = view.querySelector("article.variant");
    expect(card, "应当渲染出一张版本卡片").not.toBeNull();
    await fire(card as Element, "contextmenu");

    expect(showMenu).toHaveBeenCalledTimes(1);
    expect(lastItems, "右键要给出菜单项").not.toBeNull();
    expect((lastItems as CampaignMenuItem[]).some((item) => item.id === "drop")).toBe(true);

    await act(async () => {
      lastPick?.("drop");
    });
    expect(document.querySelector(".sheet")).toBeNull();
    const cancel = view.querySelector(".variant__removal button");
    await fire(cancel as Element, "click");
    expect(view.querySelector(".variant__removal")).toBeNull();
    expect(removeVariant).not.toHaveBeenCalled();
  });
});


it("停用一部自制战役时保留同槽位的其他战役", async () => {
  const host = makeHost({
    slots: [{ ...customSlot, active: "other", enabled_variants: [variant.id, "other"],
      variants: [variant, { ...variant, id: "other", name: "第二部" }] }],
  });
  const view = await mountView(host);
  const card = view.querySelector("article.variant");
  await fire(card as Element, "contextmenu");
  expect(lastItems?.find((item) => item.id === "toggle")?.label).toBe("停用");
  await act(async () => { lastPick?.("toggle"); });
  expect(deactivate).toHaveBeenCalledExactlyOnceWith({
    slot: "custom", variantId: variant.id, action: { kind: "deactivate" }, expected: "current",
  });
  expect(activate).not.toHaveBeenCalled();
});

describe("自制战役页的枢纽布局", () => {
  it("枢纽样式渲染新版卡片，详情、启用、卸载照常接线", async () => {
    setLayoutMode("hub");
    const view = await mountView(makeHost());
    expect(view.querySelector(".variant")).toBeNull();
    const card = view.querySelector("article.hub-vcard");
    expect(card, "应当渲染出一张枢纽样式卡片").not.toBeNull();

    await act(async () => {
      (card as Element)
        .querySelector(".hub-vcard__pick")
        ?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    expect(document.querySelector(".hub-sheet .campaigns-custom")).not.toBeNull();

    const enable = [...(card as Element).querySelectorAll("button")].find(
      (button) => button.textContent?.trim() === "启用",
    );
    await fire(enable as Element, "click");
    expect(activate).toHaveBeenCalledWith("custom", "scmr");

    const drop = [...(card as Element).querySelectorAll("button")].find(
      (button) => button.textContent?.trim() === "卸载",
    );
    await fire(drop as Element, "click");
    expect(document.querySelector(".sheet"), "卸载仍要先确认").not.toBeNull();
  });

  it("枢纽布局下的右键菜单照常可用", async () => {
    setLayoutMode("hub");
    const view = await mountView(makeHost());
    const card = view.querySelector("article.hub-vcard");
    await fire(card as Element, "contextmenu");
    expect((lastItems as CampaignMenuItem[]).some((item) => item.id === "drop")).toBe(true);
  });
});
