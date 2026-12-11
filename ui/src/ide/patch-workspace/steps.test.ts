import { describe, expect, it } from "vitest";

import { deriveSteps, exportBlockReason, STATE_TEXT, type StepInput } from "./steps";

const base: StepInput = {
  hasBaseline: false,
  hasPreview: false,
  problemCount: 0,
  selectedCount: 0,
  exported: false,
};

const stateOf = (steps: ReturnType<typeof deriveSteps>, id: string) => steps.find((step) => step.id === id)!;

describe("分步指示", () => {
  it("一开始只有第一步在进行中", () => {
    const steps = deriveSteps(base);
    expect(steps.map((step) => step.state)).toEqual(["active", "todo", "todo", "todo"]);
    expect(steps.map((step) => step.index)).toEqual([1, 2, 3, 4]);
    expect(stateOf(steps, "baseline").note).toContain("待新建或打开");
  });

  it("打开基线后第二步进行中", () => {
    const steps = deriveSteps({ ...base, hasBaseline: true });
    expect(steps.map((step) => step.state)).toEqual(["done", "active", "todo", "todo"]);
  });

  it("预览完成后第三步完成、第四步进行中", () => {
    const steps = deriveSteps({ ...base, hasBaseline: true, hasPreview: true, selectedCount: 3 });
    expect(steps.map((step) => step.state)).toEqual(["done", "done", "done", "active"]);
    expect(stateOf(steps, "paths").note).toBe("最终路径无冲突");
  });

  it("有冲突时第三步停在进行中并写明数量", () => {
    const steps = deriveSteps({ ...base, hasBaseline: true, hasPreview: true, selectedCount: 3, problemCount: 2 });
    expect(stateOf(steps, "paths").state).toBe("active");
    expect(stateOf(steps, "paths").note).toBe("存在 2 处路径冲突");
  });

  it("导出一次后第四步完成", () => {
    const steps = deriveSteps({ ...base, hasBaseline: true, hasPreview: true, selectedCount: 1, exported: true });
    expect(stateOf(steps, "export").state).toBe("done");
    expect(stateOf(steps, "export").note).toBe("本次已导出补丁");
  });

  it("基线变更后第二步回到进行中并说明原因", () => {
    const steps = deriveSteps({ ...base, hasBaseline: true, hasPreview: false, staleBaseline: true });
    expect(stateOf(steps, "preview").state).toBe("active");
    expect(stateOf(steps, "preview").note).toContain("基线索引已变更");
  });

  it("状态词只有三档", () => {
    expect(Object.values(STATE_TEXT)).toEqual(["未开始", "进行中", "已完成"]);
  });
});

describe("导出拦截原因", () => {
  const ready: StepInput & { desktop: boolean } = {
    ...base, hasBaseline: true, hasPreview: true, selectedCount: 2, desktop: true,
  };

  it("一切就绪时不拦截", () => {
    expect(exportBlockReason(ready)).toBe("");
  });

  it("逐条给出书面化原因", () => {
    expect(exportBlockReason({ ...ready, desktop: false })).toContain("浏览器预览模式");
    expect(exportBlockReason({ ...ready, hasBaseline: false })).toBe("尚未打开基线索引。");
    expect(exportBlockReason({ ...ready, hasPreview: false })).toContain("需先完成预览");
    expect(exportBlockReason({ ...ready, staleBaseline: true })).toContain("基线索引已变更");
    expect(exportBlockReason({ ...ready, problemCount: 3 })).toBe("最终路径存在 3 处冲突，需消除后方可导出。");
    expect(exportBlockReason({ ...ready, selectedCount: 0 })).toBe("未勾选任何条目，导出内容为空。");
  });
});
