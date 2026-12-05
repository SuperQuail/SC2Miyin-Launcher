import { formatBytes } from "../../../api/art";
import { Progress } from "../../ui";

/**
 * 导入进度条（安装页最底部那一条）。
 *
 * 三种状态：解压拿得到百分比就画百分比；拿不到就画不确定态 + 已完成文件数；
 * 结束（成功 / 失败）画收尾状态，停一会儿再由 useImportProgress 收起。
 * 百分比只画后端报来的真实值 —— 这里不编进度。
 */
export function ImportProgressBar({
  percent,
  files,
  totalFiles,
  bytes,
  outcome,
  label,
  count,
  total,
}: {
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
}) {
  const done = outcome === "done";
  const failed = outcome === "failed";

  const title = done ? "导入完成" : failed ? "导入失败" : label;
  const detail = done
    ? "100%"
    : failed
      ? "已中止"
      : percent !== null
        ? percent + "%"
        : totalFiles > 0
          ? "已完成 " + files + " / " + totalFiles + " 个文件 · " + formatBytes(bytes)
          : "正在读取包内容…";

  return (
    <div
      className={"install__progress" + (failed ? " install__progress--failed" : "")}
      role="status"
      aria-live="polite"
    >
      <Progress
        value={failed ? 0 : done ? 100 : percent}
        label={title}
        detail={(count && total && total > 1 ? "第 " + count + " / " + total + " 个 · " : "") + detail}
      />
    </div>
  );
}
