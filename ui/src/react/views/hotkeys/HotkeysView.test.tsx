import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CampaignKeyTarget, HotkeyEntry } from "../../../api/types";
import { HotkeysView } from "./HotkeysView";

const api = vi.hoisted(() => ({
  hotkeyDefaults: vi.fn(),
  hotkeyIcons: vi.fn(),
  releaseHotkeyAssets: vi.fn(),
  listHotkeyProfiles: vi.fn(),
  readHotkeyProfile: vi.fn(),
  readCampaignBindings: vi.fn(),
  updateHotkeyProfile: vi.fn(),
  restoreHotkeyProfile: vi.fn(),
  listCampaignUnits: vi.fn(),
}));
const notify = vi.hoisted(() => vi.fn());
const slots = vi.hoisted(() => [{ slug: "test", display_name: "战役", variants: [{ id: "v", name: "测试" }] }]);
vi.mock("../../../api/bridge", () => ({ api }));
vi.mock("../../state/AppState", () => ({
  useAppState: () => ({
    notify,
    library: { slots: slots.slice() },
  }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const firstVersion = { slot: "test", variant_id: "v", revision: "0" };
let records: Record<string, HotkeyEntry[]>;
let host: HTMLDivElement;
let root: Root;
const entry = (value: string): HotkeyEntry => ({ section: "commands", id: "Fire/U", value });
const profile = (path: string, modified: number) =>
  ({ path, name: "键位.SC2Hotkeys", account: path, modified, size: 40, current: path === "A" });

function pending<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}

function element(selector: string, text = "") {
  const el = Array.from(document.querySelectorAll<HTMLButtonElement>(selector))
    .find((item) => item.textContent?.trim().startsWith(text));
  if (!el) throw new Error("未找到控件 " + selector + " " + text);
  return el;
}

async function click(selector: string, text = "") {
  await act(async () => element(selector, text).click());
}

async function select(label: string, option: string) {
  await click('[aria-label="' + label + '"]');
  await click('[role="option"]', option);
}

async function key(...letters: string[]) {
  for (const type of ["keydown", "keyup"]) {
    for (const letter of letters) await act(async () => {
      document.body.dispatchEvent(new KeyboardEvent(type, {
        key: letter, code: letter === "Shift" ? "ShiftLeft" : "Key" + letter, bubbles: true, cancelable: true,
      }));
    });
  }
  await act(async () => { await new Promise((done) => window.setTimeout(done, 10)); });
}

function bindings() {
  return Array.from(document.querySelectorAll(".ct__key-hit"), (item) => item.textContent);
}

beforeEach(async () => {
  vi.resetAllMocks();
  slots.length = 1;
  api.hotkeyDefaults.mockResolvedValue([
    { id: "ControlGroupRecall0", value: "0", name: "选择编队 0", variants: {} },
    { id: "TargetChoose", value: "LeftMouseButton", name: "选择目标", variants: {} },
    { id: "IdleWorker", value: "F1", name: "空闲农民", variants: {} },
  ]);
  api.hotkeyIcons.mockImplementation(async (items: unknown[]) => items.map(() => "data:image/png;base64,AQ=="));
  api.releaseHotkeyAssets.mockResolvedValue(undefined);
  records = { A: [entry("Control+J,E")], B: [entry("T,Y")] };
  api.listHotkeyProfiles.mockResolvedValue([profile("A", 2), profile("B", 1)]);
  api.readHotkeyProfile.mockImplementation(async (path: string) => records[path]);
  const scoped = new Map<string, { keys: Record<string, string>; previous?: Record<string, string>; rev: number }>();
  function state(path: string, target: Pick<CampaignKeyTarget, "slot" | "variant_id">) {
    const id = JSON.stringify([path, target.slot, target.variant_id]);
    if (!scoped.has(id)) scoped.set(id, { keys: {}, rev: 0 });
    return scoped.get(id)!;
  }
  api.readCampaignBindings.mockImplementation(async (path: string, slot: string, variant_id: string) => {
    const local = state(path, { slot, variant_id });
    return { entries: records[path], bindings: local.keys, revision: String(local.rev),
      can_restore: !!local.previous, applied: false };
  });
  api.updateHotkeyProfile.mockImplementation(async (path: string, changes: HotkeyEntry[], _: HotkeyEntry[], target?: CampaignKeyTarget) => {
    if (target) {
      const local = state(path, target);
      local.previous = local.keys;
      local.keys = { ...local.keys, ...Object.fromEntries(changes.map(({ id, value }) => [id, value])) };
      local.rev++;
    } else records[path] = changes;
    return [...records[path]];
  });
  api.restoreHotkeyProfile.mockImplementation(async (path: string, _: HotkeyEntry[], target: CampaignKeyTarget) => {
    const local = state(path, target);
    [local.keys, local.previous] = [local.previous!, local.keys];
    local.rev++;
    return [...records[path]];
  });
  api.listCampaignUnits.mockResolvedValue([{
    id: "U", name: "单位", group: "模组",
    commands: [
      { button: "Fire", name: "开火", key: "B", slot: 0 },
      { button: "Heal", name: "治疗", key: "H", slot: 0 },
    ],
  }]);
  HTMLElement.prototype.scrollIntoView = vi.fn();
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root.render(<HotkeysView />));
});

afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.restoreAllMocks();
});

function loadConflict() {
  api.listCampaignUnits.mockResolvedValue([{
    id: "U", name: "单位", group: "模组", commands: [
      { button: "Fire", name: "开火", key: "B", slot: 0 },
      { button: "Heal", name: "治疗", key: "E", slot: 1 },
    ],
  }]);
}

describe("战役快捷键", () => {
  it("从快捷施法底行直接添加单键，保留左键和已有按键，重复录入不移除", async () => {
    await click(".hotkeys__race", "快捷施法");
    for (const letter of ["Z", "Q", "Z"]) {
      await click(".quickcast__line button", "添加按键");
      await key(letter);
    }
    expect(api.updateHotkeyProfile).toHaveBeenCalledTimes(2);
    expect(records.A).toEqual([{ section: "hotkeys", id: "TargetChoose", value: "LeftMouseButton,Z,Q" }]);
    await click("button", "刷新");
    expect(element(".quickcast__line code").textContent).toBe("TargetChoose=LeftMouseButton,Z,Q");
  });

  it("取消录制、切换档案和录入组合键均不修改快捷施法", async () => {
    await click(".hotkeys__race", "快捷施法");
    await click(".quickcast__line button");
    await click(".hk-recorder__cancel");
    await key("E");
    await click(".quickcast__line button");
    await select("游戏热键档", "B");
    await key("W");
    await click(".quickcast__line button");
    await key("Shift", "T");
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("仅支持单键"));
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("三族列表与全局分组都有图标，冲突只标对应单位，快捷施法也显示使用者和技能", async () => {
    api.readHotkeyProfile.mockResolvedValueOnce([
      { section: "hotkeys", id: "ControlGroupRecall9", value: "W" },
      { section: "hotkeys", id: "TargetChoose", value: "LeftMouseButton,W" },
      { section: "commands", id: "Marine/Barracks", value: "W" },
    ]);
    await click("button", "刷新");
    for (const name of ["星灵", "异虫", "泰伦"]) {
      await click(".hotkeys__race", name);
      expect(host.querySelectorAll(".ct__unit .hk-art img").length).toBeGreaterThan(1);
      expect(host.querySelector(".ct__cell .hk-art img")).toBeTruthy();
      expect(host.querySelector('.ct__unit[data-conflict="false"] .hk-status')?.textContent).toBe("✓");
    }
    const barracks = element(".ct__unit", "兵营");
    expect(barracks.dataset.conflict).toBe("true");
    await click(".ct__unit", "兵营");
    expect(element(".ct__conflict-hint").textContent).toContain("选择编队 9");
    await click(".hotkeys__race", "全局");
    expect(element(".ct__unit", "编队").dataset.conflict).toBe("true");
    await click(".ct__unit", "编队");
    expect(host.querySelector(".ct__cell--conflict svg")).toBeTruthy();
    await click(".hotkeys__race", "快捷施法");
    await click(".qc-row summary", "W");
    const item = element(".qc-entry", "兵营");
    expect(item.dataset.conflict).toBe("true");
    expect(item.querySelectorAll(".hk-art img")).toHaveLength(2);
    expect(api.hotkeyIcons.mock.calls.every(([batch]) => batch.length <= 48)).toBe(true);
  });

  it("四个同键只列一组，单击定位，双击才录制，预览后取消不改键", async () => {
    api.listCampaignUnits.mockResolvedValue([{
      id: "Hall", name: "建筑", group: "模组",
      commands: ["甲", "乙", "丙", "丁"].map((name, slot) => ({
        button: "Train" + slot, name, key: "E", slot, source: "local",
        positions: [{ card: "0", slot, action: "Build,Train" + slot }],
      })),
    }]);
    await select("已安装战役", "战役");
    expect(host.querySelectorAll(".ct__cell--conflict")).toHaveLength(4);
    await click(".ct__cell:nth-child(3)");
    expect(element(".ct__editor-name").textContent).toBe("丙");
    expect(element(".ct__conflict-hint").textContent).toContain("等 3 项冲突");
    expect(host.querySelector(".hk-recorder")).toBeNull();
    await act(async () => {
      element(".ct__cell:nth-child(3)").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    });
    expect(host.querySelector(".hk-recorder")).toBeTruthy();
    await click(".hk-recorder__cancel");
    await click(".ct__tools button", "查看冲突");
    expect(host.querySelectorAll(".ct-plan__pair")).toHaveLength(1);
    expect(host.querySelectorAll(".ct-plan__members button")).toHaveLength(4);
    await click(".sheet__actions button", "智能解决");
    expect(host.querySelectorAll(".ct-plan__row")).toHaveLength(3);
    expect(element(".ct-plan__row").textContent).toContain("同页同键");
    await click(".sheet__actions button", "取消");
    expect(bindings()).toEqual(["E"]);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("条件不明和未知默认键可单独定位，同名单位不串关，不能引发智能改键", async () => {
    api.listCampaignUnits.mockResolvedValue(["First", "Second"].map((map, slot) => ({
      id: "Tank", scope: "Tank@" + map, name: "坦克", group: "模组", maps: [map + ".SC2Map"],
      commands: [{ button: "Fire", name: "点火", key: slot ? "" : "G", slot,
        source: slot ? "unknown" : "local", missing_default: !!slot,
        positions: [{ card: "0", slot, action: "Fire,Execute", review: slot ? "脚本决定" : undefined }] }],
    })));
    await select("已安装战役", "战役");
    expect(element(".ct__tools button", "智能解决").disabled).toBe(true);
    await click(".ct__tools button", "待核对");
    expect(element(".ct-plan__pair").textContent).toContain("脚本决定");
    await click(".ct-plan__members button");
    expect(element(".ct__card-title").textContent).toContain("Second");
    expect(element(".ct__unbound").textContent).toBe("默认键未知");
    expect(host.querySelector(".hk-recorder")).toBeNull();
  });

  it("账号与离线同名档不凭时间猜测，明确选择后才可保存到对应目录", async () => {
    const offline = { ...profile("B", 8), current: true, account: null };
    api.listHotkeyProfiles.mockResolvedValue([profile("A", 1), offline]);
    await click("button", "刷新");
    expect(notify).toHaveBeenCalledWith("info", expect.stringContaining("多个目录有同名热键档"));
    await select("已安装战役", "战役");
    expect(element("button", "修改按键").disabled).toBe(true);
    await select("游戏热键档", "离线 · 键位");
    expect(bindings()).toEqual(["T", "Y"]);
    await click("button", "修改按键");
    await key("G");
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("B", [entry("G,Y")], [entry("T,Y")], firstVersion);
  });

  it("检测到游戏在预览后换档时保留草稿并中止保存", async () => {
    loadConflict();
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    api.listHotkeyProfiles.mockResolvedValueOnce([{ ...profile("B", 3), current: true }]);
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("当前热键档已变化"));
    expect(element(".ct__head button", "保存").disabled).toBe(false);
  });

  it("复检不再能读取战役时不接受旧预览，重试仍可保存", async () => {
    loadConflict();
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    api.listCampaignUnits.mockRejectedValueOnce(new Error("该版本已移除"));
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("保存前复检未通过"));
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledOnce();
  });

  it("同名技能冲突时标出另一个按钮的实际位置", async () => {
    api.listCampaignUnits.mockResolvedValueOnce([{
      id: "Facility", name: "机械工厂", group: "模组", commands: [
        { button: "Rogue", name: "折跃不朽者", key: "I", slot: 0 },
        { button: "Immortal", name: "折跃不朽者", key: "I", slot: 9 },
      ],
    }]);
    await select("已安装战役", "战役");
    expect(element(".ct__conflict-hint").textContent).toContain("第 2 行第 5 列");
    await click(".ct__cell:nth-child(10)");
    expect(element(".ct__conflict-hint").textContent).toContain("第 1 行第 1 列");
    expect(host.querySelectorAll(".ct__cell--conflict")).toHaveLength(2);
  });

  it("战役资源损坏时保留图标占位、红绿标记和手动改键功能", async () => {
    api.hotkeyIcons.mockRejectedValueOnce(new Error("读取失败"));
    await select("已安装战役", "战役");
    expect(host.querySelector(".ct__unit .hk-art svg")).toBeTruthy();
    expect(element(".ct__unit").dataset.conflict).toBe("false");
    await click("button", "修改按键");
    await key("R");
    expect(bindings()).toEqual(["R", "E"]);
  });

  it("战役的图标按所选版本读取，晚到的上一个版本图片不串用", async () => {
    slots.push({ slug: "other", display_name: "其他", variants: [{ id: "v2", name: "另一个" }] });
    const late = pending<string[]>();
    api.hotkeyIcons.mockImplementation(async (items: unknown[], slot?: string) =>
      slot === "test" ? late.promise : items.map(() => "data:image/png;base64,Ag=="));
    await click("button", "刷新");
    await select("已安装战役", "战役");
    expect(api.hotkeyIcons).toHaveBeenCalledWith(expect.arrayContaining([
      { kind: "unit", id: "U", group: "模组" }, { kind: "button", id: "Fire", group: "模组" },
    ]), "test", "v");
    await select("已安装战役", "其他");
    await act(async () => late.resolve(Array(4).fill("data:image/png;base64,AQ==")));
    expect(element(".ct__unit img").getAttribute("src")).toBe("data:image/png;base64,Ag==");
    expect(element(".ct__cell img").getAttribute("src")).toBe("data:image/png;base64,Ag==");
  });

  it("混编同屏只算一对，左右都能定位，按 Tab 才显示的第三个技能保持绿色", async () => {
    const make = (id: string, name: string, button: string, label: string, slot: number, subgroup?: string) => ({
      id, name, group: "模组", subgroup, commands: [{
        button, name: label, key: "T", slot, positions: [{ card: "0", slot, action: button + ",Execute", selection: true }],
      }],
    });
    api.listCampaignUnits.mockResolvedValue([
      make("A", "甲兵", "Stim", "兴奋剂", 10), make("B", "乙兵", "Warp", "跳跃", 11, "A"),
      make("C", "丙兵", "Other", "闪现", 12),
    ]);
    await select("已安装战役", "战役");
    const status = () => Array.from(host.querySelectorAll<HTMLElement>(".ct__unit"), (el) => el.dataset.conflict);
    expect(status()).toEqual(["true", "true", "false"]);
    expect(element(".hotkeys__conflict").textContent).toContain("战役冲突 1");
    for (const [side, id, other] of [["甲兵", "Stim", "乙兵 · 跳跃"], ["乙兵", "Warp", "甲兵 · 兴奋剂"]]) {
      await click(".ct__tools button", "查看冲突");
      expect(host.querySelectorAll(".ct-plan__pair")).toHaveLength(1);
      expect(element(".ct-plan__pair").textContent).toContain("混编同屏");
      await click(".ct-plan__pair button", side);
      expect(element(".ct__editor-id").textContent).toBe(id);
      expect(element(".ct__conflict-hint").textContent).toContain(other);
      expect(host.querySelectorAll(".ct__cell-flag")).toHaveLength(1);
    }
    await click(".ct__tools button", "智能解决");
    expect(element(".ct-plan__summary").textContent).toContain("混编同屏 1 → 0");
    await click(".sheet__actions button", "应用到草稿");
    expect(status()).toEqual(["false", "false", "false"]);
    await click(".ct__tools button", "撤销批量修改");
    expect(status()).toEqual(["true", "true", "false"]);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A", [
      { section: "commands", id: "Warp/B", value: "Q" },
    ], [entry("Control+J,E")], firstVersion);
  });

  it("手动改出混编同键时，保存提示包含两边，快捷施法只标红同屏两项", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    records.A = [{ section: "hotkeys", id: "TargetChoose", value: "LeftMouseButton,T" }];
    await click("button", "刷新");
    api.listCampaignUnits.mockResolvedValueOnce(["A", "B", "C"].map((id, slot) => ({
      id, name: "兵种" + id, group: "战役", subgroup: id === "C" ? undefined : "Team",
      commands: [{ button: id, name: "技能" + id, key: slot ? "T" : "R", slot,
        positions: [{ card: "0", slot, action: id + ",Execute", selection: true }] }],
    })));
    await select("已安装战役", "战役");
    expect(element(".ct__tools button", "智能解决").disabled).toBe(true);
    await click("button", "修改按键");
    await key("T");
    await click(".ct__head button", "保存");
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("混编同屏 · T · 兵种A · 技能A 与 兵种B · 技能B"));
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    await click(".hotkeys__race", "快捷施法");
    await click(".qc-row summary", "T");
    expect(element(".qc-entry", "兵种A").dataset.conflict).toBe("true");
    expect(element(".qc-entry", "兵种B").dataset.conflict).toBe("true");
    expect(element(".qc-entry", "兵种C").dataset.conflict).toBe("false");
  });

  it("单条战役命令占用编队备用键时，智能解决后标绿，只保存 Commands", async () => {
    const group = { section: "hotkeys", id: "ControlGroupRecall9", value: "9,W" };
    records.A = [group];
    api.listCampaignUnits.mockResolvedValue([{
      id: "U", name: "特种兵", group: "模组", commands: [{ button: "Warp", name: "跳跃", key: "W", slot: 0 }],
    }]);
    await click("button", "刷新");
    await select("已安装战役", "战役");
    expect(element(".ct__unit").dataset.conflict).toBe("true");
    await click(".ct__tools button", "查看冲突");
    expect(element(".ct-plan__protected").textContent).toContain("选择编队 9");
    expect(host.querySelectorAll(".ct-plan__pair button")).toHaveLength(1);
    await click(".sheet__actions button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    expect(element(".ct__unit").dataset.conflict).toBe("false");
    expect(bindings()).toEqual(["Q"]);
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A", [
      { section: "commands", id: "Warp/U", value: "Q" },
    ], [group], firstVersion);
  });

  it("应用草稿后把新键改成全局键时，保存会拦截智能分配的过期结果", async () => {
    loadConflict();
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    api.updateHotkeyProfile.mockImplementationOnce(async () => {
      records.A = [entry("Control+J,E"), { section: "hotkeys", id: "IdleWorker", value: "Q" }];
      return records.A;
    });
    await click(".hotkeys__race", "全局");
    await click("button", "修改按键");
    await key("Q");
    await click(".hotkeys__race", "战役专有快捷键");
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledOnce();
    expect(notify).toHaveBeenCalledWith("error", expect.stringContaining("Q 已受保护"));
    await click(".ct__tools button", "撤销批量修改");
    expect(element(".ct__head button").disabled).toBe(true);
  });

  it("超过千张卡只挂载可见行，保留滚动和定位到末尾冲突的能力", async () => {
    const cards = Array.from({ length: 1200 }, (_, i) => ({
      id: "Ship" + i, name: "飞船" + i, group: "舰队",
      commands: [{ button: "Burst", name: "轰击", key: "G", slot: 0 }],
    }));
    cards[1199].commands.push({ button: "Last", name: "终点", key: "G", slot: 1 });
    api.listCampaignUnits.mockResolvedValueOnce(cards);
    const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(340);
    const scrollHeight = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(50400);
    const native = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollTo");
    Object.defineProperty(HTMLElement.prototype, "scrollTo", {
      configurable: true, value(this: HTMLElement, { top }: { top: number }) { this.scrollTop = top; },
    });
    try {
      await select("已安装战役", "战役");
      const rail = element(".ct__units");
      expect(rail.querySelectorAll(".ct__unit").length).toBeLessThan(30);
      expect(rail.textContent).toContain("飞船0");
      expect(rail.textContent).not.toContain("飞船1199");
      await click(".ct__tools button", "查看冲突");
      await click(".ct-plan__pair button", "终点");
      expect(rail.scrollTop).toBeGreaterThan(49000);
      await act(async () => { rail.dispatchEvent(new Event("scroll")); });
      expect(element(".ct__unit--on").textContent).toContain("飞船1199");
      expect(element(".ct__editor-id").textContent).toBe("Last");
      expect(rail.querySelectorAll(".ct__unit").length).toBeLessThan(30);
      expect(api.listCampaignUnits).toHaveBeenCalledTimes(1);
    } finally {
      height.mockRestore();
      scrollHeight.mockRestore();
      if (native) Object.defineProperty(HTMLElement.prototype, "scrollTo", native);
      else Reflect.deleteProperty(HTMLElement.prototype, "scrollTo");
    }
  });

  it("无单位后缀的通用绑定在预览中明确标记", async () => {
    api.listCampaignUnits.mockResolvedValueOnce([{
      id: "Gate", name: "传送门", group: "战役", commands: [
        { button: "Call", name: "召唤", key: "4", slot: 0, binding_id: "Shared" },
      ],
    }]);
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    expect(element(".ct-plan__row").textContent).toContain("Shared · 本战役内共用");
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("同一槽位不同版本与不同槽位同名命令分别保存，切回自动加载，撤销只影响当前版本", async () => {
    slots[0].variants.push({ id: "v2", name: "第二版" });
    slots.push({ slug: "other", display_name: "另一个", variants: [{ id: "v", name: "测试" }] });
    try {
      await click("button", "刷新");
      for (const [name, next] of [["战役 · 测试", "P"], ["战役 · 第二版", "Y"], ["另一个 · 测试", "L"]]) {
        await select("已安装战役", name);
        expect(bindings()).toEqual(["Ctrl+J", "E"]);
        await click("button", "修改按键");
        await key(next);
        await click(".ct__head button", "保存");
        expect(bindings()).toEqual([next, "E"]);
      }
      expect(records.A).toEqual([entry("Control+J,E")]);
      await select("已安装战役", "战役 · 测试");
      expect(bindings()).toEqual(["P", "E"]);
      vi.spyOn(window, "confirm").mockReturnValue(true);
      await click(".ct__tools button", "恢复");
      expect(bindings()).toEqual(["Ctrl+J", "E"]);
      await select("已安装战役", "战役 · 第二版");
      expect(bindings()).toEqual(["Y", "E"]);
      await select("已安装战役", "另一个 · 测试");
      expect(bindings()).toEqual(["L", "E"]);
      expect(api.updateHotkeyProfile).toHaveBeenCalledTimes(3);
    } finally { slots[0].variants.length = 1; }
  });

  it("切换战役时，旧战役专有配置延迟返回不能覆盖新战役", async () => {
    slots.push({ slug: "other", display_name: "其他", variants: [{ id: "v", name: "示例" }] });
    await click("button", "刷新");
    const late = pending<unknown>();
    api.readCampaignBindings.mockReturnValueOnce(late.promise);
    await select("已安装战役", "战役");
    await select("已安装战役", "其他");
    await act(async () => late.resolve({ entries: records.A, bindings: { "Fire/U": "T" }, revision: "old" }));
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("战役同名时用版本或 ID 区分保存目标", async () => {
    slots[0].variants.push({ id: "v2", name: "测试" });
    try {
      await click("button", "刷新");
      await select("已安装战役", "战役 · 测试 · v2");
      expect(api.readCampaignBindings).toHaveBeenCalledWith("A", "test", "v2");
      expect(element(".ct__head").textContent).toContain("按版本独立保存");
    } finally { slots[0].variants.length = 1; }
  });

  it("同名档只自动选择上次保存过的账号目录，页面打开不会写盘", async () => {
    api.listHotkeyProfiles.mockResolvedValue([profile("A", 10), {
      ...profile("B", 1), current: true, preferred: true, isolated: true, account: null,
    }]);
    await click("button", "刷新");
    await select("已安装战役", "战役");
    expect(bindings()).toEqual(["T", "Y"]);
    expect(api.readCampaignBindings).toHaveBeenCalledWith("B", "test", "v");
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("给客户端记录的专有命令只包括当前版本可用的改版技能，不接管移动和条件未知键", async () => {
    api.listCampaignUnits.mockResolvedValue([{
      id: "U", name: "单位", group: "升级",
      commands: ["Move", "Portal", "Mystery", "Stock"].map((button, slot) => ({
        button, name: button, slot, key: "MFBR"[slot], source: "local", binding_id: slot ? button + "/U" : "Move",
        positions: [{ card: "0", slot, action: button + ",Execute", stock: slot === 3,
          review: slot === 2 ? "脚本条件" : undefined }],
      })),
    }]);
    await select("已安装战役", "战役");
    expect(element("button", "修改按键").disabled).toBe(true);
    await click(".ct__cell:nth-child(2)");
    await click("button", "修改按键");
    await key("G");
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A",
      [{ section: "commands", id: "Portal/U", value: "G" }], [entry("Control+J,E")],
      { ...firstVersion, local_ids: ["Portal/U"] });
  });

  it("预览、取消、应用和保存只读取选中的战役版本，不等待其他模组", async () => {
    loadConflict();
    slots.push({ slug: "other", display_name: "其他", variants: [{ id: "v2", name: "示例" }] });
    await click("button", "刷新");
    await select("已安装战役", "战役");
    expect(api.listCampaignUnits).toHaveBeenCalledTimes(1);
    await click(".ct__tools button", "智能解决");
    expect(element(".sheet__note").textContent).toContain("仅检查当前战役");
    await click(".sheet__actions button", "取消");
    expect(host.querySelector(".sheet")).toBeNull();
    expect(element(".ct__head button").disabled).toBe(true);
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    expect(api.listCampaignUnits).toHaveBeenCalledTimes(1);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    await click(".ct__head button", "保存");
    expect(api.listCampaignUnits.mock.calls).toEqual([["test", "v", undefined], ["test", "v"]]);
    expect(api.updateHotkeyProfile).toHaveBeenCalledOnce();
  });

  it("从冲突清单定位到另一个分组的同格命令，预览、取消和撤销都不写入", async () => {
    api.listCampaignUnits.mockResolvedValueOnce([
      { id: "U", name: "单位", group: "默认", commands: [{ button: "Unrelated", name: "无关", key: "E", slot: 0 }] },
      { id: "V", name: "目标", group: "其他", commands: [
        { button: "Main", name: "主键", key: "W", slot: 0 },
        { button: "Alt", name: "同格", key: "Q", slot: 0 },
        { button: "Jump", name: "跳跃", key: "Q", slot: 2 },
      ] },
    ]);
    await select("已安装战役", "战役");
    const group = host.querySelector("select.ct__group") as HTMLSelectElement;
    await act(async () => { group.value = "默认"; group.dispatchEvent(new Event("change", { bubbles: true })); });
    await click("button.hotkeys__conflict");
    await click(".ct-plan__pair button", "同格");
    expect(group.value).toBe("全部");
    expect(element(".ct__editor-id").textContent).toBe("Alt");
    expect(element(".ct__cards-tab--on").title).toBe("同格 · Alt");
    await click(".ct__tools button", "智能解决");
    expect(element(".ct-plan__summary").textContent).toContain("1 → 0");
    await click(".sheet__actions button", "取消");
    expect(element(".ct__head button").disabled).toBe(true);
    await click(".ct__tools button", "查看冲突");
    await click(".sheet__actions button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    expect(element(".hotkeys__conflict").textContent).toContain("无冲突");
    expect(element(".ct__tools button", "恢复").disabled).toBe(true);
    await click(".ct__tools button", "撤销批量修改");
    expect(element(".hotkeys__conflict").textContent).toContain("战役冲突 1");
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("智能解决保护自定义按键，确认后只保存战役键，只恢复本战役的专有按键", async () => {
    loadConflict();
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    expect(host.textContent).not.toContain("网格键位");
    expect(element(".ct-plan__summary").textContent).toContain("全局键");
    await click(".sheet__actions button", "应用到草稿");
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    await click(".ct__head button");
    const expected = [{ section: "commands", id: "Heal/U", value: "Q" }];
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A", expected, [entry("Control+J,E")], firstVersion);
    await click(".ct__tools button", "恢复");
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("A · 键位.SC2Hotkeys"));
    expect(api.restoreHotkeyProfile).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    await click(".ct__tools button", "恢复");
    expect(api.restoreHotkeyProfile).toHaveBeenCalledWith("A", [entry("Control+J,E")], { ...firstVersion, revision: "1" });
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    expect(element(".ct__head button").disabled).toBe(true);
    await click("button", "刷新");
    expect(api.listCampaignUnits).toHaveBeenLastCalledWith("test", "v", "refresh");
  });

  it("未保存的智能解决草稿不会跟随切档，保存失败时保留草稿供重试", async () => {
    loadConflict();
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await select("已安装战役", "战役");
    await click(".ct__tools button", "智能解决");
    await click(".sheet__actions button", "应用到草稿");
    api.updateHotkeyProfile.mockRejectedValueOnce(new Error("档案已变更"));
    await click(".ct__head button");
    expect(element(".ct__head button").disabled).toBe(false);
    await select("游戏热键档", "B");
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    confirm.mockReturnValue(true);
    await select("游戏热键档", "B");
    expect(bindings()).toEqual(["T", "Y"]);
    expect(element(".ct__head button").disabled).toBe(true);
    expect(host.textContent).not.toContain("撤销批量修改");
    expect(api.updateHotkeyProfile).toHaveBeenCalledOnce();
    expect(api.restoreHotkeyProfile).not.toHaveBeenCalled();
  });

  it("缺默认键时可以赋键、确认新增冲突和解绑，已有冲突不重复询问", async () => {
    api.listCampaignUnits.mockResolvedValueOnce([{
      id: "U", name: "单位", group: "模组", commands: [
        { button: "Cloud", name: "毒云", key: "", missing_default: true, slot: 0 },
        { button: "Heal", name: "治疗", key: "Q", slot: 1 },
        { button: "Jump", name: "跳跃", key: "Q", slot: 2 },
      ],
    }]);
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    await select("已安装战役", "战役");
    expect(element(".ct__unbound").textContent).toBe("默认键未知");
    await click("button", "修改按键");
    await key("Q");
    expect(element(".hotkeys__conflict").textContent).toContain("冲突 1");
    await click(".ct__head button", "保存");
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("新增 1 组"));
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("毒云、治疗、跳跃"));
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A",
      [{ section: "commands", id: "Cloud/U", value: "Q" }], [entry("Control+J,E")], firstVersion);
    await click("button", "清除按键");
    await click(".ct__head button", "保存");
    expect(confirm).toHaveBeenCalledOnce();
    expect(element(".ct__unbound").textContent).toBe("未绑定");
    expect(element(".hotkeys__conflict").textContent).toContain("冲突 1");
    await select("游戏热键档", "B");
    expect(element(".ct__unbound").textContent).toBe("默认键未知");
    await select("游戏热键档", "A");
    expect(element(".ct__unbound").textContent).toBe("未绑定");
  });

  it("战役冲突跟随备用键、草稿与热键档更新，取消保存不会丢失改键", async () => {
    api.listCampaignUnits.mockResolvedValueOnce([{
      id: "U", name: "单位", group: "模组", commands: [
        { button: "Fire", name: "开火", key: "B", slot: 0 },
        { button: "Heal", name: "治疗", key: "E", slot: 1 },
        { button: "Jump", name: "跳跃", key: "Q", slot: 1 },
      ],
    }]);
    await select("已安装战役", "战役");
    expect(element(".hotkeys__conflict").textContent).toContain("冲突 1");
    expect(element(".ct__conflict-hint").textContent).toContain("治疗");
    expect(host.querySelectorAll(".ct__cell--conflict")).toHaveLength(2);
    await select("游戏热键档", "B");
    expect(host.querySelector(".hotkeys__conflict--bad")).toBeNull();
    await click("button", "修改按键");
    await key("Q");
    expect(element(".ct__conflict-hint").textContent).toContain("跳跃");
    expect(element(".ct__additional button").className).toContain("conflict");
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await click(".ct__head button", "保存");
    expect(confirm).toHaveBeenCalledOnce();
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    expect(bindings()).toEqual(["Q", "Y"]);
    await click("button", "修改按键");
    await key("Z");
    expect(host.querySelector(".hotkeys__conflict--bad")).toBeNull();
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("B", [entry("Z,Y")], [entry("T,Y")], firstVersion);
    expect(confirm).toHaveBeenCalledOnce();
  });

  it("按实际覆盖值追加或修改主键，重读后保留备用键和显式解绑", async () => {
    await select("已安装战役", "战役");
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    await click("button", "添加按键");
    await key("R");
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenCalledWith("A", [entry("Control+J,E,R")], [entry("Control+J,E")], firstVersion);
    await click("button", "修改按键");
    await key("P");
    await click(".ct__head button", "保存");
    await click("button", "刷新");
    expect(bindings()).toEqual(["P", "E", "R"]);
    await click("button", "清除按键");
    await click(".ct__head button", "保存");
    await click("button", "刷新");
    expect(bindings()).toEqual([]);
    await click(".ct__additional button");
    expect(element(".ct__editor-id").textContent).toBe("Heal");
    expect(bindings()).toEqual(["H"]);
    const loading = pending<unknown[]>();
    const units = await api.listCampaignUnits.mock.results[0].value;
    api.listCampaignUnits.mockReturnValueOnce(loading.promise);
    await click("button", "刷新");
    expect(host.querySelector(".hotkeys__conflict")).toBeNull();
    await act(async () => loading.resolve(units));
    expect(element(".ct__editor-id").textContent).toBe("Heal");
    expect(bindings()).toEqual(["H"]);
  });

  it("切档取消录制，过期响应不能影响 A 档，改回默认键时仍提示未保存", async () => {
    await select("已安装战役", "战役");
    const late = pending<HotkeyEntry[]>();
    api.readHotkeyProfile.mockReturnValueOnce(late.promise);
    await click("button", "修改按键");
    await select("游戏热键档", "B");
    expect(element("button", "修改按键").disabled).toBe(true);
    await select("游戏热键档", "A");
    await act(async () => late.resolve([entry("T,Y")]));
    await key("X");
    expect(bindings()).toEqual(["Ctrl+J", "E"]);
    await click("button", "清除按键");
    await click("button", "修改按键");
    await key("B");
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await select("游戏热键档", "B");
    expect(confirm).toHaveBeenCalledOnce();
    expect(bindings()).toEqual(["B"]);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
  });

  it("正在保存时锁定档案，写入失败后仍可重试原草稿", async () => {
    await select("已安装战役", "战役");
    const saving = pending<HotkeyEntry[]>();
    api.updateHotkeyProfile.mockReturnValueOnce(saving.promise.then(() => { throw new Error("保存失败"); }));
    await click("button", "修改按键");
    await key("P");
    await click(".ct__head button", "保存");
    expect(element('[aria-label="游戏热键档"]').disabled).toBe(true);
    expect(element("button", "清除按键").disabled).toBe(true);
    await act(async () => saving.resolve([]));
    expect(bindings()).toEqual(["P", "E"]);
    expect(element(".ct__head button", "保存").disabled).toBe(false);
    await click(".ct__head button", "保存");
    expect(api.updateHotkeyProfile).toHaveBeenLastCalledWith("A", [entry("P,E")], [entry("Control+J,E")], firstVersion);
  });

  it("档案面板切换后，不允许在读取中或读取失败时写入上一档的草稿", async () => {
    await click("button", "游戏档案");
    const profiles = document.querySelectorAll<HTMLButtonElement>(".gh__profile");
    await act(async () => profiles[0].click());
    await click(".gh__key");
    await key("Z");
    expect(element(".sheet__actions button", "保存").disabled).toBe(false);
    vi.spyOn(window, "confirm").mockReturnValue(true);
    const late = pending<HotkeyEntry[]>();
    api.readHotkeyProfile.mockReturnValueOnce(late.promise.then(() => { throw new Error("读取失败"); }));
    await act(async () => profiles[1].click());
    expect(element(".sheet__actions button", "保存").disabled).toBe(true);
    expect(document.querySelector(".gh__key")).toBeNull();
    await act(async () => late.resolve([]));
    await click(".sheet__actions button", "保存");
    expect(element(".sheet__actions button", "保存").disabled).toBe(true);
    expect(api.updateHotkeyProfile).not.toHaveBeenCalled();
    await act(async () => profiles[1].click());
    expect(element(".gh__key").textContent).toContain("T, Y");
  });
});
