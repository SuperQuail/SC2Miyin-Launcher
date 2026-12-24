import { Button } from "../ui";
import { useAppState } from "../state/AppState";

/**
 * 全局弹窗宿主。
 *
 * - **需要重启**（更新已下载）：说明必须重启的原因，提供「稍后 / 立即重启并安装」
 * - **外部站点**：确认后再交由系统浏览器打开，避免静默跳转
 *
 * 两个弹窗在本项目中只有一份实现。
 */
export function Dialogs({ preview }: { preview: boolean }) {
  const app = useAppState();
  const site = app.sites.sitePending;

  return (
    <>
      {/* 更新下载完成后提示重启（预览方案时不遮挡内容区） */}
      {!preview && app.update.showRestartPrompt && (
        <div className="sheet">
          <div className="sheet__card">
            <div className="sheet__badge">
              <svg className="sheet__icon" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M12 3v10" />
                <path d="M8 9l4 4 4-4" />
                <path d="M4 16v2a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-2" />
              </svg>
            </div>
            <h3 className="sheet__title">更新已下载完成</h3>
            <p className="sheet__text">
              需要重启启动器才能完成安装：正在运行的程序文件不能被覆盖。
              <br />
              重启后版本将变为 <strong>{app.update.updateStaged?.version}</strong>。
            </p>
            <div className="sheet__actions">
              <Button onClick={() => app.update.setShowRestartPrompt(false)}>稍后</Button>
              <Button variant="primary" onClick={() => void app.update.applyUpdateNow()}>
                立即重启并安装
              </Button>
            </div>
          </div>
        </div>
      )}

      {/* 外部站点：确认后再跳转 */}
      {site && (
        <div
          className="sheet"
          onClick={(event) => {
            if (event.target === event.currentTarget) app.sites.cancelSite();
          }}
        >
          <div className="sheet__card">
            <h3 className="sheet__title">在浏览器中打开「{site.name}」？</h3>
            <p className="sheet__text">
              将使用系统默认浏览器打开 <strong>{site.host}</strong>。
              {app.sites.siteProbing ? (
                "（正在检测 HTTPS 可用性…）"
              ) : (
                <>
                  （使用{" "}
                  <strong>{app.sites.siteResolved.startsWith("https") ? "HTTPS" : "HTTP"}</strong>）
                </>
              )}
            </p>
            <div className="sheet__actions">
              <Button onClick={app.sites.cancelSite}>取消</Button>
              <Button variant="primary" disabled={app.sites.siteProbing} onClick={app.sites.confirmSite}>
                打开网站
              </Button>
            </div>
          </div>
        </div>
      )}

      {/* 仍有面板后端运行时退出启动器需先确认，避免误解面板会继续留在后台 */}
      {app.companion.quitPrompt && (
        <div className="sheet">
          <div className="sheet__card">
            <h3 className="sheet__title">退出启动器？</h3>
            <p className="sheet__text">
              还有 {app.companion.quitPrompt.length} 个战役控制面板在后台运行。
              退出启动器将一并结束这些面板进程，面板中的临时状态不会保留。
            </p>
            <ul className="run-list">
              {app.companion.quitPrompt.map((running) => (
                <li key={running.pid}>
                  <span className="run-list__dot" aria-hidden="true" />
                  <span className="run-list__name">{running.name}</span>
                  <span className="run-list__addr">
                    {running.url.replace(/^https?:\/\//, "")}
                  </span>
                </li>
              ))}
            </ul>
            <p className="sheet__note">
              如需继续使用这些面板，请选择「最小化到托盘」：启动器保留在后台，面板保持运行，
              可从托盘图标返回启动器。
            </p>
            <div className="sheet__actions">
              <Button onClick={app.companion.cancelQuit}>取消</Button>
              <Button variant="tonal" onClick={() => void app.companion.minimize()}>
                最小化到托盘
              </Button>
              <Button variant="danger" onClick={() => void app.companion.quit()}>
                退出并结束面板
              </Button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
