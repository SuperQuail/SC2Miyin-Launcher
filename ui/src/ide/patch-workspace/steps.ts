/**
 * 分步指示的纯计算层：把流程状态折成四步的「未开始 / 进行中 / 已完成」。
 * 界面只负责把结果画出来 —— 判定规则集中在这里，才有得可测。
 */

export type StepId = "baseline" | "preview" | "paths" | "export";
export type StepState = "todo" | "active" | "done";

export type StepInput = {
  /** 已打开基线索引。 */
  hasBaseline: boolean;
  /** 已完成一次预览，且与当前基线版本一致。 */
  hasPreview: boolean;
  /** 预览结果还在，但基线索引已经变了。 */
  staleBaseline?: boolean;
  /** 最终路径里的冲突数。 */
  problemCount: number;
  /** 勾选的条目数。 */
  selectedCount: number;
  /** 本次会话已导出过补丁。 */
  exported: boolean;
};

export type Step = {
  id: StepId;
  /** 从 1 开始的序号，界面直接显示。 */
  index: number;
  title: string;
  state: StepState;
  /** 一句话说明当前状态，书面化。 */
  note: string;
};

export const STATE_TEXT: Record<StepState, string> = {
  todo: "未开始",
  active: "进行中",
  done: "已完成",
};

/**
 * 四步的判定：
 * 1 基线 —— 打开索引即完成；
 * 2 预览 —— 基线就绪后开始，预览完成即完成；
 * 3 调整路径 —— 预览后开始，无冲突即完成，有冲突则停在进行中；
 * 4 导出与聚合 —— 前三步就绪后开始，导出一次即完成。
 */
export function deriveSteps(input: StepInput): Step[] {
  const { hasBaseline, hasPreview, problemCount, exported } = input;
  return [
    {
      id: "baseline", index: 1, title: "基线索引",
      state: hasBaseline ? "done" : "active",
      note: hasBaseline ? "基线索引已打开" : "待新建或打开基线索引",
    },
    {
      id: "preview", index: 2, title: "预览变更",
      state: !hasBaseline ? "todo" : hasPreview ? "done" : "active",
      note: !hasBaseline
        ? "需先打开基线索引"
        : hasPreview ? "已预览文件变化" : input.staleBaseline ? "基线索引已变更，需重新预览" : "待预览文件变化",
    },
    {
      id: "paths", index: 3, title: "调整路径",
      state: !hasPreview ? "todo" : problemCount > 0 ? "active" : "done",
      note: !hasPreview
        ? "需先预览文件变化"
        : problemCount > 0 ? `存在 ${problemCount} 处路径冲突` : "最终路径无冲突",
    },
    {
      id: "export", index: 4, title: "导出与聚合",
      state: exported ? "done" : !hasPreview ? "todo" : "active",
      note: exported ? "本次已导出补丁" : !hasPreview ? "需先预览文件变化" : "待导出补丁",
    },
  ];
}

/** 导出不可用的原因；可导出时返回空串。 */
export function exportBlockReason(input: StepInput & { desktop: boolean }): string {
  if (!input.desktop) return "浏览器预览模式下无法导出补丁。";
  if (!input.hasBaseline) return "尚未打开基线索引。";
  if (input.staleBaseline) return "基线索引已变更，请重新打开索引后再导出。";
  if (!input.hasPreview) return "需先完成预览，确认将要写入与删除的内容。";
  if (input.problemCount > 0) return `最终路径存在 ${input.problemCount} 处冲突，需消除后方可导出。`;
  if (input.selectedCount === 0) return "未勾选任何条目，导出内容为空。";
  return "";
}
