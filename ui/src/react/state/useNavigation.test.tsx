import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";

import { useNavigation } from "./useNavigation";

it("增强模式默认关闭，历史地址也不能显示隐藏的管理页，开关立即生效并记忆", () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  localStorage.clear();
  localStorage.setItem("miyin.devMode", "1");
  let nav: ReturnType<typeof useNavigation>;
  function Harness() {
    nav = useNavigation();
    return null;
  }
  const root = createRoot(document.createElement("div"));
  try {
    act(() => root.render(<Harness />));
    expect(nav!.enhanced).toBe(false);
    for (const view of ["wheel", "mods", "saves"] as const) {
      act(() => nav.setView(view));
      expect(nav!.view).toBe("settings");
      act(() => nav.setEnhanced(true));
      expect(nav!.view).toBe(view);
      act(() => root.render(null));
      act(() => root.render(<Harness />));
      expect(nav!.enhanced).toBe(true);
      act(() => nav.setEnhanced(false));
      expect(nav!.view).toBe("settings");
    }
  } finally {
    act(() => root.unmount());
    localStorage.clear();
    history.replaceState({}, "", "/");
    vi.unstubAllGlobals();
  }
});
