import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { SlotView, Variant } from "../../api/types";
import { VariantCard } from "./VariantCard";

vi.mock("../../api/bridge", () => ({ api: { variantCover: async () => null } }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const slot: SlotView = {
  slug: "custom",
  display_name: "自制战役",
  sub_directory: null,
  variants: [],
  active: "v1",
  active_name: "演示",
  notice: null,
};
const variant: Variant = {
  id: "v1",
  name: "演示",
  author: null,
  version: "1",
  description: null,
  format: "miyin",
  imported_at: 0,
  source: null,
  map_count: 1,
  mod_count: 0,
  size_bytes: 1,
  target_sub: null,
  cover: null,
  tags: [],
  registration_id: null,
  declared_mods: [],
  doc: null,
  companion: { version: 1, manifest: "package.json" },
};

const mounted: Array<() => Promise<void>> = [];
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function mount(companion: Variant["companion"]): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(
      createElement(VariantCard, {
        slot,
        variant: { ...variant, companion },
        active: true,
        selected: false,
        onPick: () => undefined,
        onActivate: () => undefined,
        onDrop: () => undefined,
        onMenu: () => undefined,
        notify: vi.fn(),
        onCompanion: vi.fn(),
        onCompanionBrowser: vi.fn(),
      }),
    );
  });
  mounted.push(async () => {
    await act(async () => root.unmount());
    host.remove();
  });
  return host;
}

describe("控制面板不可用原因", () => {
  it("静态预检失败时入口保持可点，并显示原因", async () => {
    const host = await mount({ version: 1, manifest: null, error: "清单不存在" });
    const primary = host.querySelector<HTMLButtonElement>(".variant__cover .companion-launcher__primary")!;
    const more = host.querySelector<HTMLButtonElement>(".companion-launcher__more")!;
    expect(primary.disabled).toBe(false);
    expect(primary.title).toBe("清单不存在");
    await act(async () => more.click());
    expect(document.querySelector('[role="menu"]')?.textContent).toContain("清单不存在");
    expect(document.querySelector('[role="menuitem"]')?.textContent).toBe("在浏览器中打开");
    expect(host.querySelector(".variant__body")?.textContent).not.toContain("清单不存在");
    await act(async () => {
      document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(document.querySelector('[role="menu"]')).toBeNull();
    expect(document.activeElement).toBe(more);
  });

  it("契约版本不是 v1 时入口保持可点并说明支持的版本", async () => {
    const host = await mount({ version: 2, manifest: "package.json", error: null });
    const button = host.querySelector<HTMLButtonElement>(".variant__cover .companion-launcher__primary");
    expect(button?.disabled).toBe(false);
    expect(button?.title).toContain("仅支持 v1");
    expect(button?.title).toContain("v2");
  });

  it("可用的 v1 面板保持可点击", async () => {
    const host = await mount({ version: 1, manifest: "package.json" });
    const button = host.querySelector<HTMLButtonElement>(".variant__cover .companion-launcher__primary");
    expect(button?.disabled).toBe(false);
    expect(button?.title).toBe("");
  });
});
