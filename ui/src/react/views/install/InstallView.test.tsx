import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { IncrementalPatchImport, ImportPreview, ImportedVariant, SlotView, Variant } from "../../../api/types";
import { InstallView } from "./InstallView";

/**
 * 批量安装的**接线**测试。
 *
 * 重点只有一个：一次拖进来好几个包时，**每一行独立成败** ——
 * 一个包失败必须记在它自己那一行，后面的照装。这种"中间停下来了"的 bug
 * 编译和类型都过得去（循环里少个 try/catch 而已），只能真的挂起来点一下。
 */

const prepareImport =
  vi.fn<(path: string, entry?: string, password?: string | null) => Promise<ImportPreview>>();
const importPackageWith = vi.fn<
  (
    path: string,
    slot: string | null,
    mode: string,
    password?: string | null,
    name?: string | null,
  ) => Promise<ImportedVariant>
>();
const inspectIncrementalPatch = vi.fn<(path: string) => Promise<IncrementalPatchImport | null>>();
const listVariantVersions = vi.fn();
const previewVariantVersion = vi.fn();
const manageVariantVersion = vi.fn();
const importPatch = vi.fn();
const pickPackage = vi.fn<() => Promise<string | null>>();

/** 进度订阅的处理器：测试里手动喂事件，验证「后端报进度 → 底部进度条」。 */
const progressHandlers = vi.hoisted(
  () =>
    new Set<
      (event: { percent?: number | null; files?: number; totalFiles?: number; bytes?: number }) => void
    >(),
);

vi.mock("../../../api/bridge", () => ({
  api: {
    onImportProgress: (
      handler: (event: {
        percent?: number | null;
        files?: number;
        totalFiles?: number;
        bytes?: number;
      }) => void,
    ) => {
      progressHandlers.add(handler);
      return Promise.resolve(() => {
        progressHandlers.delete(handler);
      });
    },
    prepareImport: (path: string, entry?: string, password?: string | null) =>
      prepareImport(path, entry, password),
    importPackageWith: (
      path: string,
      slot: string | null,
      mode: string,
      password?: string | null,
      name?: string | null,
    ) => importPackageWith(path, slot, mode, password, name),
    inspectIncrementalPatch: (path: string) => inspectIncrementalPatch(path),
    listVariantVersions: (...args: unknown[]) => listVariantVersions(...args),
    previewVariantVersion: (...args: unknown[]) => previewVariantVersion(...args),
    manageVariantVersion: (...args: unknown[]) => manageVariantVersion(...args),
    importPatch: (...args: unknown[]) => importPatch(...args),
    pickPackage: () => pickPackage(),
    pickPackageFolder: () => Promise.resolve(null),
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const slots: SlotView[] = ["hots", "custom"].map((slug) => ({
  slug,
  display_name: slug === "hots" ? "虫群之心" : "自制战役",
  sub_directory: null,
  variants: [],
  active: null,
  active_name: null,
  notice: null,
}));

/** 一个包的预检结果；slot 传 null 就是"认不出归属"。 */
function preview(path: string, slot: string | null, name: string, withConflict = false): ImportPreview {
  return {
    path,
    source: slot ? "inferred" : "manual",
    slot,
    conflict: withConflict
      ? {
          existing_id: "old",
          existing_name: name,
          existing_version: "1.0",
          incoming_version: "2.0",
          same_id: true,
          relation: "newer",
        }
      : null,
    inspection: {
      path,
      installable: true,
      format: "ccm",
      name,
      author: "某作者",
      version: "2.0",
      description: null,
      campaign_type: "hots",
      kind: "campaign",
      id: null,
      requires: [],
      priority: null,
      payloads: [],
      identification: slot
        ? { campaign_type: "hots", evidence: "map_dependency", detail: "Swarm Story" }
        : null,
      cover: null,
      tags: [],
      suggested_slot: slot,
      content_root: "",
      suggested_dir_name: name,
      map_count: 8,
      map_count_note: null,
      mod_count: 1,
      entry_count: 9,
      unpacked_bytes: 1024,
      issues: [],
    },
  } as unknown as ImportPreview;
}

/** 加密包：预检回来的那一份（needs_password + 稳定 issue code）。 */
function lockedPreview(path: string): ImportPreview {
  const base = preview(path, "hots", "加密包");
  return {
    ...base,
    inspection: {
      ...base.inspection,
      installable: false,
      needs_password: true,
      issues: [
        {
          level: "broken",
          code: "PASSWORD_REQUIRED",
          message: "这个压缩包有密码，请输入密码后再导入",
          hint: null,
        },
      ],
    },
  };
}

const variant = { id: "v", name: "装好的" } as unknown as Variant;

const mounted: Array<() => Promise<void>> = [];
const notify = vi.fn<(kind: "info" | "success" | "warning" | "error", message: string) => void>();
const onInstalled = vi.fn<(slot: string) => void>();
const newMod = vi.fn<(slot: string, id: string) => void>();

afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
});

beforeEach(() => {
  prepareImport.mockReset();
  importPackageWith.mockReset();
  pickPackage.mockReset();
  inspectIncrementalPatch.mockReset().mockResolvedValue(null);
  listVariantVersions.mockReset().mockResolvedValue({ current: { id: "current", version: "1.0" } });
  previewVariantVersion.mockReset();
  manageVariantVersion.mockReset().mockResolvedValue([]);
  importPatch.mockReset().mockResolvedValue(undefined);
  notify.mockClear();
  onInstalled.mockClear();
  newMod.mockClear();
  progressHandlers.clear();
});

/** 让 hook 里的异步（预检、安装）跑完。 */
async function flush(times = 4): Promise<void> {
  for (let index = 0; index < times; index += 1) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
}

async function mount(paths: string[], available = slots): Promise<void> {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(
      createElement(InstallView, {
        entry: "campaign" as const,
        slots: available,
        droppedPackages: paths,
        consumeDropped: () => undefined,
        notify,
        onBack: () => undefined,
        onInstalled,
        onNewMod: newMod,
      }),
    );
  });
  mounted.push(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
  await flush();
}

/** 点底部那个主按钮（单个包时是「导入」，多个包时是「全部导入」）。 */
async function clickPrimary(): Promise<void> {
  const button = document.querySelector<HTMLButtonElement>(".install__foot .btn-primary");
  if (!button) throw new Error("没有主按钮");
  await act(async () => {
    button.click();
  });
  await flush();
}

const rows = () => [...document.querySelectorAll(".install__row")];

describe("批量安装", () => {
  it("两个包：一个装上一个失败，成功的那个真的被装了，失败的记在它自己那行", async () => {
    prepareImport.mockImplementation(async (path) =>
      path === "good.zip" ? preview(path, "hots", "好包") : preview(path, "custom", "坏包"),
    );
    importPackageWith.mockImplementation(async (path) => {
      if (path === "bad.zip") throw new Error("压缩包坏了：CRC 校验失败");
      return { variant, warnings: [] };
    });

    await mount(["good.zip", "bad.zip"]);
    expect(rows()).toHaveLength(2);

    await clickPrimary();

    // 两个都试过，而且顺序就是清单顺序 —— 一个失败没有把后面那个带停
    expect(importPackageWith.mock.calls.map((call) => call[0])).toEqual(["good.zip", "bad.zip"]);
    expect(importPackageWith).toHaveBeenCalledWith("good.zip", "hots", "overwrite", null, null);
    // 有失败就不回来源页（留在这一页让用户看见哪几行红了）
    expect(onInstalled).not.toHaveBeenCalled();
    expect(newMod).toHaveBeenCalledExactlyOnceWith("hots", variant.id);
    // toast 说清是哪个包、为什么
    const warning = notify.mock.calls.find((call) => call[0] === "warning");
    expect(warning).toBeTruthy();
    expect(String(warning?.[1])).toContain("坏包");
    expect(String(warning?.[1])).toContain("CRC");
    // 行上也留着结果
    const text = document.body.textContent ?? "";
    expect(text).toContain("✓ 已导入");
    expect(text).toContain("✗ 失败：压缩包坏了：CRC 校验失败");
  });

  it("全部成功：整批一个 toast，装完回来源页", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "包" + path));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["a.zip", "b.zip", "c.zip"]);
    await clickPrimary();

    expect(importPackageWith).toHaveBeenCalledTimes(3);
    expect(notify).toHaveBeenCalledWith("success", "已导入 3 个包");
    expect(newMod).toHaveBeenCalledExactlyOnceWith("hots", variant.id);
    expect(onInstalled).toHaveBeenCalledTimes(1);
    expect(onInstalled).toHaveBeenCalledWith("hots");
  });

  it("认不出归属的那行：没选战役就只算它失败，别的照装", async () => {
    prepareImport.mockImplementation(async (path) =>
      path === "unknown.zip" ? preview(path, null, "认不出的包") : preview(path, "hots", "认得出的包"),
    );
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["unknown.zip", "known.zip"]);
    // 那一行的下拉是空的，别的行预选好了
    const selects = [...document.querySelectorAll<HTMLSelectElement>(".install__row-select")];
    expect(selects.map((select) => select.value)).toEqual(["", "hots"]);
    expect(document.body.textContent).toContain("无法自动识别");

    await clickPrimary();

    // 认得出的那个照装上了
    expect(importPackageWith).toHaveBeenCalledTimes(1);
    expect(importPackageWith).toHaveBeenCalledWith("known.zip", "hots", "overwrite", null, null);
    expect(document.body.textContent).toContain("尚未选择目标战役，请选择后重试");
  });

  it("校验就失败的包：那行报「无法读取该包」，别的照装", async () => {
    prepareImport.mockImplementation(async (path) => {
      if (path === "broken.zip") throw new Error("不是压缩包");
      return preview(path, "hots", "正常的包");
    });
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["broken.zip", "ok.zip"]);
    expect(document.body.textContent).toContain("无法读取该包");
    expect(document.body.textContent).toContain("不是压缩包");

    await clickPrimary();

    // 预检失败的不会被拿去装，正常的那个照装
    expect(importPackageWith.mock.calls.map((call) => call[0])).toEqual(["ok.zip"]);
    const error = notify.mock.calls.find((call) => call[0] === "warning");
    expect(String(error?.[1])).toContain("broken.zip");
  });

  it("冲突整批一个选择：清单顶上给一次，有冲突的行有标记", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "包" + path, true));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["a.zip", "b.zip"]);
    const choices = [...document.querySelectorAll("input[type=radio]")].map((input) => (input as HTMLInputElement).value);
    expect(choices).toEqual(["overwrite", "rename"]);
    expect(document.querySelectorAll(".install__row .install__tag--warn")).toHaveLength(2);

    // 切成"重命名后导入"，整批按这个跑
    const rename = [...document.querySelectorAll<HTMLInputElement>("input[type=radio]")].find(
      (input) => input.value === "rename",
    );
    await act(async () => {
      rename?.click();
    });
    await clickPrimary();
    expect(importPackageWith).toHaveBeenCalledWith("a.zip", "hots", "rename", null, null);
    expect(importPackageWith).toHaveBeenCalledWith("b.zip", "hots", "rename", null, null);
  });

  it("同一个文件进来两次是两行，各行独立（不能拿路径当身份）", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "同一个包"));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["dup.zip", "dup.zip"]);
    expect(rows()).toHaveLength(2);

    await clickPrimary();
    expect(importPackageWith).toHaveBeenCalledTimes(2);
    expect(importPackageWith.mock.calls.map((call) => call[0])).toEqual(["dup.zip", "dup.zip"]);
  });

  it("单个包：按钮还是「导入」，装完照样回来源页", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "一个包"));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["one.zip"]);
    expect(document.querySelector(".install__foot .btn-primary")?.textContent).toBe("导入");

    await clickPrimary();
    expect(notify).toHaveBeenCalledWith("success", "已导入：一个包");
    expect(onInstalled).toHaveBeenCalledWith("hots");
  });

  it("单个包：冲突选择也在这张表里", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "一个包", true));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["one.zip"]);
    expect(document.body.textContent).toContain("战役库中已有同名包");
    const rename = [...document.querySelectorAll<HTMLInputElement>("input[type=radio]")].find(
      (input) => input.value === "rename",
    );
    await act(async () => {
      rename?.click();
    });
    await clickPrimary();
    expect(importPackageWith).toHaveBeenCalledWith("one.zip", "hots", "rename", null, null);
  });
});

describe("安装进度", () => {
  it("导入时页面底部出现进度条：百分比 → 100% → 收起", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "大包"));
    let finish: ((value: ImportedVariant) => void) | undefined;
    importPackageWith.mockImplementation(
      () =>
        new Promise<ImportedVariant>((resolve) => {
          finish = resolve;
        }),
    );

    await mount(["big.zip"]);
    expect(document.querySelector(".install__progress"), "还没开始导入，不该有进度条").toBeNull();

    await clickPrimary();
    const bar = document.querySelector(".install__progress");
    expect(bar, "导入开始后底部要有进度条").not.toBeNull();
    expect(bar?.querySelector(".progress--indeterminate"), "还没收到进度：不确定态").not.toBeNull();
    expect(bar?.textContent).toContain("正在导入「大包」");

    // 后端报来解压百分比
    await act(async () => {
      for (const handler of progressHandlers) handler({ percent: 42 });
    });
    expect(document.querySelector(".install__progress")?.textContent).toContain("42%");

    // 装完了：100% 的收尾状态
    await act(async () => {
      finish?.({ variant, warnings: [] });
    });
    await flush();
    expect(document.querySelector(".install__progress")?.textContent).toContain("导入完成");
    expect(
      document.querySelector(".install__progress [role='progressbar']")?.getAttribute("aria-valuenow"),
    ).toBe("100");

    // 停留一会儿再收起（LINGER_MS = 1500）
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 1700));
    });
    expect(document.querySelector(".install__progress"), "结束后要收起").toBeNull();
  });
});

describe("两种形态（同一套预检与安装逻辑，两种壳）", () => {
  beforeEach(() => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "包" + path));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });
  });

  it("一个包：带封面的居中属性表（不是清单）", async () => {
    await mount(["one.zip"]);

    expect(document.querySelector(".install__cover"), "要有封面").not.toBeNull();
    expect(document.querySelectorAll(".install__rows .field--row").length, "属性表一行行排着").toBeGreaterThanOrEqual(5);
    expect(document.body.textContent).toContain("导入到");
    expect(document.body.textContent).toContain("战役名称");
    expect(document.body.textContent).toContain("所属战役");
    expect(document.body.textContent).toContain("模组随战役一起导入，启用战役时写入游戏目录");
    expect(document.querySelectorAll(".install__row"), "单包不该是清单").toHaveLength(0);
    expect(document.querySelector(".install__foot .btn-primary")?.textContent).toBe("导入");
    expect(document.querySelector(".install__foot .btn-text")?.textContent).toBe("重新选择文件");
  });

  it("同一拍里连加两个包：两行各自独立（编号不能撞）", async () => {
    pickPackage.mockResolvedValue("picked.zip");
    await mount([]);
    const drop = document.querySelector<HTMLButtonElement>(".install__drop");
    await act(async () => {
      drop?.click();
      drop?.click(); // 同一拍里两次：编号用 state 的话两行会撞在一起
    });
    await flush();

    expect(document.querySelectorAll(".install__row")).toHaveLength(2);
    // 移除只删掉自己那一行
    const remove = document.querySelector<HTMLButtonElement>(".install__row-side button");
    await act(async () => {
      remove?.click();
    });
    await flush();
    expect(document.querySelectorAll(".install__row")).toHaveLength(0);
    expect(document.querySelector(".install__cover")).not.toBeNull();
  });

  it("两个及以上：清单（没有封面，主按钮是全部导入）", async () => {
    await mount(["a.zip", "b.zip"]);

    expect(document.querySelectorAll(".install__row")).toHaveLength(2);
    expect(document.querySelector(".install__cover"), "清单不摆封面").toBeNull();
    expect(document.querySelector(".install__foot .btn-primary")?.textContent).toBe("全部导入（2）");
  });

  it("从两个删回一个：切回属性表", async () => {
    await mount(["a.zip", "b.zip"]);

    const remove = document.querySelector<HTMLButtonElement>(".install__row-side button");
    await act(async () => {
      remove?.click();
    });
    await flush();

    expect(document.querySelectorAll(".install__row")).toHaveLength(0);
    expect(document.querySelector(".install__cover"), "删回一个就该是属性表").not.toBeNull();
    expect(document.querySelector(".install__foot .btn-primary")?.textContent).toBe("导入");
  });
});

describe("战役名称可编辑", () => {
  /** 受控 input 只能用原生 setter 改值，React 才收得到 input 事件。 */
  async function rename(input: HTMLInputElement, value: string): Promise<void> {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    await act(async () => {
      setter?.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }

  it("单个包：改名后随导入提交，成功提示用新名字", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "包内标题"));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });
    await mount(["one.zip"]);

    const input = document.querySelector<HTMLInputElement>('input[aria-label="战役名称"]');
    expect(input, "战役名称要可编辑").not.toBeNull();
    expect(input?.value).toBe("包内标题");
    await rename(input as HTMLInputElement, "我改的名字");

    await clickPrimary();
    expect(importPackageWith).toHaveBeenCalledWith(
      "one.zip",
      "hots",
      "overwrite",
      null,
      "我改的名字",
    );
    expect(notify).toHaveBeenCalledWith("success", "已导入：我改的名字");
  });

  it("清单：每行各自改名，互不影响", async () => {
    prepareImport.mockImplementation(async (path) => preview(path, "hots", "包" + path));
    importPackageWith.mockResolvedValue({ variant, warnings: [] });
    await mount(["a.zip", "b.zip"]);

    const inputs = [...document.querySelectorAll<HTMLInputElement>('input[aria-label^="战役名称"]')];
    expect(inputs).toHaveLength(2);
    await rename(inputs[0], "甲");
    await rename(inputs[1], "乙");

    await clickPrimary();
    expect(importPackageWith).toHaveBeenCalledWith("a.zip", "hots", "overwrite", null, "甲");
    expect(importPackageWith).toHaveBeenCalledWith("b.zip", "hots", "overwrite", null, "乙");
  });
});

describe("加密包", () => {
  /** 受控 input 只能用原生 setter 改值，React 才收得到 input 事件。 */
  async function type(input: HTMLInputElement, value: string): Promise<void> {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    await act(async () => {
      setter?.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }

  function button(text: string): HTMLButtonElement | undefined {
    return [...document.querySelectorAll("button")].find((item) => item.textContent === text);
  }

  it("先要密码；填对了重新预检，装的时候把密码带上", async () => {
    // 没有密码就回加密包；给了密码就当解开了
    prepareImport.mockImplementation(async (path, _entry, password) =>
      password ? preview(path, "hots", "加密包") : lockedPreview(path),
    );
    importPackageWith.mockResolvedValue({ variant, warnings: [] });

    await mount(["locked.zip"]);

    // 预检回 needs_password -> 密码框自己弹出来（用户不用去找按钮）
    expect(document.body.textContent).toContain("该包已加密");
    const input = document.querySelector<HTMLInputElement>(".sheet input[type='password']");
    expect(input, "要有密码输入框").not.toBeNull();

    await type(input as HTMLInputElement, "miyin");
    await act(async () => {
      button("解锁")?.click();
    });
    await flush();

    // 带着密码重新预检了一次，密码框关上
    expect(prepareImport).toHaveBeenLastCalledWith("locked.zip", "campaign", "miyin");
    expect(document.querySelector(".sheet input[type='password']"), "解锁后关掉").toBeNull();

    await clickPrimary();
    // 安装时密码要一起传下去 —— 不然后端又只能报"需要密码"
    expect(importPackageWith).toHaveBeenCalledWith("locked.zip", "hots", "overwrite", "miyin", null);
  });

  it("密码不对：错误留在框里，可以再试", async () => {
    prepareImport.mockImplementation(async (path, _entry, password) =>
      password === "miyin" ? preview(path, "hots", "加密包") : lockedPreview(path),
    );

    await mount(["locked.zip"]);
    const input = document.querySelector<HTMLInputElement>(".sheet input[type='password']");
    await type(input as HTMLInputElement, "wrong");
    await act(async () => {
      button("解锁")?.click();
    });
    await flush();

    // 框还在，并且说清了原因
    expect(document.querySelector(".sheet input[type='password']")).not.toBeNull();
    expect(document.body.textContent).toContain("密码错误，请重新输入");
    // 这个包仍然不可装
    expect(document.querySelector<HTMLButtonElement>(".install__foot .btn-primary")?.disabled).toBe(
      true,
    );
  });
});

it("增量包允许已启用目标，切换目标后只按确认的版本更新并保留旧版", async () => {
  inspectIncrementalPatch.mockResolvedValue({
    mod_name: "演示战役",
    available_from_versions: ["1.0"],
    targets: [{ slot: "hots", variant_id: "v", variant_name: "演示战役", current_version: "1.0", target_versions: ["2.0", "10.0"] }],
  });
  previewVariantVersion.mockImplementation(async (_slot, _id, _path, version) => ({
    incremental: true, name: "演示战役", version, writes: 3, deletes: 1, bytes: 1000,
  }));

  await mount(["incremental.zip"], targets);
  expect(prepareImport).not.toHaveBeenCalled();
  expect(previewVariantVersion).toHaveBeenLastCalledWith("hots", "v", "incremental.zip", "10.0");
  const confirm = document.querySelector<HTMLButtonElement>(".install__foot .btn-primary");
  expect(confirm?.disabled).toBe(false);
  expect(document.body.textContent).toContain("将保留当前版本");
  expect(document.body.textContent).toContain("更新后保持此 Mod 启用");
  const version = document.querySelector<HTMLButtonElement>('[aria-label="目标版本"]');
  await act(async () => version?.click());
  const option = [...document.querySelectorAll<HTMLButtonElement>('[role="option"]')].find((item) => item.textContent === "2.0");
  expect(option).toBeDefined();
  await act(async () => option?.click());
  expect(previewVariantVersion).toHaveBeenLastCalledWith("hots", "v", "incremental.zip", "2.0");
  expect(confirm?.disabled).toBe(false);
  await clickPrimary();
  expect(newMod).not.toHaveBeenCalled();
  expect(manageVariantVersion).toHaveBeenCalledWith({
    path: "incremental.zip", slot: "hots", variantId: "v", expected: "current",
    action: { kind: "import", preview: expect.objectContaining({ incremental: true, version: "2.0" }) },
  });
  expect(onInstalled).toHaveBeenCalledWith("hots");
});

const targets = slots.map((slot) => ({ ...slot, variants: [variant], enabled_variants: ["v"] }));

async function selectMod(row: number, target: string) {
  const select = document.querySelectorAll<HTMLSelectElement>(".install__row-select")[row];
  await act(async () => {
    select.value = target;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

function mockOverlay() {
  prepareImport.mockImplementation(async (path) => {
    const base = preview(path, "hots", "覆盖补丁");
    return { ...base, inspection: { ...base.inspection, kind: "patch" } };
  });
}

it("普通补丁即便预检带槽位也必须选择目标 Mod", async () => {
  mockOverlay();
  await mount(["overlay.zip"], targets);
  expect(document.querySelector<HTMLSelectElement>(".install__row-select")?.value).toBe("");
  expect(document.body.textContent).not.toContain("模组随战役一起导入");
  await clickPrimary();
  expect(importPatch).not.toHaveBeenCalled();
  await selectMod(0, "hots/v");
  expect(document.body.textContent).toContain("自动应用补丁变更");
  await clickPrimary();
  expect(newMod).not.toHaveBeenCalled();
  expect(importPatch).toHaveBeenCalledWith("overlay.zip", null, "hots", "v", null);
  expect(importPackageWith).not.toHaveBeenCalled();
  expect(onInstalled).toHaveBeenCalledWith("hots");
});

it("批量导入逐个选目标，未选的一行保留在页面，不重复导入成功项", async () => {
  mockOverlay();
  await mount(["first.zip", "second.zip"], targets);
  await selectMod(1, "custom/v");
  await clickPrimary();
  expect(importPatch).toHaveBeenCalledTimes(1);
  expect(importPatch).toHaveBeenCalledWith("second.zip", null, "custom", "v", null);
  expect(onInstalled).not.toHaveBeenCalled();
  await selectMod(0, "hots/v");
  await clickPrimary();
  expect(importPatch).toHaveBeenCalledTimes(2);
  expect(importPatch).toHaveBeenLastCalledWith("first.zip", null, "hots", "v", null);
  expect(onInstalled).toHaveBeenCalledWith("hots");
});

it("没有已导入的 Mod 时不会将普通补丁导入全库", async () => {
  mockOverlay();
  await mount(["overlay.zip"]);
  expect(document.body.textContent).toContain("请先导入目标 Mod");
  await clickPrimary();
  expect(importPatch).not.toHaveBeenCalled();
});

it("安装失败、仅覆盖已有包都不会触发首次管理引导", async () => {
  prepareImport.mockImplementation(async (path) => preview(path, "hots", "演示包"));
  importPackageWith.mockRejectedValueOnce(new Error("文件占用")).mockResolvedValue({ variant, warnings: [] });
  await mount(["替换.zip"], targets);
  expect(newMod).not.toHaveBeenCalled();
  await clickPrimary();
  expect(newMod).not.toHaveBeenCalled();
  await clickPrimary();
  expect(importPackageWith).toHaveBeenCalledTimes(2);
  expect(newMod).not.toHaveBeenCalled();
});
it("分卷缺失只显示一行，补齐后重新预检并只导入一次", async () => {
  const invoke = vi.fn();
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const group = { path: "包.7z.001", bytes: 4096, count: 3, stamp: "ready", error: null };
  invoke.mockResolvedValueOnce([
    { ...group, count: 2, error: "缺少分卷：包.7z.002" },
  ]).mockResolvedValue([group]);
  prepareImport.mockImplementation(async path => preview(path, "hots", "分卷战役"));
  importPackageWith.mockResolvedValue({ variant, warnings: [] });
  await mount(["包.7z.003", group.path]);
  expect(document.body.textContent).toContain("缺少分卷：包.7z.002");
  expect(prepareImport).not.toHaveBeenCalled();
  const retry = [...document.querySelectorAll("button")].find(b => b.textContent === "重新检测")!;
  await act(async () => retry.click());
  await flush();
  expect(document.body.textContent).toContain("已找到 3 卷");
  expect(prepareImport).toHaveBeenCalledOnce();
  await clickPrimary();
  expect(importPackageWith).toHaveBeenCalledOnce();
  expect(invoke).toHaveBeenCalledTimes(3);
  vi.unstubAllGlobals();
});
