import { useEffect, useState, type MouseEvent as ReactMouseEvent, type ReactNode } from "react";

import { formatBytes, slotArt } from "../../api/art";
import { api } from "../../api/bridge";
import type { CompanionRunning, SlotView, Variant } from "../../api/types";
import { CompanionLauncher } from "./CompanionLauncher";
import "./variant-card.css";

/** 改版 / 版本卡片。包内自带封面（data URL），缺省使用该战役的默认美术。 */
export function VariantCard({
  slot,
  variant,
  active,
  selected,
  onPick,
  onActivate,
  onDrop,
  removal,
  onMenu,
  notify,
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
  removal?: ReactNode;
  onMenu: (event: ReactMouseEvent) => void;
  notify: (kind: "info" | "error", text: string) => void;
  onCompanion?: () => void | Promise<void>;
  onCompanionBrowser?: () => void | Promise<void>;
  companionRunning?: CompanionRunning | null;
  onCompanionStop?: () => void | Promise<void>;
}) {
  const [customCover, setCustomCover] = useState<string | null>(null);
  const variantId = variant?.id ?? "";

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
  }, [slot.slug, variantId, variant?.version, variant?.imported_at, variant?.cover]);

  const cover = customCover ?? slotArt(slot.slug);
  const coverStyle = cover ? { backgroundImage: "url(" + cover + ")" } : undefined;
  const title = variant?.name ?? "原版战役";
  const meta = variant
    ? [variant.author, variant.map_count + " 张地图", formatBytes(variant.size_bytes)].filter(Boolean).join(" · ")
    : "暴雪官方战役";

  return (
    <article
      className={"variant" + (selected ? " variant--selected" : "") + (active ? " variant--active" : "")}
      onContextMenu={onMenu}
    >
      <button
        className="variant__pick"
        type="button"
        aria-label={title}
        aria-pressed={selected}
        data-guide-mod={variant?.id}
        onClick={onPick}
        onDoubleClick={() => {
          if (!active) onActivate();
        }}
      />
      <div className="variant__cover" style={coverStyle}>
        <div className="variant__scrim" />

        {/* 勾表示已启用，选中状态由卡片边框显示。 */}
        {active && <span className="variant__check">✓</span>}
        {variant === null ? (
          <span className="variant__badge variant__badge--left">原版</span>
        ) : (
          variant.version && <span className="variant__badge variant__badge--left">{/^[vV]/.test(variant.version) ? variant.version : "v" + variant.version}</span>
        )}
        {active && <span className="variant__badge variant__badge--right">当前启用</span>}
        {variant && (variant.companion || companionRunning) && (
          <CompanionLauncher
            cover
            slot={slot.slug}
            variant={variant}
            active={active}
            notify={notify}
            onCompanion={onCompanion}
            onCompanionBrowser={onCompanionBrowser}
            onCompanionStop={onCompanionStop}
            running={companionRunning}
          />
        )}
      </div>

      <div className="variant__body">
        <h4 className="variant__name" title={title}>
          {title}
        </h4>
        <p className="variant__meta">{meta}</p>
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

      {variant && (removal ?? (
        <button
          className="variant__drop"
          type="button"
          title="从本机移除此 Mod 及其所有版本"
          onClick={onDrop}
        >
          删除
        </button>
      ))}
    </article>
  );
}
