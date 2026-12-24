import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../../api/bridge", () => ({
  api: {
    pickCustomWallpaper: async () => "data:image/png;base64,AAAA",
    loadCustomWallpaper: async () => "",
  },
}));

import { selectWallpaper } from "../../state/useWallpaper";
import { WallpaperPicker } from "./WallpaperPicker";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let unmount: (() => Promise<void>) | undefined;

afterEach(async () => {
  if (unmount) await unmount();
  unmount = undefined;
  document.body.innerHTML = "";
  selectWallpaper("random");
  localStorage.clear();
});

async function mount(notify = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(WallpaperPicker, { notify }));
  });
  unmount = async () => {
    await act(async () => root.unmount());
    host.remove();
  };
  return notify;
}

function tile(name: string): HTMLButtonElement {
  const found = [...document.querySelectorAll<HTMLButtonElement>(".wallpaper-picker__tile")].find(
    (item) => item.querySelector(".wallpaper-picker__name")?.textContent === name,
  );
  if (!found) throw new Error("未找到壁纸选项：" + name);
  return found;
}

function button(text: string): HTMLButtonElement {
  const found = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (item) => (item.textContent ?? "").trim() === text,
  );
  if (!found) throw new Error("未找到按钮：" + text);
  return found;
}

describe("设置页 · 壁纸", () => {
  it("默认选中随机并列出内置壁纸池", async () => {
    await mount();
    expect(tile("随机").getAttribute("aria-pressed")).toBe("true");
    expect(tile("默认壁纸")).toBeTruthy();
    expect(tile("壁纸 1")).toBeTruthy();
    expect(tile("壁纸 9")).toBeTruthy();
    expect(tile("自定义壁纸")).toBeTruthy();
    expect(button("换一张").disabled).toBe(false);
  });

  it("选择固定壁纸会写入偏好并切换选中态", async () => {
    await mount();
    await act(async () => tile("壁纸 3").click());
    expect(localStorage.getItem("miyin.wallpaper")).toBe("wallpaper-3");
    expect(tile("壁纸 3").getAttribute("aria-pressed")).toBe("true");
    expect(tile("随机").getAttribute("aria-pressed")).toBe("false");
    expect(button("换一张").disabled).toBe(true);
  });

  it("导入自定义壁纸后设为当前壁纸", async () => {
    const notify = await mount();
    await act(async () => {
      button("导入自定义壁纸").click();
    });
    expect(localStorage.getItem("miyin.wallpaper")).toBe("custom");
    expect(tile("自定义壁纸").getAttribute("aria-pressed")).toBe("true");
    expect(tile("自定义壁纸").textContent).toContain("当前使用");
    expect(button("更换自定义壁纸")).toBeTruthy();
    expect(notify).toHaveBeenCalledWith("success", "已导入自定义壁纸");
  });
});
