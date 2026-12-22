import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { formatBytes, formatDate, slotArt } from "../../../api/art";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { MapEntry, ModEntry, SlotView, Variant } from "../../../api/types";
import { Button } from "../../ui";
import { ActivationPreviewDialog } from "./ActivationPreviewDialog";
import { AuthorNotesPanel } from "./AuthorNotesPanel";
import { editorTabs } from "./editorTabs";
import { IncrementalPatchRollback } from "./IncrementalPatchRollback";
import { VersionPanel } from "./VersionPanel";
import { PatchPanel } from "./slot-menu/PatchPanel";
import { VariantEditSheet } from "./slot-menu/VariantEditSheet";
import { variantPath, type CampaignsHost } from "./host";
import "./slot-menu.css";
import "./variant-editor.css";

interface ModProps {
  slot: SlotView;
  variant: Variant;
  host: CampaignsHost;
}

/** 一个 Mod 一张管理页。切换 Mod 只换查看对象，不切换游戏中正在使用的内容。 */
export function VariantEditorView({
  slot, variantId, host, onBack, onSwitch,
}: {
  slot: SlotView;
  variantId: string;
  host: CampaignsHost;
  onBack: () => void;
  onSwitch: (variantId: string) => void;
}) {
  const variant = slot.variants.find((item) => item.id === variantId);
  const [index, setIndex] = useState(0);
  const tab = editorTabs[index].id;
  const [menuOpen, setMenuOpen] = useState(false);
  const [cover, setCover] = useState<string | null>(null);
  const outlet = useRef<HTMLDivElement>(null);
  const { onEditorChange } = host;
  const currentId = variant?.id;

  useLayoutEffect(() => {
    if (!onEditorChange || !currentId || !outlet.current) return;
    onEditorChange({ variantId: currentId, outlet: outlet.current, index, select: setIndex });
    return () => onEditorChange(null);
  }, [onEditorChange, currentId, index]);

  useEffect(() => {
    setCover(null);
    if (!variant?.cover && slot.slug !== "custom") return;
    let cancelled = false;
    void api.variantCover(slot.slug, variantId).then((image) => {
      if (!cancelled) setCover(image);
    }).catch(() => undefined);
    return () => { cancelled = true; };
  }, [slot.slug, variantId, variant?.cover, variant?.version, variant?.imported_at]);

  if (!variant) return null;
  const enabled = slot.enabled_variants?.includes(variant.id) ?? slot.active === variant.id;
  const art = cover ?? slotArt(slot.slug);
  const itemKey = [slot.slug, variant.id, variant.version, variant.imported_at].join("/");
  const props = { slot, variant, host };

  return (
    <div className="ve-page campaigns-menu">
      <div className="ve-shell">
        <header className="ve-head">
          <button className="ve-back" type="button" aria-label="返回战役列表" title="返回" onClick={onBack}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"
              strokeLinejoin="round" width="20" height="20" aria-hidden="true">
              <path d="M19 12H5m6 6-6-6 6-6" />
            </svg>
          </button>
          <span className="ve-cover">
            {art && <img src={art} alt="" />}
          </span>
          <div className="ve-headtext">
            <p className="ve-campaign">{slot.display_name} · Mod 管理</p>
            <div className="ve-title">
              <div
                className="ve-select"
                onBlur={(event) => {
                  if (!event.currentTarget.contains(event.relatedTarget)) setMenuOpen(false);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Escape") setMenuOpen(false);
                }}
              >
                <button className="ve-select__button" type="button" title={variant.name}
                  disabled={slot.variants.length < 2} aria-expanded={menuOpen}
                  onClick={() => setMenuOpen(!menuOpen)}>
                  <span className="ve-select__label">{variant.name}</span>
                  {slot.variants.length > 1 && <span className="ve-chevron">▾</span>}
                </button>
                {menuOpen && (
                  <div className="ve-menu">
                    {slot.variants.map((item) => (
                      <button
                        key={item.id}
                        className={"ve-menu__item" + (item.id === variant.id ? " is-on" : "")}
                        type="button"
                        title={[item.name, item.author, item.version].filter(Boolean).join(" · ")}
                        onClick={() => {
                          setMenuOpen(false);
                          setIndex(0);
                          if (item.id !== variant.id) onSwitch(item.id);
                        }}
                      >
                        <span>{[item.name, item.version].filter(Boolean).join(" · ")}</span>
                        {item.id === variant.id && <span className="ve-check">✓</span>}
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <span className={"ve-status" + (enabled ? " is-on" : "")}>{enabled ? "当前启用" : "未启用"}</span>
            </div>
            <p className="ve-meta">
              {variant.version && <>{variant.version} · </>}{variant.map_count} 张地图 · {variant.mod_count} 个模组 · {formatBytes(variant.size_bytes)}
            </p>
          </div>
          {!enabled && (
            <div className="ve-actions">
              <Button variant="primary" disabled={host.busy} onClick={() => void host.activate(slot.slug, variant.id)}>
                启用此 Mod
              </Button>
            </div>
          )}
        </header>
        <nav className="ve-tabs" aria-label="管理此 Mod">
          {editorTabs.map(({ id, title }, i) => (
            <button key={id} className={"ve-tab" + (tab === id ? " is-on" : "")} type="button"
              data-guide={"editor-" + id} aria-current={tab === id ? "page" : undefined} onClick={() => setIndex(i)}>
              {title}
            </button>
          ))}
        </nav>
        <div className="ve-guide" ref={outlet} />

        <main className="ve-main" key={variant.id + "/" + tab}>
          {tab === "info" && <ModInfo {...props} />}
          {tab === "patches" && (
            <div className="ve-panel ve-panel--patches">
              <PatchPanel slot={slot.slug} variant={variant.id} notify={host.notify} host={host} />
            </div>
          )}
          {tab === "versions" && (
            <>
              <VersionPanel {...props} onRemoved={onBack} />
              <div className="ve-legacy">
                <IncrementalPatchRollback
                  key={itemKey}
                  slot={slot.slug}
                  variantId={variant.id}
                  disabled={host.busy}
                  active={enabled}
                  refresh={host.refresh}
                  notify={host.notify}
                  label="恢复旧增量备份"
                />
              </div>
            </>
          )}
          {tab === "notes" && <AuthorNotesPanel key={itemKey} {...props} />}
          {tab === "files" && <ModFiles key={itemKey} {...props} />}
        </main>
      </div>
      {host.pendingActivation?.slot === slot.slug && (
        <ActivationPreviewDialog
          variantId={host.pendingActivation.variantId}
          preview={host.pendingActivation.preview}
          busy={host.busy}
          onConfirm={() => void host.confirmActivation()}
          onCancel={host.cancelActivation}
        />
      )}
    </div>
  );
}

function ModInfo({ slot, variant, host }: ModProps) {
  const [editing, setEditing] = useState(false);
  const directory = variantPath(host.libraryRoot, slot.slug, variant.id);
  const format = { ccm: "CCM", miyin: "弥音", plain: "普通战役包", unknown: "未识别" }[variant.format];
  return (
    <div className="ve-overview">
      <section className="ve-card ve-intro">
        <div className="ve-card__head">
          <h2>Mod 简介</h2>
          <button type="button" className="btn btn-tonal ve-edit" disabled={host.busy} onClick={() => setEditing(true)}>
            编辑信息
          </button>
        </div>
        <p className="ve-byline">{variant.author?.trim() || "未知作者"}</p>
        {variant.description?.trim()
          ? <p className="ve-description">{variant.description}</p>
          : <p className="ve-description ve-muted">这个 Mod 暂无简介。点击「编辑信息」可以补充玩法与改动。</p>}
        {variant.tags.length > 0 && (
          <div className="ve-tags">{variant.tags.map((tag, index) => <span key={index}>{tag}</span>)}</div>
        )}
      </section>
      <aside className="ve-card">
        <div className="ve-card__head"><h2>安装信息</h2></div>
        <dl className="ve-info">
          <dt>当前版本</dt><dd>{variant.version || "未标注"}</dd>
          <dt>包格式</dt><dd>{format}</dd>
          <dt>注册 ID</dt><dd>{variant.registration_id || "未设置"}</dd>
          <dt>导入时间</dt><dd>{formatDate(variant.imported_at)}</dd>
        </dl>
        <div className="ve-folder">
          <p className="ve-path" title={directory}>{directory}</p>
          <Button variant="outline" onClick={() => host.reveal(directory)}>打开 Mod 目录</Button>
        </div>
      </aside>
      {editing && (
        <VariantEditSheet slot={slot.slug} variant={variant} notify={host.notify}
          refresh={host.refresh} onClose={() => setEditing(false)} />
      )}
    </div>
  );
}

/** 只在查看文件时读取清单，以免每次打开管理页都扫描地图。 */
function ModFiles({ slot, variant, host }: ModProps) {
  const [showMaps, setShowMaps] = useState(variant.map_count > 0);
  const [lists, setLists] = useState<{ mods: ModEntry[]; maps: MapEntry[] } | null>(null);
  const [failure, setFailure] = useState("");
  useEffect(() => {
    let cancelled = false;
    void Promise.all([api.variantMods(slot.slug, variant.id), api.variantMaps(slot.slug, variant.id)])
      .then(([mods, maps]) => {
        if (!cancelled) setLists({ mods, maps });
      })
      .catch((error: unknown) => {
        if (!cancelled) setFailure(errorText(error));
      });
    return () => { cancelled = true; };
  }, [slot.slug, variant.id, variant.version, slot.active]);

  return (
    <section className="ve-panel">
      <header className="ve-panelhead">
        <Button variant={showMaps ? "tonal" : "outline"} onClick={() => setShowMaps(true)}>
          地图 {lists?.maps.length ?? variant.map_count}
        </Button>
        <Button variant={showMaps ? "outline" : "tonal"} onClick={() => setShowMaps(false)}>
          模组 {lists?.mods.length ?? variant.mod_count}
        </Button>
        <Button variant="text" onClick={() => host.reveal(variantPath(host.libraryRoot, slot.slug, variant.id))}>
          打开 Mod 目录
        </Button>
      </header>
      {failure ? <p className="ve-state" role="alert">{failure}</p>
        : !lists ? <p className="ve-state" role="status">读取中…</p>
        : (showMaps ? lists.maps : lists.mods).length === 0
          ? <p className="ve-state">暂无{showMaps ? "地图" : "模组"}</p>
          : (
            <ul className="ve-list">
              {showMaps ? lists.maps.map((map) => (
                <li key={map.path} className="ve-list__row" title={map.path}>
                  <span className="ve-list__name">{map.name}</span>
                  <span className="ve-list__meta">{map.chapter ?? "—"}</span>
                  <span className="ve-list__meta">{formatBytes(map.size)}</span>
                  {map.is_main && <span className="ve-badge is-on">主地图</span>}
                </li>
              )) : lists.mods.map((mod) => (
                <li key={mod.path} className="ve-list__row" title={mod.path}>
                  <span className="ve-list__name">{mod.name}</span>
                  <span className="ve-list__meta">{mod.parts} 个部分</span>
                  <span className={"ve-badge" + (mod.in_game ? " is-on" : "")}>
                    {mod.in_game ? "已生效" : mod.mounted ? "已勾选" : "未勾选"}
                  </span>
                </li>
              ))}
            </ul>
          )}
    </section>
  );
}
