import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useKeyCapture } from "./useKeyCapture";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

type Capture = ReturnType<typeof useKeyCapture>;
const mounted: Array<() => Promise<void>> = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function setup() {
  const onCommit = vi.fn();
  const onCancel = vi.fn();
  let capture: Capture | null = null;
  function Harness() {
    capture = useKeyCapture(onCommit, onCancel);
    return null;
  }
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(Harness));
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  return { capture: capture!, onCommit, onCancel };
}

function press(code: string, key: string, down: boolean) {
  return new KeyboardEvent(down ? "keydown" : "keyup", {
    code,
    key,
    bubbles: true,
    cancelable: true,
  });
}

describe("录制快捷键", () => {
  it("Esc 作为快捷键被记录并提交，不触发取消，也不冒泡到弹窗", async () => {
    const { capture, onCommit, onCancel } = await setup();
    const bubble = vi.fn();
    document.addEventListener("keydown", bubble);
    try {
      await act(async () => {
        capture.begin();
      });
      await act(async () => {
        window.dispatchEvent(press("Escape", "Escape", true));
        window.dispatchEvent(press("Escape", "Escape", false));
        await new Promise((resolve) => setTimeout(resolve, 10));
      });
      expect(onCommit).toHaveBeenCalledExactlyOnceWith("Esc");
      expect(onCancel).not.toHaveBeenCalled();
      expect(bubble).not.toHaveBeenCalled();
    } finally {
      document.removeEventListener("keydown", bubble);
    }
  });

  it("Ctrl+K 在所有按键松开后提交 Ctrl+K", async () => {
    const { capture, onCommit } = await setup();
    await act(async () => {
      capture.begin();
    });
    await act(async () => {
      window.dispatchEvent(press("ControlLeft", "Control", true));
      window.dispatchEvent(press("KeyK", "k", true));
      window.dispatchEvent(press("KeyK", "k", false));
      await new Promise((resolve) => setTimeout(resolve, 10));
    });
    expect(onCommit).not.toHaveBeenCalled();
    await act(async () => {
      window.dispatchEvent(press("ControlLeft", "Control", false));
      await new Promise((resolve) => setTimeout(resolve, 10));
    });
    expect(onCommit).toHaveBeenCalledExactlyOnceWith("Ctrl+K");
  });

  it("只按修饰键不提交；取消按钮仍可退出", async () => {
    const { capture, onCommit, onCancel } = await setup();
    await act(async () => {
      capture.begin();
    });
    await act(async () => {
      window.dispatchEvent(press("ShiftLeft", "Shift", true));
      window.dispatchEvent(press("ShiftLeft", "Shift", false));
      await new Promise((resolve) => setTimeout(resolve, 10));
    });
    expect(onCommit).not.toHaveBeenCalled();
    await act(async () => {
      capture.cancel();
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
