import { afterEach, describe, expect, it } from "vitest";

import {
  BILIBILI_HOME,
  normalizeBilibiliInput,
  openBilibiliPage,
  parseBilibiliLogin,
} from "./bilibili";

afterEach(() => {
  window.history.replaceState(null, "", "/");
  window.dispatchEvent(new Event("popstate"));
});

describe("哔哩哔哩地址工具", () => {
  it("把 BV 号、av 号、域名和关键词整理成地址", () => {
    expect(normalizeBilibiliInput("")).toBe(BILIBILI_HOME);
    expect(normalizeBilibiliInput("BV1xx411c7mD")).toBe(
      "https://www.bilibili.com/video/BV1xx411c7mD/",
    );
    expect(normalizeBilibiliInput("av170001")).toBe("https://www.bilibili.com/video/av170001/");
    expect(normalizeBilibiliInput("space.bilibili.com/32724316")).toBe(
      "https://space.bilibili.com/32724316",
    );
    expect(normalizeBilibiliInput("SC2绝迹")).toBe(
      "https://search.bilibili.com/all?keyword=SC2%E7%BB%9D%E8%BF%B9",
    );
    expect(normalizeBilibiliInput("https://www.bilibili.com/")).toBe(
      "https://www.bilibili.com/",
    );
  });

  it("解码登录信息并兼容坏数据", () => {
    const raw = encodeURIComponent(
      JSON.stringify({ isLogin: true, uname: "弥音", mid: 12, face: "https://x/a.jpg" }),
    );
    expect(parseBilibiliLogin(raw)).toEqual({
      isLogin: true,
      uname: "弥音",
      mid: 12,
      face: "https://x/a.jpg",
      error: null,
    });
    expect(parseBilibiliLogin(null)).toBeNull();
    expect(parseBilibiliLogin("%E0%A4%A")).toBeNull();

    const face = (value: string) =>
      parseBilibiliLogin(
        encodeURIComponent(JSON.stringify({ isLogin: true, face: value })),
      )?.face;
    expect(face("http://i1.hdslb.com/bfs/face/a.jpg")).toBe(
      "https://i1.hdslb.com/bfs/face/a.jpg",
    );
    expect(face("//i1.hdslb.com/bfs/face/a.jpg")).toBe(
      "https://i1.hdslb.com/bfs/face/a.jpg",
    );
  });

  it("在启动器内路由到哔哩哔哩页并携带目标地址", () => {
    openBilibiliPage("https://www.bilibili.com/video/BV1xx411c7mD/");
    expect(new URLSearchParams(location.search).get("view")).toBe("bilibili");
    expect(new URLSearchParams(location.search).get("url")).toBe(
      "https://www.bilibili.com/video/BV1xx411c7mD/",
    );
  });
});
