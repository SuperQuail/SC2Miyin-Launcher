import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setLayoutMode } from "../../state/useLayout";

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
  setLayoutMode("default");
  localStorage.clear();
  document.documentElement.dataset.layout = "";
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

function panel(title: string): HTMLElement {
  const heading = [...document.querySelectorAll("h3")].find(
    (item) => (item.textContent ?? "").trim() === title,
  );
  return heading?.closest("section") as HTMLElement;
}

describe("设置页 · 界面样式", () => {
  it("界面样式与控件样式是两个独立分组", async () => {
    await mount();
    const titles = [...document.querySelectorAll(".panel__title")]
      .slice(0, 3)
      .map((item) => (item.textContent ?? "").trim());
    expect(titles).toEqual(["重看引导", "界面样式", "控件样式"]);
    expect(panel("界面样式")).toBeTruthy();
    expect(panel("控件样式")).toBeTruthy();
  });

  it("切换枢纽样式立即写入偏好并贴到文档根", async () => {
    await mount();
    const section = panel("界面样式");
    const buttons = [...section.querySelectorAll<HTMLButtonElement>(".stylepick__item")];
    expect(buttons.map((button) => button.querySelector(".stylepick__name")?.textContent)).toEqual([
      "默认样式",
      "枢纽样式",
    ]);
    expect(buttons[0].getAttribute("aria-pressed")).toBe("true");

    await act(async () => buttons[1].click());
    expect(localStorage.getItem("miyin.layout")).toBe("hub");
    expect(document.documentElement.dataset.layout).toBe("hub");
    expect(buttons[1].getAttribute("aria-pressed")).toBe("true");
  });
});
