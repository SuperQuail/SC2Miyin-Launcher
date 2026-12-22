import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import { CUSTOM_CURSOR_KEY, CUSTOM_CURSOR_REPO, setCustomCursorEnabled } from "../../../api/customCursor";

const { installMiyinCursor, openUrl } = vi.hoisted(() => ({
  installMiyinCursor: vi.fn(async () => "已安装并启用「Miyin Crimson Air v0.1.0」鼠标指针（17 项光标）"),
  openUrl: vi.fn(async () => undefined),
}));

vi.mock("../../../api/bridge", () => ({
  api: {
    listTools: async () => [],
    listIncrementalPatchBackups: async () => [],
    networkSettings: async () => ({
      proxy_mode: "auto",
      proxy_url: null,
      use_mirrors: true,
      receive_prerelease_updates: false,
    }),
    detectedProxy: async () => null,
    installMiyinCursor,
    openUrl,
  },
}));

import { SettingsView } from "./SettingsView";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let unmount: (() => Promise<void>) | undefined;

afterEach(async () => {
  if (unmount) await unmount();
  unmount = undefined;
  document.body.innerHTML = "";
  localStorage.clear();
  setCustomCursorEnabled(true);
  installMiyinCursor.mockClear();
  openUrl.mockClear();
});

async function mount(notify: (kind: "success" | "error", text: string) => void = () => {}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  const noop = () => {};
  await act(async () => {
    root.render(
      createElement(SettingsView, {
        notify,
        libraryLoading: false, enhanced: false, autoGuide: true,
        installation: null,
        libraryRoot: "C:/lib",
        isDesktop: false,
        installedCampaigns: [],
        saves: null,
        saveBackups: [],
        saveIsolation: { enabled: false, active: null, assignments: {} },
        slots: [],
        busy: false,
        launcherVersion: "1.0.2a2",
        update: { check: null, staged: null, progress: null, logs: [], checking: false, downloading: false },
        actions: {
          chooseGameDirectory: noop, chooseDataRoot: noop, reveal: noop, collectCampaign: noop,
          toggleSaveIsolation: noop, saveCurrentSaves: noop, switchSaveProfile: noop,
          assignSaveProfile: noop, backupSaves: noop, restoreSaves: noop,
          refresh: noop, checkUpdate: noop, downloadUpdate: noop, applyUpdate: noop,
          setEnhanced: noop, setAutoGuide: noop, replayGuide: noop, openRoom: noop, openDevPage: noop,
        },
      }),
    );
  });
  unmount = async () => {
    await act(async () => root.unmount());
    host.remove();
  };
}

function cursorSwitch(): HTMLInputElement {
  const label = [...document.querySelectorAll(".isolation__switch")].find((item) =>
    (item.textContent ?? "").includes("启动器内使用自定义鼠标指针"),
  );
  return label?.querySelector("input") as HTMLInputElement;
}

function buttonByText(text: string): HTMLButtonElement {
  return [...document.querySelectorAll("button")].find(
    (button) => (button.textContent ?? "").trim() === text,
  ) as HTMLButtonElement;
}

describe("设置页 · 鼠标指针", () => {
  it("开关默认开启，关闭后写入本机开关", async () => {
    await mount();
    const input = cursorSwitch();
    expect(input).toBeTruthy();
    expect(input.checked).toBe(true);

    await act(async () => input.click());
    expect(input.checked).toBe(false);
    expect(localStorage.getItem(CUSTOM_CURSOR_KEY)).toBe("0");

    await act(async () => input.click());
    expect(input.checked).toBe(true);
    expect(localStorage.getItem(CUSTOM_CURSOR_KEY)).toBeNull();
  });

  it("点击「安装弥音鼠标指针」调用后端并提示结果", async () => {
    const notify = vi.fn();
    await mount(notify);
    const button = buttonByText("安装弥音鼠标指针");
    expect(button).toBeTruthy();
    await act(async () => button.click());
    expect(installMiyinCursor).toHaveBeenCalledTimes(1);
    expect(notify).toHaveBeenCalledWith("success", expect.stringContaining("Miyin Crimson Air"));
  });

  it("点击仓库按钮打开弥音鼠标指针的 GitHub 仓库", async () => {
    await mount();
    const button = buttonByText("打开 GitHub 仓库");
    expect(button).toBeTruthy();
    await act(async () => button.click());
    expect(openUrl).toHaveBeenCalledWith(CUSTOM_CURSOR_REPO);
  });
});
