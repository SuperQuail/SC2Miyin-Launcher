import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Installation, SlotView, Variant } from "../../../api/types";
import type { CampaignsHost } from "./host";
import { setLayoutMode } from "../../state/useLayout";

const launch = vi.fn((_slot?: string) => undefined);
const activate = vi.fn(async (_slot: string, _variantId: string | null) => true);

vi.mock("../../../api/bridge", () => ({
  api: {
    listScnexusCampaigns: async () => [],
    saveIsolation: async () => ({ enabled: true, assignments: {} }),
    latestSc2Video: async () => null,
    variantCover: async () => null,
  },
}));

import { CampaignsView } from "./CampaignsView";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const variant = {
  id: "wol-reborn",
  name: "自由之翼：重生",
  author: "SomeCreator",
  version: "1.4.2",
  description: null,
  format: "miyin",
  imported_at: 0,
  source: null,
  map_count: 32,
  mod_count: 0,
  size_bytes: 1024,
  target_sub: null,
  cover: null,
  tags: [],
  registration_id: null,
  declared_mods: [],
  doc: null,
} satisfies Variant;

const installation = {
  root: "D:\\Game\\BLZ\\StarCraft II",
  source: "registry",
  version: "5.0.16.97579",
  build: 97579,
  branch: "cn",
  executable: "StarCraft II.exe",
  switcher: null,
  editor: null,
  versions_root: "",
  maps_root: "",
  mods_root: "",
  interfaces_root: "",
  custom_campaigns_root: "",
  campaign_maps_root: "",
  documents_root: null,
  user_maps_root: null,
  banks_root: null,
  arcade_banks_root: null,
} satisfies Installation;

const slots: SlotView[] = [
  {
    slug: "wol",
    display_name: "自由之翼",
    sub_directory: "WoL",
    variants: [variant],
    active: variant.id,
    active_name: variant.name,
    enabled_variants: [variant.id],
    notice: null,
  },
  {
    slug: "hots",
    display_name: "虫群之心",
    sub_directory: "Swarm",
    variants: [],
    active: null,
    active_name: null,
    enabled_variants: [],
    notice: null,
  },
  {
    slug: "lotv",
    display_name: "虚空之遗",
    sub_directory: "Void",
    variants: [],
    active: null,
    active_name: null,
    enabled_variants: [],
    notice: null,
  },
  {
    slug: "nova",
    display_name: "诺娃隐秘行动",
    sub_directory: "Nova",
    variants: [],
    active: null,
    active_name: null,
    enabled_variants: [],
    notice: null,
  },
];

function makeHost(overrides?: Partial<CampaignsHost>): CampaignsHost {
  const noop = () => undefined;
  return {
    launch,
    activate,
    removeVariant: async () => true,
    refresh: noop,
    pendingActivation: null,
    confirmActivation: async () => false,
    cancelActivation: noop,
    openCheats: noop,
    openSettings: noop,
    openInstall: noop,
    openInstallFolder: noop,
    installation,
    slots,
    libraryRoot: "D:\\library",
    loading: false,
    busy: false,
    droppedPackage: null,
    consumeDropped: noop,
    notify: noop,
    reveal: noop,
    bootstrap: noop,
    chooseGameDirectory: noop,
    showMenu: noop,
    companions: [],
    companionOpen: noop,
    companionOpenInBrowser: noop,
    companionStop: async () => undefined,
    ...overrides,
  };
}

const mounted: Array<() => Promise<void>> = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  setLayoutMode("default");
  document.body.innerHTML = "";
  launch.mockClear();
  activate.mockClear();
});

async function mountCampaigns(host: CampaignsHost): Promise<HTMLElement> {
  const element = document.createElement("div");
  document.body.appendChild(element);
  const root = createRoot(element);
  await act(async () => {
    root.render(createElement(CampaignsView, host));
  });
  mounted.push(async () => {
    await act(async () => root.unmount());
    element.remove();
  });
  return element;
}

async function click(target: Element | null): Promise<void> {
  expect(target).not.toBeNull();
  await act(async () => {
    target?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
}

describe("战役页的枢纽布局", () => {
  it("总览是四张战役卡，开始游戏按已启用战役启动", async () => {
    setLayoutMode("hub");
    const view = await mountCampaigns(makeHost());
    expect(view.querySelectorAll(".hub-campaign-card")).toHaveLength(4);
    expect(
      [...view.querySelectorAll(".hub-campaign-card__title")].map((item) => item.textContent),
    ).toEqual(["自由之翼", "虫群之心", "虚空之遗", "诺娃隐秘行动"]);
    expect(view.querySelector(".hub-campaign-card__name")?.textContent).toBe("自由之翼：重生");

    await click(view.querySelector(".hub-launch .btn"));
    expect(launch).not.toHaveBeenCalled();
    await click(document.querySelector(".campaign-launch button"));
    expect(launch).toHaveBeenCalledWith("wol");
  });

  it("还原原版走激活动作；管理改版进入该战役的改版视图", async () => {
    setLayoutMode("hub");
    const view = await mountCampaigns(makeHost());

    const restore = [...view.querySelectorAll("button")].find(
      (button) => button.textContent?.trim() === "还原原版",
    );
    await click(restore as Element | null);
    expect(activate).toHaveBeenCalledWith("wol", null);

    const manage = [...view.querySelectorAll("button")].find(
      (button) => button.textContent?.trim() === "管理改版",
    );
    await click(manage as Element | null);
    expect(view.querySelector(".campaigns-menu")).not.toBeNull();
    expect(view.querySelectorAll(".hub-cat-tabs .hub-tab")).toHaveLength(4);
  });
});
