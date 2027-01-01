import { Suspense, lazy, useEffect, useLayoutEffect, useRef, type ComponentType } from "react";

import { api } from "../../api/bridge";
import { PackageDropContext } from "../lib/packageDrop";
import { currentRoute } from "../lib/router";
import { showContextMenu } from "../lib/contextMenu";
import { useAppState } from "../state/AppState";
import { useLayoutMode } from "../state/useLayout";
import { useWallpaper } from "../state/useWallpaper";
import { Toast } from "../ui";
import { ActivationConflictDialog } from "../views/campaigns/ActivationConflictDialog";
import { ImportProgressBar } from "../views/install/ImportProgressBar";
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
import { BilibiliView } from "../views/bilibili/BilibiliView";
import { SavesView } from "../views/saves/SavesView";
import { SettingsView, type SettingsViewProps } from "../views/settings/SettingsView";
import { UpdateNotice } from "../views/update/UpdateNotice";
import { WheelView } from "../views/wheel/WheelView";
import { Library } from "./Library";
import { reportMountWarnings } from "./boot";
import { ContextMenu } from "./ContextMenu";
import { Dialogs } from "./Dialogs";
import { TopBar } from "./TopBar";
import { useShellEffects } from "./useShellEffects";

/**
 * 界面方案预览（AGENTS §17）。
 *
 * `?preview=<名字>` 时**内容区**替换为 `src/preview/<名字>.tsx`，外壳（顶栏、
 * 背景、窗口按钮）仍为真实实现，以便在真实界面中查看方案。
 *
 * 预览文件不入库（见 .gitignore），因此使用 glob 而非 import：克隆后不存在该目录时
 * 匹配为空，功能不受影响；生产构建中这段代码不会执行。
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
 * 各 React 视图**直接渲染**：外壳本身即为 React 组件，数据取自 `AppState`，
 * 动作直接调用，无须经 emit / 自定义事件通道转接。
 */
export function AppShell() {
  const app = useAppState();
  const { dragging, receiver } = useShellEffects();
  const [layout] = useLayoutMode();
  const wallpaper = useWallpaper();
  const hasPreview = PreviewView !== null;

  // 后端启动时自动挂载模组，未完全挂载的提示在此取出一次（失败静默）。
  // BootGate 只负责等待后端就绪，toast 队列在外壳中，因此只有此处两者同时就绪。
  useEffect(() => {
    void api.takeMountWarnings().then(
      (warnings) => reportMountWarnings(app.notify, warnings),
      () => undefined,
    );
  }, [app.notify]);

  /**
   * 从文件夹导入：先选择目录，再进入安装页，由安装页自行预检。
   *
   * 沿用「拖入」通道（`droppedPackages`），安装页无须为此增加入口。
   */
  async function importFromFolder(entry: "campaign" | "custom"): Promise<void> {
    const path = await api.pickPackageFolder();
    if (!path) return;
    app.library.setDroppedPackages([path]);
    app.nav.openInstall(entry);
  }

  async function returnFromInstall() {
    // 先读取真实安装结果，再返回列表；批量中途失败后手动返回时也应看到已成功的 Mod
    await app.library.refresh();
    if (currentRoute().view === "install") app.nav.back();
  }

  const campaignsHost: CampaignsHost = {
    installation: app.installation.installation,
    slots: app.library.slots,
    libraryRoot: app.installation.libraryRoot,
    loading: app.loading,
    busy: app.busy,
    // 安装页消费完整列表；单包对话框只读取第一项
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
    installedCampaigns: app.saves.installedCampaigns,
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
      refresh: () => void app.saves.refreshInstalled(),
      checkUpdate: () => void app.update.checkUpdateNow(false),
      downloadUpdate: () => void app.update.downloadUpdateNow(),
      applyUpdate: () => void app.update.applyUpdateNow(),
      openRoom: app.nav.openRoom,
      openDevPage: app.nav.openDevPage,
    },
  };

  const view = app.nav.view;
  const content = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [view]);

  return (
    <div className={"app" + (layout === "hub" ? " app--hub" : "")}>
      <div className="app-backdrop" />
      <div className="app-wallpaper" style={{ backgroundImage: "url(" + wallpaper.url + ")" }} />

      <TopBar preview={hasPreview} />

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
          // 切页时淡入并上移，避免页面突兀切换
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
                  saves={app.saves.saves}
                  saveBackups={app.saves.saveBackups}
                  saveIsolation={app.saves.saveIsolation}
                  saveIsolationWarning={app.saves.saveIsolation.warning ?? null}
                  slots={app.library.slots}
                  actions={{
                    toggleSaveIsolation: (enabled) => void app.saves.toggleSaveIsolation(enabled),
                    saveCurrentSaves: () => void app.saves.saveCurrentSaves(),
                    switchSaveProfile: (name) => void app.saves.switchSaveProfile(name),
                    assignSaveProfile: (name, slot) => void app.saves.assignSaveProfile(name, slot),
                    backupSaves: () => void app.saves.backupSaves("手动"),
                    restoreSaves: (name) => void app.saves.restoreSaves(name),
                  }}
                  scanSaves={() => void app.saves.scanSaves()}
                  refreshSaves={() => void app.saves.refreshSaves()}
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
              {view === "bilibili" && (
                <BilibiliView isDesktop={app.isDesktop} notify={app.notify} />
              )}
              {view === "settings" && <SettingsView {...settingsProps} />}
              {view === "room" && <RoomView onBack={() => app.nav.setView("settings")} />}
            </div>
          </PackageDropContext.Provider>
        )}
      </main>

      {/* 提示：挂载在 .view **之外**。view-in 动画会使 .view 成为 position: fixed 的
          包含块，导致提示移出屏幕；切页时也不应丢失 */}
      {/* 启用 Mod / 停用冲突 Mod / 清空 Maps 与 Mods 的进度条：挂在全局，切页也不丢 */}
      {app.library.progressLabel &&
        (app.busy || app.library.progress.outcome !== null) && (
          <div className="global-progress-rail">
            <ImportProgressBar
              deploy
              stage={app.library.progress.stage}
              percent={app.library.progress.percent}
              files={app.library.progress.files}
              totalFiles={app.library.progress.totalFiles}
              bytes={app.library.progress.bytes}
              outcome={app.library.progress.outcome}
              label={app.library.progressLabel}
              titleDone={
                app.library.progressLabel.startsWith("正在清空")
                  ? "清空完成"
                  : app.library.progressLabel.startsWith("正在停用")
                    ? "已停用冲突 Mod"
                    : "启用完成"
              }
              titleFailed={
                app.library.progressLabel.startsWith("正在清空")
                  ? "清空失败"
                  : app.library.progressLabel.startsWith("正在停用")
                    ? "停用失败"
                    : "启用失败"
              }
            />
          </div>
        )}

      <Toast
        toasts={app.toasts}
        onClose={app.dismiss}
        onPause={app.pauseToasts}
        onResume={app.resumeToasts}
      />

      {/* 启动时发现的另一份 data：不冲突的部分由后端直接合并，冲突部分在此由用户选择 */}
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

      {/* 部署冲突（其他 Mod 占用或未托管文件）：需先取消或清空 Maps / Mods。
          **该对话框出现时尚未写入任何文件** */}
      {app.library.pendingConflict &&
        (() => {
          const pending = app.library.pendingConflict;
          const slot = app.library.slots.find((item) => item.slug === pending.slot);
          const variant = slot?.variants.find((item) => item.id === pending.variantId);
          return (
            <ActivationConflictDialog
              conflicts={pending.conflicts}
              newCampaign={variant?.name ?? slot?.display_name ?? pending.slot}
              busy={app.busy}
              onCancel={app.library.cancelConflict}
              onDisableMods={() => void app.library.disableConflict()}
              onClearRecycle={() => void app.library.clearConflict("recycle")}
              onClearDelete={() => void app.library.clearConflict("delete")}
            />
          );
        })()}

      {/* 作弊码：由战役页 / 自制战役页的「工具」入口打开 */}
      {app.nav.cheatsOpen && <CheatsView notify={app.notify} onClose={app.nav.closeCheats} />}

      {/* 全局右键菜单：任意位置调用 showContextMenu() 即可弹出 */}
      <ContextMenu />

      {/* 启动时的更新公告（渲染 Release 正文的 Markdown）；预览方案时不遮挡内容区 */}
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
    </div>
  );
}
