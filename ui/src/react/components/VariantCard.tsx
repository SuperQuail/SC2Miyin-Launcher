import { useEffect, useState, type MouseEvent as ReactMouseEvent } from "react";

import { formatBytes, slotArt } from "../../api/art";
import { api } from "../../api/bridge";
import type { CompanionRunning, SlotView, Variant } from "../../api/types";
import { Button } from "../ui";
import "./variant-card.css";

/**
 * 改版 / 版本卡片（React 版，从 `components/VariantCard.vue` 整块迁过来）。
 *
 * 官方四大战役的玩家条目叫「改版」，自制战役的条目叫「版本」（统一术语）。
 *
 * 包内自带封面（data URL）；没有就用该战役的官方美术。
 */
/** 按钮禁用时说明原因；能点时不给悬停提示，省得与按钮文案重复。 */
function companionIssue(variant: Variant): string | undefined {
  const companion = variant.companion;
  if (!companion) return undefined;
  if (companion.error?.trim()) return companion.error.trim();
  if (companion.version !== 1) {
    return companion.version == null
      ? "控制面板声明缺少契约版本（当前支持 v1）"
      : `控制面板契约版本为 v${companion.version}，当前仅支持 v1`;
  }
  return undefined;
}

/** 按钮禁用时说明原因；能点时不给悬停提示，省得与按钮文案重复。 */
/** 这个版本有没有 web 面板可进：老索引没有 panel 字段，按有面板处理。 */
function hasPanel(variant: Variant): boolean {
  const companion = variant.companion;
  if (!companion) return false;
  if (companion.panel === true) return true;
  if (companion.panel === false) return false;
  // 老索引：只有 exe、没有面板信息时，按「没有面板」处理（否则会同时出现两组按钮）
  return !companion.exe;
}

function companionHint(variant: Variant, active: boolean): string | undefined {
  if (!variant.companion) return "这个版本没有自带控制面板";
  return companionIssue(variant) ?? (active ? undefined : "先启用该版本，再进入控制面板");
}

export function VariantCard({
  slot,
  variant,
  active,
  selected,
  onPick,
  onActivate,
  onDrop,
  onMenu,
  onCompanion,
  onCompanionBrowser,
  companionRunning,
  onCompanionStop,
}: {
  slot: SlotView;
  /** null 表示「原版战役」这张卡片。 */
  variant: Variant | null;
  active: boolean;
  selected: boolean;
  onPick: () => void;
  /** 双击：直接启用这一份（已经启用的就不重复动作）。 */
  onActivate: () => void;
  onDrop: () => void;
  onMenu: (event: ReactMouseEvent) => void;
  /** 在启动器里打开战役自带的控制面板；没有面板的版本不传。 */
  onCompanion?: () => void;
  /** 在系统浏览器里打开同一个控制面板。 */
  onCompanionBrowser?: () => void;
  /** 这个版本的面板后端正在跑；null = 没在跑。 */
  companionRunning?: CompanionRunning | null;
  /** 结束这个版本的面板后端（「后端运行中」那一行的「结束」）。 */
  onCompanionStop?: () => void;
}) {
  const [customCover, setCustomCover] = useState<string | null>(null);
  const [launcherBusy, setLauncherBusy] = useState(false);
  const [launcherError, setLauncherError] = useState<string | null>(null);

  /** exe 式自定义启动器的三个动作：托管 / 独立进程 / 结束。 */
  async function runLauncher(action: "open" | "spawn" | "stop"): Promise<void> {
    if (!variant) return;
    setLauncherBusy(true);
    setLauncherError(null);
    try {
      if (action === "open") await api.openNativeLauncher(slot.slug, variant.id);
      else if (action === "spawn") await api.spawnNativeLauncher(slot.slug, variant.id);
      else await api.stopNativeLauncher();
    } catch (error) {
      setLauncherError(error instanceof Error ? error.message : String(error));
    } finally {
      setLauncherBusy(false);
    }
  }
  const variantId = variant?.id ?? "";
  /** 官方战役的条目是「改版」，自制战役的条目是「版本」。 */
  const isCustom = slot.slug === "custom";

  useEffect(() => {
    let cancelled = false;
    setCustomCover(null);
    if (!variantId) return;
    void (async () => {
      try {
        const cover = await api.variantCover(slot.slug, variantId);
        if (!cancelled) setCustomCover(cover);
      } catch {
        if (!cancelled) setCustomCover(null);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [slot.slug, variantId]);

  const isVanilla = variant === null;
  const cover = customCover ?? slotArt(slot.slug);
  const coverStyle = cover ? { backgroundImage: "url(" + cover + ")" } : undefined;
  const title = isVanilla ? "原版战役" : (variant?.name ?? "");
  const unavailable = variant ? companionIssue(variant) : undefined;

  const meta = (() => {
    if (!variant) return "暴雪官方战役";
    const parts: string[] = [];
    if (variant.author) parts.push(variant.author);
    parts.push(variant.map_count + " 张地图");
    parts.push(formatBytes(variant.size_bytes));
    return parts.join(" · ");
  })();

  return (
    <article
      className={"variant" + (selected ? " variant--selected" : "") + (active ? " variant--active" : "")}
      role="button"
      tabIndex={0}
      onClick={onPick}
      onDoubleClick={() => {
        if (!active) onActivate();
      }}
      onKeyDown={(event) => event.key === "Enter" && onPick()}
      onContextMenu={onMenu}
    >
      <div className="variant__cover" style={coverStyle}>
        <div className="variant__scrim" />

        {/* 勾表示**已启用**，不表示"选中" —— 选中的样子靠卡片边框（.variant--selected） */}
        {active && <span className="variant__check">✓</span>}
        {isVanilla ? (
          <span className="variant__badge variant__badge--left">原版</span>
        ) : (
          variant?.version && <span className="variant__badge variant__badge--left">v{variant.version}</span>
        )}
        {active && <span className="variant__badge variant__badge--right">当前启用</span>}
      </div>

      <div className="variant__body">
        <h4 className="variant__name" title={title}>
          {title}
        </h4>
        <p className="variant__meta">{meta}</p>
        {/* 只有自带 **web 面板** 的版本才给这一组入口。
            声明了 exe 式启动器、又没有 panel 的包（index.panel === false），
            只出现下面那三个 exe 按钮 —— 两组同时出现是错的。 */}
        {variant && variant.companion && hasPanel(variant) && (
          <div className="variant__companion">
            <Button
              variant="tonal"
              disabled={!active}
              title={companionHint(variant, active)}
              onClick={(event) => {
                event.stopPropagation();
                onCompanion?.();
              }}
            >
              {companionRunning ? "回到自定义启动器" : "进入自定义启动器"}
            </Button>
            {variant.companion && (
              <Button
                variant="outline"
                disabled={!active}
                title={companionHint(variant, active)}
                onClick={(event) => {
                  event.stopPropagation();
                  onCompanionBrowser?.();
                }}
              >
                进入浏览器控制面板
              </Button>
            )}
            {unavailable && <p className="variant__meta">{unavailable}</p>}
          </div>
        )}
        {/* exe 式自定义启动器：托管 / 独立进程 / 结束 三个入口，互不替代 */}
        {variant?.companion?.exe && (
          <div className="variant__companion">
            <Button
              variant="tonal"
              disabled={!active || launcherBusy}
              title={active ? "在弥音窗口里打开它" : "先启用该版本"}
              onClick={(event) => {
                event.stopPropagation();
                void runLauncher("open");
              }}
            >
              打开自定义启动器
            </Button>
            <Button
              variant="outline"
              disabled={!active || launcherBusy}
              title={active ? "只启动它自己的进程，不托管进弥音" : "先启用该版本"}
              onClick={(event) => {
                event.stopPropagation();
                void runLauncher("spawn");
              }}
            >
              打开独立进程自定义启动器
            </Button>
            <Button
              variant="outline"
              disabled={launcherBusy}
              title="结束托管窗口与独立进程"
              onClick={(event) => {
                event.stopPropagation();
                void runLauncher("stop");
              }}
            >
              结束启动器子进程
            </Button>
            {launcherError && <p className="variant__meta">{launcherError}</p>}
          </div>
        )}
        {companionRunning && (
          <div className="variant__status">
            <span className="variant__status-dot" aria-hidden="true" />
            <span className="variant__status-text" title={companionRunning.url}>
              后端运行中 · {companionRunning.url.replace(/^https?:\/\//, "")}
            </span>
            <button
              type="button"
              className="variant__status-end"
              onClick={(event) => {
                event.stopPropagation();
                onCompanionStop?.();
              }}
            >
              结束
            </button>
          </div>
        )}
        {variant && variant.tags.length > 0 && (
          <p className="variant__tags">
            {variant.tags.map((tag) => (
              <span key={tag} className="variant__tag">
                {tag}
              </span>
            ))}
          </p>
        )}
        {customCover !== null && <p className="variant__own">已使用包内封面图</p>}
      </div>

      {!isVanilla && (
        <button
          className="variant__drop"
          type="button"
          title={isCustom ? "从战役库删除此版本" : "从战役库删除此改版"}
          onClick={(event) => {
            event.stopPropagation();
            onDrop();
          }}
        >
          删除
        </button>
      )}
    </article>
  );
}
