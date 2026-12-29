import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { SlotView } from "../../../api/types";
import { LaunchButton } from "./LaunchButton";

const { isolation, profiles } = vi.hoisted(() => ({ isolation: vi.fn(), profiles: vi.fn() }));
vi.mock("../../../api/bridge", () => ({ api: { saveIsolation: isolation, listHotkeyProfiles: profiles } }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const notify = vi.fn(), launch = vi.fn();
let root: ReturnType<typeof createRoot>;

function button(label: string) {
  return [...document.querySelectorAll("button")].find((b) => b.textContent === label)!;
}

beforeEach(() => {
  vi.clearAllMocks();
  const el = document.createElement("div");
  document.body.appendChild(el);
  root = createRoot(el);
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});

async function press(active: string | null = null, multiple = false) {
  const slots = [{ slug: "wol", display_name: "自由之翼", active, variants: [{ id:"a", name:"重生" }] }] as SlotView[];
  if (multiple) slots.push({ ...slots[0], slug: "hots", display_name: "虫群之心" });
  await act(async () => root.render(<LaunchButton host={{ slots, notify, launch, busy: false, loading: false }} />));
  await act(async () => button("开始游戏").click());
}

it.each([
  { enabled: false, assignments: { x: "wol/a" } },
  { enabled: true, assignments: {} },
])("隔离关闭或首次无分组时不增加选择步骤", async (state) => {
  isolation.mockResolvedValue(state);
  await press();
  expect(launch).toHaveBeenCalledExactlyOnceWith();
  expect(document.querySelector(".campaign-launch")).toBeNull();
});

it("首页选择时显示已启用 Mod 名称，明确传入战役", async () => {
  isolation.mockResolvedValue({ enabled:true, assignments:{} });
  await press("a");
  const item = document.querySelector<HTMLButtonElement>(".campaign-launch button")!;
  expect(item.textContent).toContain("重生");
  expect(launch).not.toHaveBeenCalled();
  await act(async () => item.click());
  expect(launch).toHaveBeenCalledExactlyOnceWith("wol");
});

it("有存档组时取消不启动，状态异常时报错且不启动", async () => {
  isolation.mockResolvedValue({ enabled:true, assignments:{ x:"wol" } });
  await press();
  await act(async () => button("取消").click());
  expect(launch).not.toHaveBeenCalled();
  isolation.mockResolvedValue({ warning: "存档归属不明确" });
  await press();
  expect(launch).not.toHaveBeenCalled();
  expect(notify).toHaveBeenCalledWith("error","存档归属不明确");
});

it("多部已启用战役存在独立按键时，首页交由玩家选择本次进入的战役", async () => {
  isolation.mockResolvedValue({ enabled: false, assignments: {} });
  profiles.mockResolvedValue([{ isolated: true, current: true }]);
  await press("a", true);
  expect(launch).not.toHaveBeenCalled();
  const item = Array.from(document.querySelectorAll<HTMLButtonElement>(".campaign-launch button"))
    .find((b) => b.textContent?.includes("虫群之心"))!;
  await act(async () => item.click());
  expect(launch).toHaveBeenCalledExactlyOnceWith("hots");
});

it("其他档案的独立按键不改变当前启动流程", async () => {
  isolation.mockResolvedValue({ enabled: false, assignments: {} });
  profiles.mockResolvedValue([{ isolated: true, current: false }]);
  await press("a", true);
  expect(launch).toHaveBeenCalledExactlyOnceWith();
});
