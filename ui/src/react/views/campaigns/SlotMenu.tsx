import { useEffect, useState, type MouseEvent as ReactMouseEvent } from "react";

import { slotArt } from "../../../api/art";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { DocInfo, ScnexusCampaign, SlotView, Variant } from "../../../api/types";
import { copyText } from "../../lib/clipboard";
import { CustomCampaignPanel } from "./CustomCampaignPanel";
import { DocViewer } from "../../components/DocViewer";
import { ActivationPreviewDialog } from "./ActivationPreviewDialog";
import { ScnexusCard } from "../../components/ScnexusCard";
import { CompanionLauncher } from "../../components/CompanionLauncher";
import { VariantCard } from "../../components/VariantCard";
import { VANILLA, variantPath, type CampaignMenuItem, type CampaignsHost } from "./host";
import { ConvertScnexusSheet } from "./slot-menu/ConvertScnexusSheet";
import { DeleteVariantSheet } from "./slot-menu/DeleteVariantSheet";
import { ExportSheet } from "./slot-menu/ExportSheet";
import { UpdateVariantDialog } from "./slot-menu/UpdateVariantDialog";
import { VariantEditSheet } from "./slot-menu/VariantEditSheet";
import "./slot-menu.css";
import "./slot-menu/scnexus.css";

/**
 * 某个战役的菜单页（React 版，从 `views/SlotMenuView.vue` 整块迁过来）。
 *
 * 选原版 / 已导入的玩家版本、挂补丁、导入更新导出；自制战役多一块地图与模组面板。
 * 外壳通过 `host` 递数据与动作，右键菜单由外壳的全局菜单承担。
 *
 * 弹窗与补丁面板拆在 `slot-menu/` 下，这里只留页面骨架与选择 / 导出流程。
 */
export function SlotMenu({
  slot,
  host,
  onBack,
  onEditVariant,
}: {
  slot: SlotView;
  host: CampaignsHost;
  onBack: () => void;
  /** 打开某个改版的独立编辑页。 */
  onEditVariant: (variantId: string) => void;
}) {
  const isCustom = slot.slug === "custom";
  /** 界面上称呼这一条：原版战役之外叫「改版」，自制战役叫「版本」（AGENTS §14.2）。 */
  const entryNoun = isCustom ? "版本" : "改版";

  /** 当前选中的版本；null 表示原版战役。 */
  const [selected, setSelected] = useState<string | null>(slot.active);
  /** 自制战役：正在看哪个版本的地图与模组。 */
  const [inspecting, setInspecting] = useState<string | null>(null);
  /** 正在读的说明文档。 */
  const [openedDoc, setOpenedDoc] = useState<DocInfo | null>(null);
  /** 等待确认删除的那个版本 —— 删战役不可逆，先问一句。 */
  const [confirming, setConfirming] = useState<Variant | null>(null);
  const [exporting, setExporting] = useState(false);
  /** 编辑元数据的弹窗。 */
  const [editing, setEditing] = useState<Variant | null>(null);
  /** 「更新这一版」的对话框：每次 +1 开一次文件选择器。 */
  const [updateNonce, setUpdateNonce] = useState(0);
  /** 更新这一版的那个对话框在不在跑。 */
  const [updateBusy, setUpdateBusy] = useState(false);
  /** 星际枢纽里检测到的、还没转过来的战役。 */
  const [hubCampaigns, setHubCampaigns] = useState<ScnexusCampaign[]>([]);
  /** 正在确认「转为托管」的那一个。 */
  const [convertingHub, setConvertingHub] = useState<ScnexusCampaign | null>(null);
  /** 打开导出向导的版本。 */
  const [exportTarget, setExportTarget] = useState<Variant | null>(null);

  const inspectedVariant = slot.variants.find((item) => item.id === inspecting) ?? null;
  const selectedVariant = slot.variants.find((item) => item.id === selected) ?? null;
  const dirty = selected !== slot.active;

  // 星际枢纽没装 / 旧后端没有这条命令时静默失败 —— 这只是个额外入口，不该弹红字
  useEffect(() => {
    let cancelled = false;
    void api
      .listScnexusCampaigns()
      .then((list) => {
        if (!cancelled) setHubCampaigns(list);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  /** 属于当前槽位的星际枢纽条目。
   *  转换后的落点由后端的 campaign 字段决定，所以只按资料片匹配 —— CCM 条目也一样。*/
  const external = hubCampaigns.filter((item) => item.campaign.toLowerCase() === slot.slug);
  /** 版本卡片的顺序：**按槽位分开存**，「原版战役」那张固定卡不进去（它拖不动）。 */

  /** 选中一个版本；自制战役顺便把地图面板切过去。 */
  function pickVariant(id: string): void {
    const isVanilla = id === VANILLA;
    setSelected(isVanilla ? null : id);
    setInspecting(isCustom && !isVanilla ? id : null);
  }

  /**
   * 启用当前选中的版本。
   *
   * **启用完留在这一页** —— 以前是 `if (ok) onBack()` 退回战役列表，
   * 用户的原话是「启用后别把我弹回去」。启用成功后 `host.activate` 会刷新库，
   * 这一页的卡片与横幅自己就变成"已启用"了，留在原地才能看见结果。
   */
  async function apply(): Promise<void> {
    await host.activate(slot.slug, selected);
  }

  /** 启用并立刻启动游戏。 */
  async function applyAndPlay(): Promise<void> {
    const ok = await host.activate(slot.slug, selected);
    if (ok) host.launch(slot.slug);
  }

  /** 用户在确认框里点了「删除」。 */
  async function confirmDrop(): Promise<void> {
    const variant = confirming;
    if (!variant) return;
    setConfirming(null);
    const ok = await host.removeVariant(slot.slug, variant.id);
    if (ok && selected === variant.id) setSelected(null);
  }

  /**
   * 版本卡片上的右键菜单。
   *
   * 动作和页面底部的操作条一致，只是多给了个更顺手的入口 ——
   * 卡片上直接右键，不用先选中再去找按钮。
   */
  function showVariantMenu(event: ReactMouseEvent, variant: Variant | null): void {
    const entries: CampaignMenuItem[] = variant
      ? [
          { id: "pick", label: "选择该" + entryNoun },
          { id: "activate", label: "启用该" + entryNoun },
          { id: "play", label: "启用并开始游戏" },
          { id: "edit", label: "编辑信息…", separatorBefore: true },
          { id: "export", label: "导出战役包…" },
          { id: "copy", label: "复制" + entryNoun + "目录路径", separatorBefore: true },
          { id: "drop", label: "删除该" + entryNoun, danger: true },
        ]
      : [
          { id: "pick", label: "选择原版战役" },
          { id: "activate", label: "切换为原版战役" },
          { id: "play", label: "开始游戏" },
        ];

    host.showMenu(event, entries, (id) => {
      if (id === "pick") {
        pickVariant(variant?.id ?? VANILLA);
        return;
      }
      if (id === "activate") {
        void host.activate(slot.slug, variant?.id ?? null);
        return;
      }
      if (id === "play") {
        void applyAndPlay();
        return;
      }
      if (!variant) return;
      if (id === "edit") openEdit(variant);
      if (id === "export") setExportTarget(variant);
      if (id === "drop") setConfirming(variant);
      if (id === "copy") void copyVariantPath(variant);
    });
  }

  /** 把版本目录路径塞进剪贴板，方便用户自己去翻地图 / 动手改。 */
  async function copyVariantPath(variant: Variant): Promise<void> {
    const path = variantPath(host.libraryRoot, slot.slug, variant.id);
    const ok = await copyText(path);
    host.notify(ok ? "success" : "info", ok ? "已复制：" + path : path);
  }

  /* ---------------- 编辑元数据 / 导出 ---------------- */

  function openEdit(variant: Variant): void {
    setEditing(variant);
  }

  /** 把一个星际枢纽战役转成我们库里的版本；成功后刷新并把它从列表里移走。 */
  async function convertHub(campaign: ScnexusCampaign, removeSource: boolean): Promise<boolean> {
    try {
      const result = await api.convertScnexusCampaign(campaign.id, removeSource);
      setConvertingHub(null);
      setHubCampaigns((prev) => prev.filter((item) => item.id !== campaign.id));
      host.refresh();
      const extra = result.warnings.length > 0 ? "（" + result.warnings[0] + "）" : "";
      host.notify("success", "已转为启动器托管：" + result.variant.name + extra);
      return true;
    } catch (error) {
      host.notify("error", errorText(error));
      return false;
    }
  }

  // 自制战役**不铺底图**：它没有官方美术，槽位兜底出来的通用背景只是噪音（卡片自己带封面）
  const art = slot.slug === "custom" ? null : slotArt(slot.slug);

  return (
    <div className="campaigns-menu slot-menu">
      <div className="menu">
        <button className="back" type="button" onClick={onBack}>
          ← 返回战役列表
        </button>

        {/* 头条：官方战役用该资料片的 key art 做底；**自制战役不要底图** ——
            它没有官方美术，铺一张通用背景图只是噪音，卡片自己带封面就够了。 */}
        <header className="banner" style={art ? { backgroundImage: "url(" + art + ")" } : undefined}>
          <div className="banner__scrim" />
          <div className="banner__body">
            <h2 className="banner__title">{slot.display_name}</h2>
          </div>
          <button className="btn btn-primary banner__play" type="button" onClick={() => host.launch(slot.slug)}>
            开始游戏
          </button>
        </header>

        {/* 版本卡片：原版永远排第一 */}
        <div className="section-head">
          <h3 className="section-head__title">
            可选{entryNoun}
            <span className="section-head__count">
              {slot.variants.length + (isCustom ? 0 : 1)}
            </span>
          </h3>
        </div>

        {/* 版本卡片：原版永远排第一（固定卡，不可拖）；玩家版本可拖动排序。 */}
        <div className="grid">
          {!isCustom && (
            <VariantCard
              slot={slot}
              variant={null}
              active={slot.active === null}
              selected={selected === null}
              onPick={() => setSelected(null)}
              onActivate={() => void host.activate(slot.slug, null)}
              onDrop={() => undefined}
              onMenu={(event) => showVariantMenu(event, null)}
              notify={host.notify}
            />
          )}
          {slot.variants.map((item) => (
            <VariantCard
              key={item.id}
              slot={slot}
              variant={item}
              active={slot.active === item.id}
              selected={selected === item.id}
              onPick={() => pickVariant(item.id)}
              onActivate={() => void host.activate(slot.slug, item.id)}
              onDrop={() => setConfirming(item)}
              onMenu={(event) => showVariantMenu(event, item)}
              notify={host.notify}
              onCompanion={() => void host.companionOpen(slot.slug, item.id)}
              onCompanionBrowser={() => void host.companionOpenInBrowser(slot.slug, item.id)}
              companionRunning={
                host.companions.find(
                  (running) => running.campaign_id === slot.slug && running.variant_id === item.id,
                ) ?? null
              }
              onCompanionStop={() => void host.companionStop(slot.slug, item.id)}
            />
          ))}
        </div>

        {/* 星际枢纽托管、还没转过来的战役 —— 空列表时整块不渲染 */}
        {external.length > 0 && (
          <section className="hub-section">
            <div className="section-head">
              <h3 className="section-head__title">
                来自星际枢纽
                <span className="section-head__count">{external.length}</span>
              </h3>
            </div>
            <div className="grid">
              {external.map((item) => (
                <ScnexusCard key={item.id} campaign={item} onConvert={() => setConvertingHub(item)} />
              ))}
            </div>
          </section>
        )}

        {/* 自制战役：地图 + 挂载模组 + 启动 */}
        {isCustom && inspectedVariant && (
          <CustomCampaignPanel
            slot={slot.slug}
            variant={inspectedVariant}
            active={slot.active === inspectedVariant.id}
            refresh={host.refresh}
            notify={host.notify}
            showMenu={host.showMenu}
            onOpenDoc={setOpenedDoc}
            activate={host.activate}
            onCompanion={host.companionOpen}
          />
        )}

        {slot.notice && <p className="hint">{slot.notice}</p>}

        {/* 固定底部操作条：所有按钮都作用于当前选中的改版 */}
        <footer className="actions">
          <span className="actions__label">
            当前选择：
            <strong>{selectedVariant?.name ?? (selected === null ? "原版战役" : selected)}</strong>
            {selectedVariant?.version && <span className="actions__version">{selectedVariant.version}</span>}
          </span>
          <span className="actions__spacer" />
          {selected !== null && (
            <button
              className="btn actions__edit"
              type="button"
              onClick={() => onEditVariant(selected)}
            >
              编辑{entryNoun}
            </button>
          )}
          {selected !== null && (
            <button
              className="btn btn-outline"
              type="button"
              onClick={() => {
                const target = slot.variants.find((item) => item.id === selected);
                if (target) openEdit(target);
              }}
            >
              编辑信息
            </button>
          )}
          <button
            className="btn btn-outline"
            type="button"
            disabled={updateBusy || exporting || host.busy}
            onClick={() => setUpdateNonce((value) => value + 1)}
          >
            更新该{entryNoun}…
          </button>
          <button
            className="btn btn-outline"
            type="button"
            disabled={selected === null}
            onClick={() => {
              const target = slot.variants.find((item) => item.id === selected);
              if (target) setExportTarget(target);
            }}
          >
            导出包…
          </button>
          <button
            className="btn btn-outline"
            type="button"
            disabled={host.busy || exporting || updateBusy}
            onClick={() => {
              if (dirty) void applyAndPlay();
              else host.launch(slot.slug);
            }}
          >
            {dirty ? "启用并开始游戏" : "开始游戏"}
          </button>
          {!isCustom && selectedVariant && (
            <CompanionLauncher
              key={selectedVariant.id}
              slot={slot.slug}
              variant={selectedVariant}
              active={!dirty}
              disabled={host.busy || exporting || updateBusy}
              notify={host.notify}
              onCompanion={() => host.companionOpen(slot.slug, selectedVariant.id)}
            />
          )}
          <button
            className="btn btn-primary"
            type="button"
            disabled={!dirty || host.busy}
            onClick={() => void apply()}
          >
            {dirty ? "启用该" + entryNoun : "当前已启用"}
          </button>
        </footer>

        <UpdateVariantDialog
          slot={slot.slug}
          variantId={selected ?? ""}
          nonce={updateNonce}
          slots={host.slots}
          notify={host.notify}
          refresh={host.refresh}
          onBusy={setUpdateBusy}
        />

        {exportTarget && (
          <ExportSheet
            slot={slot.slug}
            variant={exportTarget}
            notify={host.notify}
            onBusy={setExporting}
            onClose={() => setExportTarget(null)}
          />
        )}

        {convertingHub && (
          <ConvertScnexusSheet
            campaign={convertingHub}
            onClose={() => setConvertingHub(null)}
            onConfirm={(removeSource) => convertHub(convertingHub, removeSource)}
          />
        )}

        {/* 编辑元数据 */}
        {editing && (
          <VariantEditSheet
            slot={slot.slug}
            variant={editing}
            notify={host.notify}
            refresh={host.refresh}
            onClose={() => setEditing(null)}
          />
        )}

        {openedDoc && inspectedVariant && (
          <DocViewer
            slot={slot.slug}
            variantId={inspectedVariant.id}
            doc={openedDoc}
            onClose={() => setOpenedDoc(null)}
            notify={() => undefined}
          />
        )}

        {/* 铺盘前的预演：会动哪些文件，先给人看一眼（自制战役页共用这一块） */}
        {host.pendingActivation && host.pendingActivation.slot === slot.slug && (
          <ActivationPreviewDialog
            variantId={host.pendingActivation.variantId}
            preview={host.pendingActivation.preview}
            busy={host.busy}
            onConfirm={() => void host.confirmActivation()}
            onCancel={host.cancelActivation}
          />
        )}

        {/* 删版本：先确认 */}
        {confirming && (
          <DeleteVariantSheet
            noun={entryNoun}
            variant={confirming}
            onClose={() => setConfirming(null)}
            onConfirm={() => void confirmDrop()}
          />
        )}
      </div>
    </div>
  );
}
