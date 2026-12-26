import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Variant } from "../../../../api/types";
import { DeleteVariantSheet } from "./DeleteVariantSheet";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const variant: Variant = {
  id: "v1", name: "自制战役", author: null, version: null, description: null, format: "plain",
  imported_at: 0, source: null, map_count: 1, mod_count: 0, size_bytes: 1, target_sub: null,
  cover: null, tags: [], registration_id: null, declared_mods: [], doc: null,
};

const mounted: (() => Promise<void>)[] = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function mount() {
  const onClose = vi.fn();
  const onConfirm = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(DeleteVariantSheet, { variant, onClose, onConfirm }));
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  const group = host.querySelector<HTMLDivElement>("[role=group]");
  const buttons = [...group!.querySelectorAll<HTMLButtonElement>("button")];
  return { onClose, onConfirm, group: group!, cancel: buttons[0], removeAll: buttons[1] };
}

describe("整组删除的就地确认框", () => {
  it("WebKit 下点自己的按钮：先失焦（relatedTarget 为 null）也不会收起，click 能删", async () => {
    const { onClose, onConfirm, cancel, removeAll } = await mount();
    expect(document.activeElement, "打开后焦点应在「取消」上").toBe(cancel);

    // WebKit 的真实事件序列：鼠标按下时焦点离开「取消」但 button 不接焦点，relatedTarget 是 null
    await act(async () => {
      cancel.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: null }));
      cancel.blur();
    });
    expect(onClose, "失焦不能被当成点到外面").not.toHaveBeenCalled();
    expect(document.querySelector("[role=group]"), "确认框不该被收起").toBeTruthy();

    await act(async () => {
      removeAll.click();
    });
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("点到确认框外面才收起", async () => {
    const { onClose } = await mount();
    const outside = document.createElement("button");
    document.body.appendChild(outside);
    await act(async () => {
      outside.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("键盘把焦点移到外面收起；Esc 也收起", async () => {
    const { onClose } = await mount();
    const outside = document.createElement("input");
    document.body.appendChild(outside);
    await act(async () => {
      outside.focus();
    });
    expect(onClose).toHaveBeenCalledTimes(1);

    const second = await mount();
    await act(async () => {
      second.group.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(second.onClose).toHaveBeenCalledTimes(1);
  });
});
