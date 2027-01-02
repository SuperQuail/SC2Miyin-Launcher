import { formatBytes } from "../../../api/art";
import type { ImportStage } from "../../../api/types";
import "./import-progress.css";

/** 阶段在整条进度条上的区间：解压 0–12%，写入库 12–38%，写入游戏目录 38–99%，finish 才是 100%。 */
const EXTRACT_SHARE = 12;
const INSTALL_SHARE = 26;
const DEPLOY_START = EXTRACT_SHARE + INSTALL_SHARE;
const DEPLOY_END = 99;

/** 一条进度事件该画成什么：进度条取值（null = 不确定态）、阶段名与右下角说明。 */
export function progressView({
  stage,
  percent,
  files,
  totalFiles,
  bytes,
  deploy = false,
}: {
  stage: ImportStage | null;
  percent: number | null;
  files: number;
  totalFiles: number;
  bytes: number;
  /** 独立部署（启用 Mod / 停用冲突 Mod）：直接把 install-to-game 映射到 0–99%。 */
  deploy?: boolean;
}): { value: number | null; detail: string; phase: string } {
  if (stage === "finish") return { value: 100, detail: "100%", phase: "完成" };

  // 写入游戏目录是耗时主要阶段：整条进度条给这一段最大比重，按文件数推进。
  if (stage === "install-to-game") {
    const phase = "写入游戏目录";
    const detail =
      totalFiles > 0 ? "正在写入游戏目录 " + files + " / " + totalFiles : "正在写入游戏目录…";
    if (deploy) {
      if (totalFiles > 0) {
        const ratio = Math.min(Math.max(files, 0), totalFiles) / totalFiles;
        return { value: Math.min(99, Math.round(ratio * 99)), detail, phase };
      }
      return { value: null, detail, phase };
    }
    if (totalFiles > 0) {
      const ratio = Math.min(Math.max(files, 0), totalFiles) / totalFiles;
      return {
        value: DEPLOY_START + Math.round(ratio * (DEPLOY_END - DEPLOY_START)),
        detail,
        phase,
      };
    }
    return { value: null, detail, phase };
  }

  if (stage === "install") {
    const phase = "写入库";
    if (totalFiles > 0) {
      const ratio = Math.min(Math.max(files, 0), totalFiles) / totalFiles;
      return {
        value: EXTRACT_SHARE + Math.round(ratio * INSTALL_SHARE),
        detail: "安装文件 " + files + " / " + totalFiles,
        phase,
      };
    }
    // 不知道总量就只报已处理数，不编百分比
    return {
      value: null,
      detail: files > 0 ? "已安装 " + files + " 个文件" : "正在准备安装…",
      phase,
    };
  }

  if (percent !== null) {
    return stage === "extract"
      ? {
          value: Math.round((percent * EXTRACT_SHARE) / 100),
          detail: "解压中 " + percent + "%",
          phase: "解压",
        }
      : { value: percent, detail: percent + "%", phase: "安装" };
  }

  if (totalFiles > 0) {
    return {
      value: null,
      detail: "已完成 " + files + " / " + totalFiles + " 个文件 · " + formatBytes(bytes),
      phase: "准备",
    };
  }
  return { value: null, detail: "正在读取包内容…", phase: "准备" };
}

/**
 * 导入进度条（全局底部与安装页底部共用）。
 *
 * 分段按真实阶段推进：解压看百分比、写入库看已落盘文件数、写入游戏目录按文件数占
 * 38–99%，finish 才是 100%。拿不到真实数字就画不确定态 —— 这里不编进度。
 * 结束（成功 / 失败）画收尾状态，停一会儿再由 useImportProgress 收起。
 */
export function ImportProgressBar({
  stage,
  percent,
  files,
  totalFiles,
  bytes,
  outcome,
  label,
  count,
  total,
  deploy = false,
  titleDone = "导入完成",
  titleFailed = "导入失败",
}: {
  /** 当前阶段；老后端没有这一项。 */
  stage?: ImportStage | null;
  percent: number | null;
  files: number;
  totalFiles: number;
  bytes: number;
  outcome: "done" | "failed" | null;
  /** 正在装的是哪个包。 */
  label: string;
  /** 批量导入时这是第几个（1 起）；单包不传。 */
  count?: number;
  total?: number;
  /** 独立部署模式：install-to-game 直接展示 0–99% 的写入进度。 */
  deploy?: boolean;
  /** 成功收尾标题。 */
  titleDone?: string;
  /** 失败收尾标题。 */
  titleFailed?: string;
}) {
  const done = outcome === "done";
  const failed = outcome === "failed";
  const view = progressView({ stage: stage ?? null, percent, files, totalFiles, bytes, deploy });
  const value = failed ? 0 : done ? 100 : view.value;
  const indeterminate = value === null;

  const title = done ? titleDone : failed ? titleFailed : label;
  const detail = done ? "100%" : failed ? "已中止" : view.detail;
  const percentText = failed ? "已中止" : done ? "100%" : value === null ? "进行中" : value + "%";
  const prefix = count && total && total > 1 ? "第 " + count + " / " + total + " 个 · " : "";

  return (
    <div
      className={"install__progress" + (failed ? " install__progress--failed" : "")}
      role="status"
      aria-live="polite"
    >
      <div className="import-progress__head">
        <div className="import-progress__heading">
          {!done && !failed && <span className="import-progress__spinner" aria-hidden="true" />}
          <span className="import-progress__title">{title}</span>
        </div>
        <span className="import-progress__percent">{percentText}</span>
      </div>
      <div
        className={
          "progress import-progress__meter" + (indeterminate ? " progress--indeterminate" : "")
        }
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={value === null ? undefined : value}
        aria-label={title}
      >
        <div className="progress__track">
          <div
            className="progress__bar"
            style={value === null ? undefined : { width: value + "%" }}
          />
        </div>
      </div>
      <div className="import-progress__foot">
        <span className="import-progress__phase">
          {done ? "完成" : failed ? "已中止" : view.phase}
        </span>
        <span className="import-progress__detail">{prefix + detail}</span>
      </div>
    </div>
  );
}
