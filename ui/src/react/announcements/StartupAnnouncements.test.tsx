import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { StartupAnnouncements } from "./StartupAnnouncements";

const { openUrl } = vi.hoisted(() => ({ openUrl: vi.fn(async () => undefined) }));
vi.mock("../../api/bridge", () => ({ api: { openUrl } }));
vi.mock("./startup-announcements.json", () => ({
  default: [
    {
      id: "test-rich",
      title: "启动公告",
      frequency: "once",
      closeColor: "#9356D2",
      blocks: [
        { type: "heading", spans: [{ text: "新功能" }] },
        { type: "paragraph", spans: [
          { text: "彩色", color: "#143D70", backgroundColor: "#FFE28A", bold: true, italic: true, underline: true },
          { text: "<img src=x onerror=alert(1)>", color: "var(--bad)", backgroundColor: "url(https://example.com)", style: { position: "fixed" }, href: "javascript:void(0)" },
        ] },
        { type: "list", ordered: true, items: [[{ text: "官网", href: "https://example.com/" }]] },
      ],
    },
    {
      id: "test-default-close",
      title: "第二条公告",
      frequency: "each-startup",
      closeColor: "red",
      blocks: [{ type: "paragraph", spans: [{ text: "第二条正文" }] }],
    },
  ],
}));

let container: HTMLDivElement;
let root: Root;
const notify = vi.fn();

beforeEach(() => {
  // jsdom does not implement the dialog top layer; Chromium covers native behavior in preview.
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  Object.defineProperties(HTMLDialogElement.prototype, {
    showModal: { configurable: true, value(this: HTMLDialogElement) { this.open = true; } },
    close: { configurable: true, value(this: HTMLDialogElement) { this.open = false; } },
  });
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  Reflect.deleteProperty(HTMLDialogElement.prototype, "showModal");
  Reflect.deleteProperty(HTMLDialogElement.prototype, "close");
  vi.unstubAllGlobals();
  localStorage.clear();
  sessionStorage.clear();
});

it("renders allowlisted rich text and close styles, then advances a single modal at a time", () => {
  const render = (paused = false) => act(() => root.render(
    <StartupAnnouncements paused={paused} notify={notify}><aside>新手引导</aside></StartupAnnouncements>
  ));
  render(true);
  expect(container.querySelector("dialog")).toBeNull();
  expect(container.querySelector("aside")).toBeNull();
  expect(localStorage.length).toBe(0);

  render();
  expect(container.querySelectorAll("dialog[open]")).toHaveLength(1);
  expect(container.querySelector("aside")).toBeNull();
  expect(localStorage.length).toBe(0);
  expect(container.querySelector("h3")?.textContent).toBe("新功能");
  const text = container.querySelector<HTMLElement>("p span")!;
  expect(text.style.color).toBe("rgb(20, 61, 112)");
  expect(text.style.backgroundColor).toBe("rgb(255, 226, 138)");
  expect(text.querySelector("u em strong")?.textContent).toBe("彩色");
  const unsafe = container.querySelector<HTMLElement>("p span + span")!;
  expect(unsafe.textContent).toBe("<img src=x onerror=alert(1)>");
  expect(unsafe.getAttribute("style")).toBeNull();
  expect(container.querySelector("p img")).toBeNull();

  const link = container.querySelector<HTMLAnchorElement>("ol li a")!;
  expect(container.querySelectorAll("a")).toHaveLength(1);
  const click = new MouseEvent("click", { bubbles: true, cancelable: true });
  act(() => { link.dispatchEvent(click); });
  expect(click.defaultPrevented).toBe(true);
  expect(openUrl).toHaveBeenCalledWith("https://example.com/");

  const close = container.querySelector("button")!;
  expect(close.getAttribute("aria-label")).toBe("关闭公告");
  expect(document.activeElement).toBe(close);
  expect(close.style.color).toBe("rgb(147, 86, 210)");
  act(() => close.click());
  expect(localStorage.getItem("miyin.startup-announcements.seen.v1")).toContain("test-rich");
  expect(container.querySelector("aside")).toBeNull();
  expect(container.querySelectorAll("dialog[open]")).toHaveLength(1);
  expect(container.querySelector("h2")?.textContent).toBe("第二条公告");
  expect(container.querySelector("button")?.style.color).toBe("");

  const dialog = container.querySelector("dialog")!;
  act(() => dialog.dispatchEvent(new Event("cancel", { cancelable: true, bubbles: true })));
  expect(container.querySelector("dialog")).toBeNull();
  expect(container.querySelector("aside")?.textContent).toBe("新手引导");
  render();
  expect(container.querySelector("dialog")).toBeNull();
});
