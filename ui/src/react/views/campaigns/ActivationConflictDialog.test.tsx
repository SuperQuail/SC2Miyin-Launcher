import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { DeployConflict } from "../../../api/bridge";
import { ActivationConflictDialog } from "./ActivationConflictDialog";

/** 冲突对话框：托管 Mod 只提示停用，未托管文件才提示清空/删除。 */
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function conflict(index: number): DeployConflict {
  return {
    target: "Mods/Shared" + index + ".SC2Mod",
    kind: "other_mod",
    owner: "自由之翼 · 自由之翼：重生",
  };
}

function unmanaged(target: string): DeployConflict {
  return { target, kind: "unmanaged", owner: null };
}

const mounted: Array<() => Promise<void>> = [];

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

async function mount(conflicts: DeployConflict[], busy = false) {
  const onCancel = vi.fn();
  const onDisableMods = vi.fn();
  const onClearRecycle = vi.fn();
  const onClearDelete = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(
      createElement(ActivationConflictDialog, {
        conflicts,
        newCampaign: "虫群之心 · 进化重制",
        busy,
        onCancel,
        onDisableMods,
        onClearRecycle,
        onClearDelete,
      }),
    );
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  return { onCancel, onDisableMods, onClearRecycle, onClearDelete };
}

describe("部署冲突弹窗", () => {
  it("托管 Mod 冲突只提示停用，不出现清空/删除按钮", async () => {
    await mount(Array.from({ length: 7 }, (_, index) => conflict(index)));

    expect(document.querySelector(".sheet__title")?.textContent).toBe(
      "无法部署「虫群之心 · 进化重制」：发现冲突文件",
    );
    const alert = document.querySelector(".conflict__danger");
    expect(alert?.textContent).toContain("7 处冲突文件");
    expect(alert?.textContent).toContain("停用冲突的 Mod");
    expect(alert?.textContent).not.toContain("清空游戏目录");
    expect(document.querySelector(".conflict__head")?.textContent).toContain("7 个");
    expect(document.querySelectorAll(".conflict__item")).toHaveLength(5);
    expect(document.querySelector(".conflict__more")?.textContent).toContain("另有 2 个");
    const text = document.body.textContent ?? "";
    expect(text).toContain("Mods/Shared0.SC2Mod");
    expect(text).toContain("已被 自由之翼 · 自由之翼：重生 占用（将停用该 Mod）");

    const buttons = [...document.querySelectorAll<HTMLButtonElement>(".sheet__actions button")];
    expect(buttons.map((button) => button.textContent)).toEqual(["取消", "停用冲突 Mod 并继续"]);
  });

  it("未托管文件冲突才提示清空 Maps 和 Mods，并可选择回收站或直接删除", async () => {
    await mount([conflict(0), unmanaged("Maps/Control/x.SC2Map")]);
    const alert = document.querySelector(".conflict__danger");
    expect(alert?.textContent).toContain("不是启动器托管的文件");
    expect(alert?.textContent).toContain("Maps");
    expect(alert?.textContent).toContain("Mods");
    const text = document.body.textContent ?? "";
    expect(text).toContain("Maps/Control/x.SC2Map");
    expect(text).toContain("未托管的文件");

    const buttons = [...document.querySelectorAll<HTMLButtonElement>(".sheet__actions button")];
    expect(buttons.map((button) => button.textContent)).toEqual([
      "取消",
      "清空并移到回收站",
      "清空并直接删除",
    ]);
  });

  it("按钮各自接到对应回调", async () => {
    const managed = await mount([conflict(0)]);
    const managedButtons = [...document.querySelectorAll<HTMLButtonElement>(".sheet__actions button")];
    await act(async () => {
      managedButtons[0].click();
    });
    expect(managed.onCancel).toHaveBeenCalledTimes(1);
    await act(async () => {
      managedButtons[1].click();
    });
    expect(managed.onDisableMods).toHaveBeenCalledTimes(1);

    document.body.innerHTML = "";
    const mixed = await mount([unmanaged("Maps/a.SC2Map")]);
    const mixedButtons = [...document.querySelectorAll<HTMLButtonElement>(".sheet__actions button")];
    await act(async () => {
      mixedButtons[1].click();
    });
    expect(mixed.onClearRecycle).toHaveBeenCalledTimes(1);
    await act(async () => {
      mixedButtons[2].click();
    });
    expect(mixed.onClearDelete).toHaveBeenCalledTimes(1);
  });

  it("在跑的时候按钮全部点不动", async () => {
    const callbacks = await mount([conflict(0)], true);
    const buttons = [...document.querySelectorAll<HTMLButtonElement>(".sheet__actions button")];
    expect(buttons.every((button) => button.disabled)).toBe(true);
    for (const button of buttons) {
      await act(async () => {
        button.click();
      });
    }
    expect(callbacks.onCancel).not.toHaveBeenCalled();
    expect(callbacks.onDisableMods).not.toHaveBeenCalled();
  });
});
