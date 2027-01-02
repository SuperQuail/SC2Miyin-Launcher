import { formatBytes } from "../../../api/art";
import type { ImportStage } from "../../../api/types";
import { Progress } from "../../ui";

/** 整条进度条怎么分段：解压 0–60%，安装拷贝 60–99%，只有 finish 是 100%。 */
const EXTRACT_SHARE = 60;
const INSTALL_SHARE = 39;

/** 一条进度事件该画成什么：进度条取值（null = 不确定态）+ 右下角说明。 */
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
}): { value: number | null; detail: string } {
  if (stage === "finish") return { value: 100, detail: "100%" };

  // 覆盖已启用版本时，库写完之后还要往游戏目录铺一遍 —— 这一段没走完不能算 100%。
  if (stage === "install-to-game") {
    const detail =
      totalFiles > 0 ? "正在写入游戏目录 " + files + " / " + totalFiles : "正在写入游戏目录…";
    if (deploy) {
      if (totalFiles > 0) {
        const ratio = Math.min(files, totalFiles) / totalFiles;
        return { value: Math.min(99, Math.round(ratio * 99)), detail };
      }
      return { value: null, detail };
    }
    return { value: INSTALL_SHARE + EXTRACT_SHARE, detail };
  }

  if (stage === "install") {
    if (totalFiles > 0) {
      const ratio = Math.min(files, totalFiles) / totalFiles;
      return {
        value: EXTRACT_SHARE + Math.round(ratio * INSTALL_SHARE),
        detail: "安装文件 " + files + " / " + totalFiles,
      };
    }
    // 不知道总量就只报已处理数，不编百分比
    return { value: null, detail: files > 0 ? "已安装 " + files + " 个文件" : "正在准备安装…" };
  }

  if (percent !== null) {
    return stage === "extract"
      ? { value: Math.round((percent * EXTRACT_SHARE) / 100), detail: "解压中 " + percent + "%" }
      : { value: percent, detail: percent + "%" };
  }

  if (totalFiles > 0) {
    return {
      value: null,
      detail: "已完成 " + files + " / " + totalFiles + " 个文件 · " + formatBytes(bytes),
    };
  }
  return { value: null, detail: "正在读取包内容…" };
}

/**
 * 导入进度条（安装页最底部那一条）。
 *
 * 三个阶段各画各的：解压看百分比、安装看已搬走的文件数、finish 才是 100%。
 * 拿不到真实数字就画不确定态 —— 这里不编进度。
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

  const title = done ? titleDone : failed ? titleFailed : label;
  const detail = done ? "100%" : failed ? "已中止" : view.detail;

  return (
    <div
      className={"install__progress" + (failed ? " install__progress--failed" : "")}
      role="status"
      aria-live="polite"
    >
      <Progress
        value={failed ? 0 : done ? 100 : view.value}
        label={title}
        detail={(count && total && total > 1 ? "第 " + count + " / " + total + " 个 · " : "") + detail}
      />
    </div>
  );
}
