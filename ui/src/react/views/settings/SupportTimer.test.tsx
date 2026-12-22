import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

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
});

async function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  const noop = () => {};
  await act(async () => {
    root.render(
      createElement(SettingsView, {
        enhanced: false, libraryLoading: false, autoGuide: false, notify: noop,
        installation: null,
        libraryRoot: "C:/lib",
        isDesktop: false,
        installedCampaigns: [],
        saves: null,
        saveBackups: [],
        saveIsolation: { enabled: false, active: null, assignments: {} },
        slots: [],
        busy: false,
        launcherVersion: "1.0.2a1",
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

function timerSwitch(): HTMLInputElement {
  const label = [...document.querySelectorAll(".isolation__switch")].find((item) =>
    (item.textContent ?? "").includes("开启投稿提醒定时器"),
  );
  return label?.querySelector("input") as HTMLInputElement;
}

describe("首页投稿提醒定时器开关", () => {
  it("默认开启并说明功能，关闭后写入本机开关", async () => {
    await mount();
    const input = timerSwitch();
    expect(input).toBeTruthy();
    expect(input.checked).toBe(true);
    const section = input.closest("section")?.textContent ?? "";
    expect(section).toContain("18:01");
    expect(section).toContain("后台定时查询");
    expect(section).toContain("关闭后不再自动查询");
    await act(async () => input.click());
    expect(input.checked).toBe(false);
    expect(localStorage.getItem("miyin.supportTimer")).toBe("0");
    await act(async () => input.click());
    expect(input.checked).toBe(true);
    expect(localStorage.getItem("miyin.supportTimer")).toBeNull();
  });
});
