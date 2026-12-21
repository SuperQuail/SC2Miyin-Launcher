import { useEffect, useMemo, useState, type MouseEvent as ReactMouseEvent } from "react";

import { formatBytes, slotArt } from "../../../api/art";
import { api } from "../../../api/bridge";
import type { DocInfo, Variant } from "../../../api/types";
import { HubGlyph } from "../../app/HubGlyph";
import { CompanionLauncher } from "../../components/CompanionLauncher";
import { DocViewer } from "../../components/DocViewer";
import { HubSourceCard } from "../../components/HubSourceCard";
import { copyText } from "../../lib/clipboard";
import { setParams, useRoute } from "../../lib/router";
import { Button, Sheet } from "../../ui";
import { ActivationPreviewDialog } from "../campaigns/ActivationPreviewDialog";
import { CustomCampaignPanel } from "../campaigns/CustomCampaignPanel";
import { ExportSheet } from "../campaigns/slot-menu/ExportSheet";
import { VariantEditSheet } from "../campaigns/slot-menu/VariantEditSheet";
import { variantPath } from "../campaigns/host";
import type { CustomHost } from "./host";

const FORMAT_LABELS: Record<Variant["format"], string> = {
  miyin: "弥音标准",
  ccm: "CCM",
  plain: "散包",
  unknown: "未知格式",
};

/** 版本自带的封面，缺省回落到该战役的默认美术。 */
function VariantCover({ slot, variant }: { slot: string; variant: Variant }) {
  const [customCover, setCustomCover] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setCustomCover(null);
    void (async () => {
      try {
        const cover = await api.variantCover(slot, variant.id);
        if (!cancelled) setCustomCover(cover);
      } catch {
        if (!cancelled) setCustomCover(null);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [slot, variant.id]);

  const cover = customCover ?? slotArt(slot);
  return (
    <span
      className="hub-vcard__cover"
      style={cover ? { backgroundImage: "url(" + cover + ")" } : undefined}
      aria-hidden="true"
    />
  );
}

/**
 * 自制战役页的枢纽样式布局（界面样式 = 枢纽时使用）。
 *
 * 结构参考枢纽的自制作品页：说明行 + 刷新 / 工具、来源卡、两列卡片
 * （封面、标题 + 格式徽标、作者 / 地图数 / 体积、简介、启用 / 详情 / 卸载），
 * 详情在宽弹窗里看原有的地图与模组面板。动作仍全部走 CustomHost。
 */
export function HubCustomView({ host }: { host: CustomHost }) {
  const route = useRoute();
  const [opened, setOpened] = useState<string | null>(null);
  const [openedDoc, setOpenedDoc] = useState<DocInfo | null>(null);
  const [confirming, setConfirming] = useState<Variant | null>(null);
  const [editing, setEditing] = useState<Variant | null>(null);
  const [exportTarget, setExportTarget] = useState<Variant | null>(null);

  useEffect(() => {
    host.bootstrap();
    // 只在挂载时跑一次：host 的回调每次渲染都是新的，不该进依赖
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (route.slot !== "custom") setParams({ slot: "custom" });
  }, [route.slot]);

  const customSlot = host.slots.find((slot) => slot.slug === "custom") ?? null;
  const variants = useMemo(() => customSlot?.variants ?? [], [customSlot]);
  const openedVariant = variants.find((item) => item.id === opened) ?? null;

  async function toggleActive(variant: Variant): Promise<void> {
    const active = customSlot?.active === variant.id;
    const ok = await host.activate("custom", active ? null : variant.id);
    if (ok) host.notify("success", active ? "已停用" : "已启用");
  }

  function showVariantMenu(event: ReactMouseEvent, variant: Variant): void {
    host.showMenu(
      event,
      [
        { id: "open", label: opened === variant.id ? "已打开" : "打开（查看地图与模组）" },
        { id: "toggle", label: customSlot?.active === variant.id ? "停用" : "启用" },
        { id: "edit", label: "编辑信息…", separatorBefore: true },
        { id: "export", label: "导出战役包…" },
        { id: "copy", label: "复制版本目录路径", separatorBefore: true },
        { id: "drop", label: "从战役库删除", danger: true, separatorBefore: true },
      ],
      (id) => {
        if (id === "open") setOpened(variant.id);
        if (id === "toggle") void toggleActive(variant);
        if (id === "edit") setEditing(variant);
        if (id === "export") setExportTarget(variant);
        if (id === "copy") void copyVariantPath(variant);
        if (id === "drop") setConfirming(variant);
      },
    );
  }

  async function copyVariantPath(variant: Variant): Promise<void> {
    const path = variantPath(host.libraryRoot, "custom", variant.id);
    const ok = await copyText(path);
    host.notify(ok ? "success" : "info", ok ? "已复制路径：" + path : path);
  }

  async function confirmDrop(): Promise<void> {
    const variant = confirming;
    if (!variant) return;
    setConfirming(null);

    const ok = await host.removeVariant("custom", variant.id);
    if (ok && opened === variant.id) setOpened(null);
  }

  function showPageMenu(event: ReactMouseEvent): void {
    host.showMenu(
      event,
      [
        { id: "import", label: "导入战役包…" },
        { id: "importFolder", label: "从文件夹导入…" },
        { id: "cheats", label: "作弊码查询", separatorBefore: true },
        { id: "reload", label: "重新读取战役库" },
      ],
      (id) => {
        if (id === "import") host.openInstall();
        if (id === "importFolder") host.openInstallFolder();
        if (id === "cheats") host.openCheats();
        if (id === "reload") host.refresh();
      },
    );
  }

  function openTools(event: ReactMouseEvent): void {
    host.showMenu(
      event,
      [
        { id: "cheats", label: "作弊码查询" },
        { id: "reload", label: "重新读取战役库", separatorBefore: true },
      ],
      (id) => {
        if (id === "cheats") host.openCheats();
        if (id === "reload") host.refresh();
      },
    );
  }

  return (
    <div className="custom-page hub-custom">
      <div
        className="hub-page"
        onContextMenu={(event) => event.target === event.currentTarget && showPageMenu(event)}
      >
        <div className="hub-toolbar">
          <p className="hub-custom__lede">
            启用后会写入游戏目录（Maps/CustomCampaigns），由启动器直接启动游戏。
          </p>
          <div className="hub-toolbar__actions">
            <button
              className="btn btn-text btn-sm"
              type="button"
              disabled={host.loading}
              onClick={host.refresh}
            >
              <HubGlyph name="refresh" />
              {host.loading ? "读取中…" : "刷新"}
            </button>
            <button className="btn btn-text btn-sm" type="button" onClick={openTools}>
              <HubGlyph name="tools" />
              工具
            </button>
          </div>
        </div>

        <HubSourceCard
          disabled={host.loading}
          onArchive={host.openInstall}
          onFolder={host.openInstallFolder}
        />

        {customSlot && variants.length > 0 ? (
          <div className="hub-custom-grid">
            {variants.map((item) => {
              const active = customSlot.active === item.id;
              return (
                <article
                  key={item.id}
                  className={"hub-vcard" + (active ? " hub-vcard--active" : "")}
                  onContextMenu={(event) => showVariantMenu(event, item)}
                >
                  <button
                    className="hub-vcard__pick"
                    type="button"
                    aria-label={item.name}
                    onClick={() => setOpened(item.id)}
                  >
                    <VariantCover slot={customSlot.slug} variant={item} />
                    {item.version && (
                      <span className="hub-badge hub-badge--neutral hub-vcard__ver">
                        v{item.version}
                      </span>
                    )}
                    {active && (
                      <span className="hub-badge hub-badge--success hub-vcard__state">当前启用</span>
                    )}
                  </button>

                  <div className="hub-vcard__body">
                    <div className="hub-vcard__head">
                      <h3 className="hub-vcard__name">{item.name}</h3>
                      <span className="hub-badge hub-badge--neutral">
                        {FORMAT_LABELS[item.format]}
                      </span>
                    </div>
                    <p className="hub-vcard__meta">
                      {[
                        "作者 " + (item.author || "—"),
                        item.map_count + " 张地图",
                        formatBytes(item.size_bytes),
                      ].join(" · ")}
                    </p>
                    {item.description && <p className="hub-vcard__desc">{item.description}</p>}

                    <div className="hub-vcard__actions">
                      <button
                        className={"btn btn-sm " + (active ? "btn-outline" : "btn-primary")}
                        type="button"
                        disabled={host.busy}
                        onClick={() => void toggleActive(item)}
                      >
                        {active ? "停用" : "启用"}
                      </button>
                      <button
                        className="btn btn-outline btn-sm"
                        type="button"
                        onClick={() => setOpened(item.id)}
                      >
                        <HubGlyph name="info" />
                        详情
                      </button>
                      <button
                        className="btn btn-danger btn-sm"
                        type="button"
                        disabled={host.busy}
                        onClick={() => setConfirming(item)}
                      >
                        <HubGlyph name="trash" />
                        卸载
                      </button>
                      <CompanionLauncher
                        slot={customSlot.slug}
                        variant={item}
                        active={active}
                        disabled={host.busy}
                        notify={host.notify}
                        onCompanion={() => void host.companionOpen(customSlot.slug, item.id)}
                        onCompanionBrowser={() =>
                          void host.companionOpenInBrowser(customSlot.slug, item.id)
                        }
                        running={
                          host.companions.find(
                            (running) =>
                              running.campaign_id === customSlot.slug &&
                              running.variant_id === item.id,
                          ) ?? null
                        }
                        onCompanionStop={() => void host.companionStop(customSlot.slug, item.id)}
                      />
                    </div>
                  </div>
                </article>
              );
            })}
          </div>
        ) : (
          <div className="hub-alert" role="status">
            暂无自制战役
          </div>
        )}

        {openedVariant && customSlot && (
          <Sheet onClose={() => setOpened(null)} className="hub-sheet hub-sheet--wide">
            <CustomCampaignPanel
              key={openedVariant.id}
              slot={customSlot.slug}
              variant={openedVariant}
              active={customSlot.active === openedVariant.id}
              refresh={host.refresh}
              notify={host.notify}
              showMenu={host.showMenu}
              onOpenDoc={setOpenedDoc}
              activate={host.activate}
              onCompanion={host.companionOpen}
            />
          </Sheet>
        )}

        {openedDoc && openedVariant && customSlot && (
          <DocViewer
            slot={customSlot.slug}
            variantId={openedVariant.id}
            doc={openedDoc}
            onClose={() => setOpenedDoc(null)}
            notify={host.notify}
          />
        )}

        {editing && (
          <VariantEditSheet
            slot="custom"
            variant={editing}
            notify={host.notify}
            refresh={host.refresh}
            onClose={() => setEditing(null)}
          />
        )}

        {exportTarget && (
          <ExportSheet
            slot="custom"
            variant={exportTarget}
            notify={host.notify}
            onClose={() => setExportTarget(null)}
          />
        )}
      </div>

      {host.pendingActivation && host.pendingActivation.slot === "custom" && (
        <ActivationPreviewDialog
          variantId={host.pendingActivation.variantId}
          preview={host.pendingActivation.preview}
          busy={host.busy}
          onConfirm={() => void host.confirmActivation()}
          onCancel={host.cancelActivation}
        />
      )}

      {confirming && (
        <Sheet
          title={"删除「" + confirming.name + "」？"}
          onClose={() => setConfirming(null)}
          actions={
            <>
              <Button onClick={() => setConfirming(null)}>取消</Button>
              <Button variant="primary" onClick={() => void confirmDrop()}>
                删除
              </Button>
            </>
          }
        >
          <p className="sheet__text">
            将从战役库删除此版本，并从游戏目录移除它写入的地图与模组。
            <strong>删除后需重新导入。</strong>
          </p>
        </Sheet>
      )}
    </div>
  );
}
