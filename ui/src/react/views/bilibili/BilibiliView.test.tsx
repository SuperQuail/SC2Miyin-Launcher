import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BilibiliBrowserState } from "../../../api/types";

vi.mock("../../../api/bridge", () => ({
  api: {
    bilibiliShow: vi.fn().mockResolvedValue(undefined),
    bilibiliHide: vi.fn().mockResolvedValue(undefined),
    bilibiliNavigate: vi.fn().mockResolvedValue(undefined),
    bilibiliBack: vi.fn().mockResolvedValue(undefined),
    bilibiliForward: vi.fn().mockResolvedValue(undefined),
    bilibiliReload: vi.fn().mockResolvedValue(undefined),
    bilibiliRefreshLogin: vi.fn().mockResolvedValue(true),
    bilibiliState: vi.fn(),
    openBilibiliMini: vi.fn().mockResolvedValue(undefined),
    onBilibiliState: vi.fn().mockResolvedValue(() => {}),
    onBilibiliLogin: vi.fn().mockResolvedValue(() => {}),
  },
}));

import { api } from "../../../api/bridge";
import { BilibiliView } from "./BilibiliView";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const loggedInState: BilibiliBrowserState = {
  url: "https://www.bilibili.com/video/BV1xx411c7mD/",
  title: "测试视频",
  loading: false,
  login: encodeURIComponent(
    JSON.stringify({ isLogin: true, uname: "测试用户", mid: 42, face: "" }),
  ),
  risk: false,
};

const mounted: Array<() => Promise<void>> = [];
const originalRaf = window.requestAnimationFrame;
const originalCancelRaf = window.cancelAnimationFrame;
const originalResizeObserver = globalThis.ResizeObserver;

beforeEach(() => {
  window.requestAnimationFrame = ((callback: FrameRequestCallback) => {
    callback(0);
    return 1;
  }) as typeof window.requestAnimationFrame;
  window.cancelAnimationFrame = () => {};
  class Observer {
    observe() {}
    disconnect() {}
    unobserve() {}
  }
  globalThis.ResizeObserver = Observer as unknown as typeof ResizeObserver;
});

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
  window.history.replaceState(null, "", "/");
  window.dispatchEvent(new Event("popstate"));
  window.requestAnimationFrame = originalRaf;
  window.cancelAnimationFrame = originalCancelRaf;
  globalThis.ResizeObserver = originalResizeObserver;
  vi.clearAllMocks();
});

async function mount(isDesktop = false) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  const notify = vi.fn();
  await act(async () => {
    root.render(createElement(BilibiliView, { isDesktop, notify }));
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  return { notify };
}

function button(text: string): HTMLButtonElement {
  return [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (item) => (item.textContent ?? "").trim() === text,
  )!;
}

describe("哔哩哔哩页", () => {
  it("显示 B 站登录状态，并可用小窗播放当前视频", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue(loggedInState);
    const { notify } = await mount(false);

    expect(document.querySelector('[aria-label="B 站登录状态"]')?.textContent).toContain(
      "测试用户",
    );
    const mini = button("小窗播放");
    expect(mini.disabled).toBe(false);
    await act(async () => mini.click());
    expect(api.openBilibiliMini).toHaveBeenCalledWith(
      loggedInState.url,
      loggedInState.title,
    );
    expect(notify).not.toHaveBeenCalled();
  });

  it("头像图片不携带启动器来源 Referer，避免被 B 站图床拒绝", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue({
      ...loggedInState,
      login: encodeURIComponent(
        JSON.stringify({
          isLogin: true,
          uname: "测试用户",
          mid: 42,
          face: "//i1.hdslb.com/bfs/face/a.jpg",
        }),
      ),
    });
    await mount(false);
    const avatar = document.querySelector<HTMLImageElement>(".bilibili-avatar");
    expect(avatar?.getAttribute("src")).toBe("https://i1.hdslb.com/bfs/face/a.jpg");
    expect(avatar?.getAttribute("referrerpolicy")).toBe("no-referrer");
  });

  it("登录信息事件更新为未登录时可以去登录页", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue({ ...loggedInState, login: null });
    let loginHandler: ((raw: string) => void) | undefined;
    vi.mocked(api.onBilibiliLogin).mockImplementation(async (handler) => {
      loginHandler = handler;
      return () => {};
    });
    await mount(false);

    expect(document.querySelector('[aria-label="B 站登录状态"]')?.textContent).toContain(
      "读取登录状态",
    );
    await act(async () => {
      loginHandler?.(
        encodeURIComponent(JSON.stringify({ isLogin: false, uname: "", mid: 0, face: "" })),
      );
    });
    expect(document.body.textContent).toContain("未登录");

    await act(async () => button("去登录").click());
    expect(document.querySelector(".bilibili-placeholder")?.textContent).toContain(
      "https://passport.bilibili.com/login",
    );
  });

  it("412 风控拦截时显示提示条，刷新重试可恢复", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue({
      ...loggedInState,
      title: "受 B 站风控拦截",
      risk: true,
    });
    await mount(false);
    const banner = document.querySelector(".bilibili-risk");
    expect(banner?.textContent).toContain("412");
    await act(async () => button("刷新重试").click());
    expect(document.querySelector(".bilibili-risk")).toBeNull();
    await mounted.pop()!();

    vi.mocked(api.bilibiliState).mockResolvedValue({
      ...loggedInState,
      title: "受 B 站风控拦截",
      risk: true,
    });
    await mount(false);
    await act(async () => button("搜索 SC2绝迹").click());
    expect(document.querySelector(".bilibili-placeholder")?.textContent).toContain(
      "search.bilibili.com/all?keyword=SC2",
    );
  });

  it("入场动画结束或页面滚动导致位置变化后，重新同步内嵌 WebView 矩形", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue({
      url: "https://www.bilibili.com/",
      title: "哔哩哔哩",
      loading: false,
      login: null,
      risk: false,
    });
    const box = { left: 26, top: 106, width: 800, height: 500 };
    const rectSpy = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockImplementation(
        () =>
          ({
            x: box.left,
            y: box.top,
            left: box.left,
            top: box.top,
            width: box.width,
            height: box.height,
            right: box.left + box.width,
            bottom: box.top + box.height,
            toJSON: () => ({}),
          }) as DOMRect,
      );
    const host = document.createElement("div");
    host.className = "view";
    document.body.appendChild(host);
    const root = createRoot(host);
    await act(async () => {
      root.render(createElement(BilibiliView, { isDesktop: true, notify: vi.fn() }));
    });
    mounted.push(async () => {
      await act(async () => root.unmount());
      host.remove();
    });
    expect(api.bilibiliShow).toHaveBeenLastCalledWith({
      x: 26,
      y: 106,
      width: 800,
      height: 500,
      url: undefined,
    });

    box.top = 96;
    box.left = 32;
    await act(async () => {
      host.dispatchEvent(new Event("animationend"));
    });
    expect(api.bilibiliShow).toHaveBeenLastCalledWith({
      x: 32,
      y: 96,
      width: 800,
      height: 500,
      url: undefined,
    });

    box.top = 84;
    await act(async () => {
      window.dispatchEvent(new Event("scroll"));
    });
    expect(api.bilibiliShow).toHaveBeenLastCalledWith({
      x: 32,
      y: 84,
      width: 800,
      height: 500,
      url: undefined,
    });
    rectSpy.mockRestore();
  });

  it("同步进行中矩形再次变化时，排队发送最新区域", async () => {
    vi.mocked(api.bilibiliState).mockResolvedValue({
      url: "https://www.bilibili.com/",
      title: "哔哩哔哩",
      loading: false,
      login: null,
      risk: false,
    });
    let resolveFirst: (() => void) | undefined;
    vi.mocked(api.bilibiliShow).mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          resolveFirst = resolve;
        }),
    );
    const box = { left: 26, top: 96, width: 800, height: 500 };
    const rectSpy = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockImplementation(
        () =>
          ({
            x: box.left,
            y: box.top,
            left: box.left,
            top: box.top,
            width: box.width,
            height: box.height,
            right: box.left + box.width,
            bottom: box.top + box.height,
            toJSON: () => ({}),
          }) as DOMRect,
      );
    await mount(true);
    expect(api.bilibiliShow).toHaveBeenCalledTimes(1);

    box.left = 40;
    box.width = 760;
    await act(async () => {
      window.dispatchEvent(new Event("resize"));
    });
    expect(api.bilibiliShow).toHaveBeenCalledTimes(1);

    await act(async () => {
      resolveFirst?.();
      await Promise.resolve();
    });
    expect(api.bilibiliShow).toHaveBeenCalledTimes(2);
    expect(api.bilibiliShow).toHaveBeenLastCalledWith({
      x: 40,
      y: 96,
      width: 760,
      height: 500,
      url: undefined,
    });
    rectSpy.mockRestore();
  });

  it("桌面壳里按舞台矩形挂载内嵌 WebView，离开时隐藏", async () => {
    window.history.replaceState(
      null,
      "",
      "/?view=bilibili&url=" + encodeURIComponent("https://www.bilibili.com/video/BV1xx411c7mD/"),
    );
    window.dispatchEvent(new Event("popstate"));
    vi.mocked(api.bilibiliState).mockResolvedValue({
      url: "https://www.bilibili.com/",
      title: "哔哩哔哩",
      loading: false,
      login: null,
      risk: false,
    });
    const rectSpy = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockReturnValue({ x: 26, y: 96, left: 26, top: 96, width: 800, height: 500, right: 826, bottom: 596, toJSON: () => ({}) } as DOMRect);

    await mount(true);
    expect(api.bilibiliShow).toHaveBeenCalledWith({
      x: 26,
      y: 96,
      width: 800,
      height: 500,
      url: "https://www.bilibili.com/video/BV1xx411c7mD/",
    });

    const unmount = mounted.pop()!;
    await unmount();
    expect(api.bilibiliHide).toHaveBeenCalled();
    rectSpy.mockRestore();
  });
});
