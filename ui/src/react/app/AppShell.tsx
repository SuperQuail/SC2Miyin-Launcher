import { Suspense, lazy, useEffect, useLayoutEffect, useRef, type ComponentType } from "react";

import { BACKDROP } from "../../api/art";
import { api } from "../../api/bridge";
import { StartupAnnouncements } from "../announcements/StartupAnnouncements";
import { PackageDropContext } from "../lib/packageDrop";
import { currentRoute } from "../lib/router";
import { showContextMenu } from "../lib/contextMenu";
import { useAppState } from "../state/AppState";
import { useLayoutMode } from "../state/useLayout";
import { Toast } from "../ui";
import { ActivationConflictDialog } from "../views/campaigns/ActivationConflictDialog";
import { CampaignsView } from "../views/campaigns/CampaignsView";
import type { CampaignsHost } from "../views/campaigns/host";
import { CheatsView } from "../views/cheats/CheatsView";
import { CustomView } from "../views/custom/CustomView";
import { HotkeysView } from "../views/hotkeys/HotkeysView";
import { InstallView } from "../views/install/InstallView";
import { MergeDialog } from "../views/merge/MergeDialog";
import type { CustomHost } from "../views/custom/host";
import { ModsView } from "../views/mods/ModsView";
import type { ModsHost } from "../views/mods/useMods";
import { RoomView } from "../views/room/RoomView";
import { SavesView } from "../views/saves/SavesView";
import { SettingsView, type SettingsViewProps } from "../views/settings/SettingsView";
import { UpdateNotice } from "../views/update/UpdateNotice";
import { WheelView } from "../views/wheel/WheelView";
import { Library } from "./Library";
import { Guide, useGuides } from "./Guide";
import { useFirstMod } from "./useFirstMod";
import { reportMountWarnings } from "./boot";
import { ContextMenu } from "./ContextMenu";
import { Dialogs } from "./Dialogs";
import { TopBar } from "./TopBar";
import { useShellEffects } from "./useShellEffects";

/**
 * 界面方案预览（AGENTS §17）。
 *
 * `?preview=<名字>` 时**内容区**换成 `src/preview/<名字>.tsx`，外壳（蓝色顶栏、
 * 背景、窗口按钮）全都是真的 —— 出方案要在真界面里看。
 *
 * 预览件不入库（.gitignore 里有），所以用 glob 而不是 import：别人克隆下来
 * 没有那个目录，匹配到空，一切照旧；生产构建里这段也是死的。
 */
const previewModules = import.meta.env.DEV
  ? (import.meta.glob("../../preview/*.tsx") as Record<string, () => Promise<{ default: ComponentType }>>)
  : {};
const previewName = import.meta.env.DEV
  ? new URLSearchParams(location.search).get("preview")
  : null;
const previewLoader = previewName
  ? previewModules["../../preview/" + previewName + ".tsx"]
  : undefined;
const PreviewView = previewLoader ? lazy(previewLoader) : null;

/**
 * 外壳：顶栏 / 页签 / 窗口按钮 / 内容区 / 全局弹窗。
 *
 * 六个 React 视图**直接渲染**（原来各挂一座 `ReactIsland`）—— 外壳自己就是 React，
 * 数据从 `AppState` 拿，动作直接调，不必再绕 emit / 自定义事件那条回执通道。
 */
export function AppShell() {
  const app = useAppState();
  const guides = useGuides(app.library.slots);
  const recordMod = useFirstMod(app.library.slots, guides.progress.manage < 0);
  const { dragging, receiver } = useShellEffects();
  const [layout] = useLayoutMode();
  const hasPreview = PreviewView !== null;

  // 后端启动时自动挂载模组，没挂全的提示攒着等这里取一次（失败静默）。
  // BootGate 只管等后端就绪，toast 队列在外壳里 —— 挂载后的第一刻才两样都有。
  useEffect(() => {
    void api.takeMountWarnings().then(
      (warnings) => reportMountWarnings(app.notify, warnings),
      () => undefined,
    );
  }, [app.notify]);

  /**
   * 从文件夹导入：先选目录，再进安装页 —— 那一页会自己预检。
   *
   * 走的还是「拖进来」那条通道（`droppedPackages`），安装页不用为此多一条入口。
   */
  async function importFromFolder(entry: "campaign" | "custom"): Promise<void> {
    const path = await api.pickPackageFolder();
    if (!path) return;
    app.library.setDroppedPackages([path]);
    app.nav.openInstall(entry);
  }

  async function returnFromInstall() {
    // 先读取真实安装结果，再返回列表。批量中途失败后手动返回也要看得到已成功的 Mod。
    await app.library.refresh();
    if (currentRoute().view === "install") app.nav.back();
  }

  const campaignsHost: CampaignsHost = {
    onEditorChange: guides.setEditor,
    installation: app.installation.installation,
    slots: app.library.slots,
    libraryRoot: app.installation.libraryRoot,
    loading: app.loading,
    busy: app.busy,
    // 批量入口由安装页消费完整列表，旧版单包对话框只读取第一项。
    droppedPackage: app.library.droppedPackages[0] ?? null,
    consumeDropped: () => app.library.setDroppedPackages([]),
    notify: app.notify,
    reveal: app.installation.reveal,
    bootstrap: () => void app.installation.bootstrap(),
    chooseGameDirectory: () => void app.installation.chooseGameDirectory(),
    showMenu: showContextMenu,
    companions: app.companion.running,
    companionOpen: (campaignId, variantId) => void app.companion.open(campaignId, variantId),
    companionOpenInBrowser: (campaignId, variantId) =>
      void app.companion.openInBrowser(campaignId, variantId),
    companionStop: app.companion.stop,
    launch: (slot) => void app.library.launch(slot),
    activate: app.library.requestActivation,
    removeVariant: app.library.removeVariant,
    refresh: app.library.refresh,
    pendingActivation: app.library.pendingActivation,
    confirmActivation: app.library.confirmActivation,
    cancelActivation: app.library.cancelActivation,
    openCheats: app.nav.openCheats,
    openSettings: () => app.nav.setView("settings"),
    openInstall: () => app.nav.openInstall("campaign"),
    openInstallFolder: () => void importFromFolder("campaign"),
  };

  const customHost: CustomHost = {
    ...campaignsHost,
    openInstall: () => app.nav.openInstall("custom"),
    openInstallFolder: () => void importFromFolder("custom"),
  };

  const modsHost: ModsHost = {
    installationRoot: app.installation.installation?.root ?? null,
    notify: app.notify,
    reveal: app.installation.reveal,
    bootstrap: () => void app.installation.bootstrap(),
    showMenu: showContextMenu,
  };

  const settingsProps: SettingsViewProps = {
    notify: app.notify,
    installation: app.installation.installation,
    libraryRoot: app.installation.libraryRoot,
    isDesktop: app.isDesktop,
    enhanced: app.nav.enhanced,
    autoGuide: guides.automatic,
    installedCampaigns: app.saves.installedCampaigns,
    saves: app.saves.saves,
    saveBackups: app.saves.saveBackups,
    saveIsolation: app.saves.saveIsolation,
    // 状态文件读不出来时不静默当关闭：设置页的隔离卡要把这条提示摆出来
    saveIsolationWarning: app.saves.saveIsolation.warning ?? null,
    slots: app.library.slots,
    libraryLoading: app.loading,
    busy: app.busy,
    launcherVersion: app.installation.launcherVersion,
    update: {
      check: app.update.updateCheck,
      staged: app.update.updateStaged,
      progress: app.update.updateProgress,
      logs: app.update.updateLogs,
      checking: app.update.updateChecking,
      downloading: app.update.updateDownloading,
    },
    actions: {
      chooseGameDirectory: () => void app.installation.chooseGameDirectory(),
      chooseDataRoot: () => void app.installation.chooseDataRoot(),
      reveal: app.installation.reveal,
      collectCampaign: (dir) => void app.saves.collectCampaign(dir),
      toggleSaveIsolation: (enabled) => void app.saves.toggleSaveIsolation(enabled),
      saveCurrentSaves: () => void app.saves.saveCurrentSaves(),
      switchSaveProfile: (name) => void app.saves.switchSaveProfile(name),
      assignSaveProfile: (name, slot) => void app.saves.assignSaveProfile(name, slot),
      // 备份一份存档：外壳的实现要一个"标签"，这里给默认的那个
      backupSaves: () => void app.saves.backupSaves("手动"),
      restoreSaves: (name) => void app.saves.restoreSaves(name),
      refresh: () => {
        void app.saves.refreshSaves();
        void app.saves.refreshInstalled();
      },
      checkUpdate: () => void app.update.checkUpdateNow(false),
      downloadUpdate: () => void app.update.downloadUpdateNow(),
      applyUpdate: () => void app.update.applyUpdateNow(),
      setEnhanced: app.nav.setEnhanced,
      replayGuide: guides.replay,
      setAutoGuide: guides.toggleAutomatic,
      openRoom: () => app.nav.setView("room"),
      openDevPage: app.nav.openDevPage,
    },
  };

  const view = app.nav.view;
  const content = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [view]);
  const pauseStartup = Boolean(
    dragging || app.library.pendingActivation || app.merge.status || app.library.pendingConflict || app.nav.cheatsOpen ||
    app.update.updateNoticeVisible || app.update.showRestartPrompt ||
    app.sites.sitePending || app.companion.quitPrompt
  );

  return (
    <div className={"app" + (layout === "hub" ? " app--hub" : "")}>
      <div className="app-backdrop" />
      <div className="app-wallpaper" style={{ backgroundImage: "url(" + BACKDROP + ")" }} />

      <TopBar preview={hasPreview}
        guideView={(view === "catalog" || view === "hotkeys") && guides.progress[view] >= 0 ? view : undefined}
      />

      {/* 拖拽导入 */}
      {dragging && (
        <div className="dropzone">
          <div className="dropzone__card">
            <div className="dropzone__title">{dragging.title}</div>
            <div className="dropzone__text">{dragging.detail}</div>
          </div>
        </div>
      )}

      <main className="content" ref={content}>
        {PreviewView ? (
          <Suspense fallback={null}>
            <PreviewView />
          </Suspense>
        ) : (
          // 切页时淡入上移，免得页面像被"啪"地换掉
          <PackageDropContext.Provider value={receiver}>
            <div className="view" key={view}>
              {view === "campaigns" && <CampaignsView {...campaignsHost} />}
              {view === "install" && (
                <InstallView
                  entry={app.nav.installEntry}
                  slots={app.library.slots}
                  droppedPackages={app.library.droppedPackages}
                  consumeDropped={() => app.library.setDroppedPackages([])}
                  notify={app.notify}
                  onNewMod={guides.progress.manage < 0 ? undefined : recordMod}
                  onBack={() => void returnFromInstall()}
                  onInstalled={() => void returnFromInstall()}
                />
              )}
              {view === "custom" && <CustomView {...customHost} />}
              {view === "hotkeys" && <HotkeysView />}
              {view === "mods" && <ModsView {...modsHost} />}
              {view === "saves" && (
                <SavesView
                  inventory={app.saves.inventory}
                  busy={app.busy}
                  onScan={() => void app.saves.scanSaves()}
                />
              )}
              {view === "wheel" && (
                <WheelView
                  theme={app.theme.theme}
                  slots={app.library.slots}
                  loading={app.loading}
                  busy={app.busy}
                  activate={app.library.requestActivation}
                  notify={app.notify}
                  pendingActivation={app.library.pendingActivation}
                  confirmActivation={app.library.confirmActivation}
                  cancelActivation={app.library.cancelActivation}
                />
              )}
              {view === "catalog" && (
                <Library notify={app.notify} />
              )}
              {view === "settings" && <SettingsView {...settingsProps} />}
              {view === "room" && <RoomView onBack={() => app.nav.setView("settings")} />}
            </div>
          </PackageDropContext.Provider>
        )}
      </main>

      {/* 提示：挂在 .view **外面** —— 里面那个 view-in 动画会让 .view 变成
          position: fixed 的包含块，提示会掉到屏幕外；切页时也不该丢 */}
      <Toast
        toasts={app.toasts}
        onClose={app.dismiss}
        onPause={app.pauseToasts}
        onResume={app.resumeToasts}
      />

      {/* 启动时发现另一份 data：不冲突的后端直接并，冲突的在这里让用户选 */}
      {app.merge.status && (
        <MergeDialog
          status={app.merge.status}
          choices={app.merge.choices}
          applying={app.merge.applying}
          onChoose={app.merge.setChoice}
          onApply={() => void app.merge.apply()}
          onLater={app.merge.dismiss}
        />
      )}

      {/* 启用时会覆盖另一个已启用战役：先问一句。**这个框出现时一个字节都还没写盘** */}
      {app.library.pendingConflict &&
        (() => {
          const pending = app.library.pendingConflict;
          const slot = app.library.slots.find((item) => item.slug === pending.slot);
          const variant = slot?.variants.find((item) => item.id === pending.variantId);
          const other = pending.conflicts[0];
          return (
            <ActivationConflictDialog
              conflicts={pending.conflicts}
              newCampaign={variant?.name ?? slot?.display_name ?? pending.slot}
              otherCampaign={other ? other.slot_name + " · " + other.variant_name : ""}
              busy={app.busy}
              onUseNew={() => void app.library.confirmConflict()}
              onKeepOther={app.library.cancelConflict}
            />
          );
        })()}

      {/* 作弊码：战役页 / 自制战役页的「工具」里弹出来 */}
      {app.nav.cheatsOpen && <CheatsView notify={app.notify} onClose={app.nav.closeCheats} />}

      {/* 全局右键菜单：任何地方调 showContextMenu() 就能弹 */}
      <ContextMenu />

      {/* 启动时的更新公告（渲染 Release 正文的 Markdown）；出方案时别挡住内容区 */}
      {!hasPreview && (
        <UpdateNotice
          visible={app.update.updateNoticeVisible}
          downloading={app.update.updateDownloading}
          muted={app.update.updateNoticeMuted}
          release={app.update.updateCheck?.latest ?? null}
          onDismiss={app.update.dismissUpdateNotice}
          onMute={app.update.muteThisVersion}
          onMutedChange={app.update.setUpdateNoticeMuted}
          onDownload={() => void app.update.downloadFromNotice()}
          onNotify={app.notify}
        />
      )}

      <Dialogs preview={hasPreview} />
      {!hasPreview && !app.loading && (
        <StartupAnnouncements paused={pauseStartup} notify={app.notify}>
          <Guide paused={pauseStartup} view={view} guides={guides} />
        </StartupAnnouncements>
      )}
    </div>
  );
}
