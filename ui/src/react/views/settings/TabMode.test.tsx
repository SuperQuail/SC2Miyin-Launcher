import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setCustomTab, setTabMode } from "../../lib/tabMode";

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
    installMiyinCursor: async () => "",
    openUrl: async () => undefined,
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
  setTabMode("standard");
  setCustomTab("mods", false);
  setCustomTab("saves", false);
  setCustomTab("dev", false);
});

async function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  const noop = () => {};
  await act(async () => {
    root.render(
      createElement(SettingsView, {
        notify: noop,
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
        launcherVersion: "1.0.2a3",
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

function tabSection(): HTMLElement {
  const title = [...document.querySelectorAll("h3")].find((item) =>
    (item.textContent ?? "").includes("标签页模式"),
  );
  return title?.closest("section") as HTMLElement;
}

function radio(label: string): HTMLInputElement {
  const item = [...tabSection().querySelectorAll<HTMLElement>(".choice__option")].find((option) =>
    (option.textContent ?? "").includes(label),
  );
  return item?.querySelector("input") as HTMLInputElement;
}

function tabButton(label: string): HTMLButtonElement {
  return [...tabSection().querySelectorAll<HTMLButtonElement>(".tabpick__tab")].find(
    (button) => (button.textContent ?? "").trim() === label,
  ) as HTMLButtonElement;
}

function isOn(label: string): boolean {
  const button = tabButton(label);
  return button.getAttribute("aria-pressed") === "true" && button.classList.contains("tabpick__tab--on");
}

describe("设置页 · 标签页模式", () => {
  it("默认标准模式，可切换到精简 / 自定义", async () => {
    await mount();
    expect(radio("标准模式").checked).toBe(true);
    expect(tabSection().querySelectorAll(".hint").length).toBe(0);
    expect(tabSection().querySelector(".tabpick")).toBeNull();

    await act(async () => radio("精简模式").click());
    expect(localStorage.getItem("miyin.tabMode")).toBe("simple");

    await act(async () => radio("自定义模式").click());
    expect(localStorage.getItem("miyin.tabMode")).toBe("custom");
    expect(tabSection().querySelector(".tabpick")).toBeTruthy();
  });

  it("自定义模式下标签以亮 / 暗呈现，必选三项常亮且不可点暗", async () => {
    await mount();
    await act(async () => radio("自定义模式").click());

    for (const label of ["战役", "自制战役", "设置"]) {
      expect(isOn(label)).toBe(true);
      expect(tabButton(label).disabled).toBe(true);
    }
    for (const label of ["快捷键设置", "战役库", "转盘", "模组", "存档", "开发"]) {
      expect(isOn(label)).toBe(false);
      expect(tabButton(label).disabled).toBe(false);
    }

    await act(async () => tabButton("模组").click());
    expect(isOn("模组")).toBe(true);
    expect(JSON.parse(localStorage.getItem("miyin.tabCustom") ?? "[]")).toContain("mods");

    await act(async () => tabButton("模组").click());
    expect(isOn("模组")).toBe(false);
    expect(JSON.parse(localStorage.getItem("miyin.tabCustom") ?? "[]")).not.toContain("mods");
  });
});
