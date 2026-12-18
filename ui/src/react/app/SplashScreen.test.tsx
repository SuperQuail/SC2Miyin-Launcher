import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SplashScreen } from "./SplashScreen";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue(undefined);
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("开屏动画", () => {
  it("使用视频文件，点击后跳过", () => {
    act(() => root.render(<SplashScreen />));
    const splash = container.querySelector<HTMLElement>(".splash")!;
    const video = splash.querySelector<HTMLVideoElement>("video")!;
    expect(video.getAttribute("src")).toBe("/开屏动画.mp4");
    act(() => splash.click());
    expect(container.querySelector(".splash--leaving")).toBeTruthy();
    act(() => { vi.advanceTimersByTime(400); });
    expect(container.querySelector(".splash")).toBeNull();
  });

  it("视频播放结束后自动关闭", () => {
    act(() => root.render(<SplashScreen />));
    act(() => {
      container.querySelector("video")!.dispatchEvent(new Event("ended"));
    });
    expect(container.querySelector(".splash--leaving")).toBeTruthy();
    act(() => { vi.advanceTimersByTime(400); });
    expect(container.querySelector(".splash")).toBeNull();
  });

  it("按 Esc 可跳过", () => {
    act(() => root.render(<SplashScreen />));
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(container.querySelector(".splash--leaving")).toBeTruthy();
    act(() => { vi.advanceTimersByTime(400); });
    expect(container.querySelector(".splash")).toBeNull();
  });
});
