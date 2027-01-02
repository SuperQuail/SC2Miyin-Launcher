import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";

import type { CampaignTab } from "./CampaignTabView";
import { QuickCastPanel } from "./QuickCastPanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

it("按键独立展开，长列表按页显示并可搜索，收起即卸载明细", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  const tab: CampaignTab = {
    key: "custom/v", slot: "custom", variantId: "v", label: "战役", loading: false, error: null,
    draft: { "Cast/U0": "E" },
    units: Array.from({ length: 1001 }, (_, i) => ({
      id: "U" + i, name: "单位" + i, group: "模组",
      commands: [{ button: "Cast", name: "技能" + i, key: "F,Q", slot: 0 }],
    })),
  };
  const remove = vi.fn();
  const click = async (node: HTMLElement) => {
    await act(async () => {
      node.click();
      // 原生 details 在下一轮事件循环派发 toggle。
      await new Promise((done) => window.setTimeout(done, 0));
    });
  };
  try {
    await act(async () => root.render(
      <QuickCastPanel units={[]} tab={tab} overrides={{}} conflicts={[]} keys={["Q", "E", "Z"]}
        disabled={false} capture={{ isRecording: false, live: "", begin: vi.fn(), cancel: vi.fn() }}
        onRemove={remove} onClear={vi.fn()} />,
    ));
    const [q, e, z] = host.querySelectorAll("summary");
    expect(host.querySelector(".qc-entry")).toBeNull();
    await click(q);
    expect(host.querySelectorAll(".qc-entry")).toHaveLength(30);
    expect(host.textContent).toContain("共 1000 条");
    await click(host.querySelector<HTMLButtonElement>(".ct-plan__pages button:last-child")!);
    expect(host.querySelector(".qc-entry")?.textContent).toContain("单位31");
    const input = host.querySelector("input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "技能999");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    expect(host.querySelector(".qc-entry")?.textContent).toContain("单位999");
    await click(e);
    expect(host.querySelectorAll(".qc-entry")).toHaveLength(2);
    expect(host.textContent).toContain("单位0");
    await click(q);
    await click(e);
    expect(host.querySelector(".qc-entry")).toBeNull();
    await click(z);
    expect(host.textContent).toContain("无对应命令");
    await click(host.querySelector<HTMLButtonElement>('[aria-label="移除 Q"]')!);
    expect(remove).toHaveBeenCalledWith("Q");
    expect(q.parentElement?.hasAttribute("open")).toBe(false);
  } finally {
    await act(async () => root.unmount());
    host.remove();
  }
});
