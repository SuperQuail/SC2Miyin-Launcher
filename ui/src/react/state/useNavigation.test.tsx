import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";

import { useNavigation } from "./useNavigation";

/**
 * 开发者房间仅在开发者模式开启时可用：未开启时只给出提示，开启后才跳转。
 * 深链（`?view=room`）由 `lib/router.test.ts` 覆盖。
 */
it("开发者房间需要开发者模式，未开启时只提示不跳转", () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  localStorage.clear();
  const notify = vi.fn();
  let nav: ReturnType<typeof useNavigation>;
  function Harness() {
    nav = useNavigation({ notify });
    return null;
  }
  const root = createRoot(document.createElement("div"));
  try {
    act(() => root.render(<Harness />));

    act(() => nav!.openRoom());
    expect(notify).toHaveBeenCalledWith("info", "请先开启「开发者模式」");
    expect(nav!.view).not.toBe("room");

    localStorage.setItem("miyin.devMode", "1");
    notify.mockClear();
    act(() => nav!.openRoom());
    expect(notify).not.toHaveBeenCalled();
  } finally {
    act(() => root.unmount());
    localStorage.clear();
    history.replaceState({}, "", "/");
    vi.unstubAllGlobals();
  }
});
