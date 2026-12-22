import { useEffect, useRef, useState } from "react";

import { MIYIN } from "../../api/art";
import { api } from "../../api/bridge";
import { TAB_DEFS, useTabMode, type TabDef, type TabId } from "../lib/tabMode";
import { useAppState } from "../state/AppState";
import { useLayoutMode } from "../state/useLayout";
import type { ViewId } from "../lib/router";
import { HubIcon } from "./HubIcon";

/** 能作为顶栏视图的标签页（`dev` 是独立入口，不是 SPA 视图）。 */
const TAB_VIEWS: ViewId[] = [
  "campaigns",
  "custom",
  "hotkeys",
  "catalog",
  "wheel",
  "mods",
  "saves",
  "settings",
];

/** 不在标签页里、但枢纽样式页头要显示标题的视图。 */
const VIEW_TITLES: Partial<Record<ViewId, string>> = {
  install: "安装",
  room: "开发者房间",
};

/** 枢纽样式侧栏里的标签项（`dev` 单列，不混在视图里）。 */
type HubTab = TabDef & { id: Exclude<TabId, "dev"> };

/** 主题两档的图标：日间 = 太阳，夜间 = 月亮。 */
function ThemeIcon({ theme }: { theme: string }) {
  if (theme === "dark") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5Z" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="3" />
      <path d="M8 1v1.8M8 13.2V15M1 8h1.8M13.2 8H15M3.2 3.2l1.3 1.3M11.5 11.5l1.3 1.3M12.8 3.2l-1.3 1.3M4.5 11.5l-1.3 1.3" />
    </svg>
  );
}

/**
 * 顶栏，同时是标题栏：空白处按住可以拖窗口。
 *
 * 我们关掉了系统边框（`decorations: false`），所以最小化 / 最大化 / 关闭得自己画。
 * 浏览器演示模式下这几条命令是桩，按钮照常显示（和外壳原来一样）。
 *
 * 界面样式为「枢纽」时不渲染顶栏，改为左侧导航栏 + 页头标题（参考 scnexus 的
 * AppLayout / AppSidebar）；两者共用同一份导航状态与右侧控件。
 */
export function TopBar({ preview, guideView }: { preview: boolean; guideView?: ViewId }) {
  const app = useAppState();
  const [layout] = useLayoutMode();
  const [maximized, setMaximized] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const { visible } = useTabMode();
  // 重看被隐藏页签的引导时临时显示入口，不改用户的标签页偏好。
  const tabs = app.nav.enhanced ? TAB_DEFS.map(tab => tab.id)
    : guideView === "catalog" || guideView === "hotkeys" ? [...visible, guideView] : visible;
  const tabsRef = useRef<HTMLElement | null>(null);
  const visibleKey = tabs.join(",");
  const visibleTabs = TAB_DEFS.filter(
    (tab): tab is HubTab => tab.id !== "dev" && tabs.includes(tab.id as TabId),
  );
  const showDev = tabs.includes("dev");

  async function syncMaximized(): Promise<void> {
    try {
      setMaximized(await api.windowIsMaximized());
    } catch {
      // 拿不到就当没最大化
    }
  }

  useEffect(() => {
    if (!app.isDesktop) return;
    void syncMaximized();
    // 双击标题栏 / Win+↑ 是系统改的，只能靠 resize 补上
    const onResize = () => void syncMaximized();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
    // 只在桌面壳里挂；syncMaximized 每次渲染都是新的，不进依赖
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app.isDesktop]);

  async function toggleMaximize(): Promise<void> {
    try {
      setMaximized(await api.windowToggleMaximize());
    } catch {
      // 忽略
    }
  }

  /**
   * 按住顶栏拖动窗口。
   *
   * 本来 `data-tauri-drag-region` 就够了，但它有个坑：**只认事件落在带这个属性的
   * 元素本身**。点了里面带文字的 span、或任何子元素，就不响应 —— 用户的感觉就是
   * 「有时候能拖有时候不能」。所以自己接管：落点不在按钮/链接/输入框/窗口控件上就调
   * 系统的拖动。
   */
  function startWindowDrag(event: React.MouseEvent): void {
    if (event.button !== 0) return;

    const target = event.target as HTMLElement | null;
    if (target?.closest("button, a, input, select, textarea, .winctl")) return;

    void (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().startDragging();
      } catch {
        // 浏览器演示模式没有这个能力，忽略
      }
    })();
  }

  // 当前页被模式隐藏了（切模式 / 改自定义）：回到战役页。
  useEffect(() => {
    if (TAB_VIEWS.includes(app.nav.view) && !tabs.includes(app.nav.view as TabId)) {
      app.nav.setView("campaigns");
    }
  }, [app.nav.view, visibleKey]);

  // 选中的标签页滚进可视区（窄窗横向滚动时不能让它藏在外边）。
  useEffect(() => {
    const active = tabsRef.current?.querySelector<HTMLElement>(".tab--active");
    active?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [app.nav.view, visibleKey]);

  /** 顶栏窄到横向溢出时，鼠标滚轮也能左右滚标签页。 */
  function scrollTabs(event: React.WheelEvent<HTMLElement>): void {
    const el = event.currentTarget;
    if (el.scrollWidth <= el.clientWidth) return;
    if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) el.scrollLeft += event.deltaY;
  }

  const themeTitle = app.theme.mode === "light" ? "日间（切换为夜间）" : "夜间（切换为日间）";

  /** 右侧这几件在两种布局下共用，只是摆放位置不同。 */
  const themeButton = (
    <button className="themectl" type="button" title={themeTitle} onClick={app.theme.cycleTheme}>
      <ThemeIcon theme={app.theme.theme} />
    </button>
  );

  const statusTags = (
    <>
      {app.update.updateAvailable && (
        <button
          className="update-badge"
          type="button"
          title="有新版本可用，打开设置页查看"
          onClick={() => app.nav.setView("settings")}
        >
          {/* 下载图标：向下箭头落进托盘，用户一眼就知道是"可以下载新版本" */}
          <svg className="update-badge__icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 1.5v7.5" />
            <path d="M5 6.5 8 9.5l3-3" />
            <path d="M2.5 11v1.5A2 2 0 0 0 4.5 14.5h7a2 2 0 0 0 2-2V11" />
          </svg>
          <span>新版本 {app.update.updateAvailable}</span>
        </button>
      )}
      {!app.isDesktop && <span className="tag tag--demo">演示模式</span>}
      {/* 启动器自己的版本：以前这里只显示游戏构建号，很容易被当成启动器版本 */}
      {app.installation.launcherVersion && (
        <span className="tag tag--app" title="弥音启动器版本">
          v{app.installation.launcherVersion}
        </span>
      )}
      {app.installation.installation && (
        <span className="tag tag--sc2" title="星际争霸 II 版本">
          SC2 {app.installation.installation.version}
        </span>
      )}
    </>
  );

  // 自绘的窗口按钮：系统边框已经关掉了
  const windowControls = (
    <div className="winctl">
      <button
        className="winctl__btn"
        type="button"
        title="最小化"
        onClick={() => void api.windowMinimize()}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2.5 6h7" />
        </svg>
      </button>
      <button
        className="winctl__btn"
        type="button"
        title={maximized ? "还原" : "最大化"}
        onClick={() => void toggleMaximize()}
      >
        {maximized ? (
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <rect x="2.5" y="4.5" width="5" height="5" rx="1" />
            <path d="M4.5 4.5v-2h5v5h-2" />
          </svg>
        ) : (
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <rect x="2.5" y="2.5" width="7" height="7" rx="1.5" />
          </svg>
        )}
      </button>
      <button
        className="winctl__btn winctl__btn--close"
        type="button"
        title="关闭"
        onClick={() => void api.windowClose()}
      >
        <svg viewBox="0 0 12 12" aria-hidden="true">
          <path d="M3 3l6 6" />
          <path d="M9 3l-6 6" />
        </svg>
      </button>
    </div>
  );

  if (layout === "hub") {
    const title =
      VIEW_TITLES[app.nav.view] ??
      TAB_DEFS.find((tab) => tab.id === app.nav.view)?.label ??
      "弥音启动器";

    return (
      <>
        <aside
          className={"hub-side" + (collapsed ? " hub-side--collapsed" : "")}
          data-tauri-drag-region
          onMouseDown={startWindowDrag}
        >
          <div className="hub-brand" data-tauri-drag-region>
            <span className="hub-brand__avatar">
              <img src={MIYIN.chibi} alt="弥音" />
            </span>
            {!collapsed && <span className="hub-brand__name">弥音启动器</span>}
          </div>

          <nav className="hub-nav" aria-label="主导航">
            {preview ? (
              <span className="hub-nav__item hub-nav__item--on">
                <HubIcon name="campaigns" />
                {!collapsed && <span className="hub-nav__label">预览</span>}
              </span>
            ) : (
              visibleTabs.map((tab) => (
                <button
                  key={tab.id}
                  className={"hub-nav__item" + (app.nav.view === tab.id ? " hub-nav__item--on" : "")}
                  type="button"
                  title={tab.label}
                  aria-current={app.nav.view === tab.id ? "page" : undefined}
                  onClick={() => app.nav.setView(tab.id)}
                >
                  <HubIcon name={tab.id} />
                  {!collapsed && <span className="hub-nav__label">{tab.label}</span>}
                </button>
              ))
            )}
            {/* 开发者页是独立入口（整页跳过去），不是这个 SPA 里的视图 */}
            {!preview && showDev && (
              <button
                className="hub-nav__item hub-nav__item--dev"
                type="button"
                title="开发者页（实验）：扫描游戏目录、查看文件、记录版本"
                onClick={app.nav.openDevPage}
              >
                <HubIcon name="dev" />
                {!collapsed && (
                  <>
                    <span className="hub-nav__label">开发</span>
                    <span className="hub-nav__badge">实验</span>
                  </>
                )}
              </button>
            )}
          </nav>

          <div className="hub-side__foot">
            {!collapsed && app.installation.launcherVersion && (
              <span className="hub-side__version">v{app.installation.launcherVersion}</span>
            )}
            <button
              className="hub-side__toggle"
              type="button"
              title={collapsed ? "展开侧栏" : "收起侧栏"}
              aria-label={collapsed ? "展开侧栏" : "收起侧栏"}
              aria-expanded={!collapsed}
              onClick={() => setCollapsed((value) => !value)}
            >
              <HubIcon name={collapsed ? "expand" : "collapse"} />
            </button>
          </div>
        </aside>

        <header className="hub-head" data-tauri-drag-region onMouseDown={startWindowDrag}>
          <h1 className="hub-head__title">{preview ? "预览" : title}</h1>
          <div className="hub-head__right">
            {themeButton}
            {statusTags}
          </div>
          {windowControls}
        </header>
      </>
    );
  }

  return (
    <header className="topbar" data-tauri-drag-region onMouseDown={startWindowDrag}>
      <div className="brand" data-tauri-drag-region>
        <span className="brand__avatar">
          <img src={MIYIN.chibi} alt="弥音" />
        </span>
        <div className="brand__text">
          <span className="brand__name">弥音启动器</span>
          <span className="brand__sub">MiYin Launcher</span>
        </div>
      </div>

      {preview ? (
        <span className="tab tab--active">预览</span>
      ) : (
        <nav className="tabs" data-tauri-drag-region ref={tabsRef} onWheel={scrollTabs}>
          {visibleTabs.map((tab) => (
            <button
              key={tab.id}
              className={"tab" + (app.nav.view === tab.id ? " tab--active" : "")}
              type="button"
              onClick={() => app.nav.setView(tab.id)}
            >
              {tab.label}
            </button>
          ))}
          {/* 开发者页是独立入口（整页跳过去），不是这个 SPA 里的视图 */}
          {showDev && (
            <button
              className="tab tab--dev"
              type="button"
              title="开发者页（实验）：扫描游戏目录、查看文件、记录版本"
              onClick={app.nav.openDevPage}
            >
              开发
              <span className="tab__badge">实验</span>
            </button>
          )}
        </nav>
      )}

      <div className="topbar__right">
        {themeButton}
        {statusTags}
      </div>

      {windowControls}
    </header>
  );
}
