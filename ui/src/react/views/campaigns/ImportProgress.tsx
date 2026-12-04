/**
 * 安装进度条。
 *
 * `percent` 为 null 表示还没收到后端的进度（准备 / 解压还没开始）：这时走不确定态动画，
 * 不显示假的百分比。数值由调用方夹在 0–100，这里再夹一次 —— 进度是装饰，不接受它把界面弄坏。
 */
export function ImportProgress({ percent }: { percent: number | null }) {
  const safe =
    percent === null || !Number.isFinite(percent)
      ? null
      : Math.min(100, Math.max(0, Math.round(percent)));
  const label = safe === null ? "正在安装，请稍候" : `正在安装，已完成 ${safe}%`;
  return (
    <div
      className="import__progress"
      role="progressbar"
      aria-label="安装进度"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={safe ?? undefined}
      aria-valuetext={label}
    >
      <span className="import__progress-label">{label}</span>
      <div className="import__progress-track">
        <div
          className={"import__progress-fill" + (safe === null ? " import__progress-fill--waiting" : "")}
          style={safe === null ? undefined : { width: `${safe}%` }}
        />
      </div>
    </div>
  );
}
