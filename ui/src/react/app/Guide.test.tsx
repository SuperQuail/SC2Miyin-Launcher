import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";

import type { ViewId } from "../lib/router";
import { Guide } from "./Guide";

function Demo({ paused }: { paused: boolean }) {
  const [view, setView] = useState<ViewId>("campaigns");
  return <>
    <div className="tabs"><button data-view={view}>{view}</button></div>
    <Guide paused={paused} view={view} go={setView} />
  </>;
}

it.each([false, true])("暂停后从原步骤继续，读写本地存储受限时仍可完成引导（%s）", blocked => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  localStorage.removeItem("miyin.guide.complete");
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  if (blocked) {
    const fail = () => { throw new Error("blocked"); };
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(fail);
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(fail);
  }
  const render = (paused: boolean) => act(() => root.render(<Demo paused={paused} />));
  try {
    render(false);
    for (let i = 1; i <= 8; i++) {
      if (i === 4) {
        render(true);
        expect(host.querySelector(".tour, .tour-target")).toBeNull();
        render(false);
      }
      expect(host.querySelector(".tour")?.textContent).toContain(i + " / 8");
      expect(host.querySelectorAll(".tour-target")).toHaveLength(1);
      act(() => host.querySelector<HTMLButtonElement>(".tour .btn-primary")!.click());
    }
    expect(host.querySelector(".tour, .tour-target")).toBeNull();
    expect(host.querySelector(".tabs button")?.textContent).toBe("campaigns");
    if (!blocked) {
      act(() => root.render(null));
      render(false);
      expect(host.querySelector(".tour")).toBeNull();
    }
  } finally {
    act(() => root.unmount());
    host.remove();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    localStorage.removeItem("miyin.guide.complete");
  }
});
