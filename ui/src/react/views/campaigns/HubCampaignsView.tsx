import type { MouseEvent as ReactMouseEvent } from "react";

import { MIYIN, slotArt } from "../../../api/art";
import type { SlotView } from "../../../api/types";
import { HubGlyph } from "../../app/HubGlyph";
import { HubSourceCard } from "../../components/HubSourceCard";
import { SlotMenu } from "./SlotMenu";
import { VariantEditorView } from "./VariantEditorView";
import { findSlot, officialSlots, useCampaigns } from "./useCampaigns";
import type { CampaignsHost } from "./host";

/** 「已启用」按安装清单算；演示数据没带清单字段时退回 active。 */
function installed(slot: SlotView): boolean {
  return (slot.enabled_variants?.length ?? (slot.active !== null ? 1 : 0)) > 0;
}

/**
 * 战役页的枢纽样式布局（界面样式 = 枢纽时使用）。
 *
 * 结构参考枢纽的战役页：顶部「总览 / 改版」切换 + 刷新，总览是 2×2 战役卡
 * （封面、当前改版、管理 / 还原）、底部居中的「开始游戏」与来源卡；点进某部战役
 * 后在同样的页头下切到该战役的改版列表。业务动作仍由 CampaignsHost 提供。
 */
export function HubCampaignsView({ host }: { host: CampaignsHost }) {
  const view = useCampaigns(host);
  const openSlot = findSlot(host.slots, view.opened);
  const openVariant = openSlot?.variants.find((variant) => variant.id === view.openedVariant) ?? null;
  const official = officialSlots(host.slots);
  const activeSlot = official.find(installed) ?? null;

  function showPageMenu(event: ReactMouseEvent): void {
    host.showMenu(
      event,
      [
        { id: "import", label: "导入战役包…" },
        { id: "importFolder", label: "从文件夹导入…" },
        { id: "reload", label: "重新读取战役库" },
        { id: "cheats", label: "作弊码查询", separatorBefore: true },
        { id: "settings", label: "设置" },
      ],
      (id) => {
        if (id === "import") host.openInstall();
        if (id === "importFolder") host.openInstallFolder();
        if (id === "reload") host.refresh();
        if (id === "cheats") host.openCheats();
        if (id === "settings") host.openSettings();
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

  function toolbar(detail: boolean) {
    return (
      <div className="hub-toolbar">
        <div className="hub-tabs" role="tablist" aria-label="战役视图">
          <button
            className={"hub-tab" + (detail ? "" : " hub-tab--on")}
            type="button"
            role="tab"
            aria-selected={!detail}
            onClick={() => view.setOpened(null)}
          >
            总览
          </button>
          <button
            className={"hub-tab" + (detail ? " hub-tab--on" : "")}
            type="button"
            role="tab"
            aria-selected={detail}
            onClick={() => {
              if (!detail) view.setOpened((activeSlot ?? official[0])?.slug ?? null);
            }}
          >
            改版
          </button>
        </div>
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
    );
  }

  if (openSlot && openVariant) {
    return (
      <div
        className="campaigns-page hub-campaigns"
        onContextMenu={(event) => event.target === event.currentTarget && showPageMenu(event)}
      >
        <div className="hub-page">
          {toolbar(true)}
          <VariantEditorView
            slot={openSlot}
            variantId={openVariant.id}
            host={host}
            onBack={() => view.setVariant(null)}
            onSwitch={view.setVariant}
          />
        </div>
      </div>
    );
  }

  if (openSlot) {
    return (
      <div
        className="campaigns-page hub-campaigns"
        onContextMenu={(event) => event.target === event.currentTarget && showPageMenu(event)}
      >
        <div className="hub-page">
          {toolbar(true)}
          <div className="hub-cat-tabs" role="tablist" aria-label="官方战役">
            {official.map((slot) => (
              <button
                key={slot.slug}
                className={"hub-tab" + (slot.slug === openSlot.slug ? " hub-tab--on" : "")}
                type="button"
                role="tab"
                aria-selected={slot.slug === openSlot.slug}
                onClick={() => view.setOpened(slot.slug)}
              >
                {slot.display_name}
              </button>
            ))}
          </div>
          <SlotMenu
            key={openSlot.slug}
            slot={openSlot}
            host={host}
            onBack={() => view.setOpened(null)}
            onEditVariant={view.setVariant}
          />
        </div>
      </div>
    );
  }

  return (
    <div
      className="campaigns-page hub-campaigns"
      onContextMenu={(event) => event.target === event.currentTarget && showPageMenu(event)}
    >
      <div className="hub-page">
        {toolbar(false)}

        {!host.installation ? (
          <section className="hub-card hub-empty">
            <img className="hub-empty__art" src={MIYIN.cry} alt="" />
            <h2 className="hub-empty__title">未检测到星际争霸 II</h2>
            <p className="hub-empty__text">
              启动器会尝试从注册表读取安装位置。若未检测到，需手动选择游戏根目录
              （包含 <code>StarCraft II.exe</code> 的目录）。
            </p>
            <div className="hub-empty__actions">
              <button className="btn btn-primary" type="button" onClick={host.chooseGameDirectory}>
                选择游戏目录
              </button>
              <button className="btn btn-outline" type="button" onClick={host.openSettings}>
                前往设置
              </button>
            </div>
          </section>
        ) : (
          <>
            <div className="hub-campaign-grid">
              {official.map((slot) => {
                const art = slotArt(slot.slug);
                const on = installed(slot);
                const active = slot.variants.find((variant) => variant.id === slot.active) ?? null;
                const meta = active
                  ? [
                      active.version ? "版本 " + active.version : null,
                      active.author ? "作者 " + active.author : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")
                  : "";
                return (
                  <article key={slot.slug} className="hub-campaign-card">
                    <div
                      className="hub-campaign-card__cover"
                      style={art ? { backgroundImage: "url(" + art + ")" } : undefined}
                    />
                    <div className="hub-campaign-card__body">
                      <div className="hub-campaign-card__head">
                        <h2 className="hub-campaign-card__title">{slot.display_name}</h2>
                        <span
                          className={
                            "hub-badge " + (on ? "hub-badge--success" : "hub-badge--neutral")
                          }
                        >
                          {on ? "已启用" : "官方"}
                        </span>
                      </div>

                      {active && (
                        <div className="hub-campaign-card__current">
                          <p className="hub-campaign-card__name">{active.name}</p>
                          {meta && <p className="hub-campaign-card__meta">{meta}</p>}
                        </div>
                      )}

                      <div className="hub-campaign-card__actions">
                        <button
                          className="btn btn-primary btn-sm"
                          type="button"
                          onClick={() => view.setOpened(slot.slug)}
                        >
                          <HubGlyph name="exchange" />
                          管理改版
                        </button>
                        {on && (
                          <button
                            className="btn btn-outline btn-sm"
                            type="button"
                            disabled={host.busy}
                            onClick={() => void host.activate(slot.slug, null)}
                          >
                            <HubGlyph name="restore" />
                            还原原版
                          </button>
                        )}
                        <span className="hub-campaign-card__count">
                          {slot.variants.length} 个改版
                        </span>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>

            <div className="hub-launch">
              <button
                className="btn btn-primary btn-lg"
                type="button"
                disabled={host.busy || host.loading}
                onClick={() => host.launch(activeSlot?.slug)}
              >
                <HubGlyph name="play" />
                开始游戏
              </button>
            </div>
          </>
        )}

        <HubSourceCard
          disabled={host.loading}
          onArchive={host.openInstall}
          onFolder={host.openInstallFolder}
        />
      </div>
    </div>
  );
}
