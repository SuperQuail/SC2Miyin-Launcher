import { useCallback, useEffect, useRef, useState } from "react";
import { repository } from "../../../../package.json";

import { formatBytes } from "../../../api/art";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { renderMarkdown } from "../../../api/markdown";
import type { NetworkSettings, Staged, UpdateCheck, UpdateProgress } from "../../../api/types";
import { canSelfUpdate, useCapabilities } from "../../state/useCapabilities";
import { Button } from "../../ui";

/**
 * 更新面板（React 版，从 `components/UpdatePanel.vue` 整块迁过来）：
 * 检查 / 下载 / 安装，外加一个**内嵌终端**告诉用户正在发生什么。
 *
 * 状态仍归外壳（顶栏的更新角标也要读同一份），这里通过 props 拿、通过 emit 触发动作。
 */
export interface UpdatePanelProps {
  notify: (kind: "success" | "error", text: string) => void;
  launcherVersion: string;
  check: UpdateCheck | null;
  staged: Staged | null;
  progress: UpdateProgress | null;
  logs: string[];
  checking: boolean;
  downloading: boolean;
  checkNow: () => void;
  downloadNow: () => void;
  applyNow: () => void;
}

export function UpdatePanel(props: UpdatePanelProps) {
  const canUpdate = canSelfUpdate(useCapabilities());
  const { notify, check, staged, progress, logs, checking, downloading } = props;

  const [network, setNetwork] = useState<NetworkSettings>({
    proxy_mode: "auto",
    proxy_url: null,
    use_mirrors: true,
    receive_prerelease_updates: false,
  });
  const [proxy, setProxy] = useState<{ url: string; source: string } | null>(null);
  const [savingNetwork, setSavingNetwork] = useState(false);
  const [showNotes, setShowNotes] = useState(false);
  const logBox = useRef<HTMLDivElement | null>(null);
  const panelBox = useRef<HTMLElement | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        setNetwork(await api.networkSettings());
        setProxy(await api.detectedProxy());
      } catch (error) {
        notify("error", errorText(error));
      }
    })();
  }, [notify]);

  // 从更新公告跳过来时自动开始下载 —— 把面板滚到视线里，
  // 否则用户只听到"在下载"却看不到进度条与终端
  useEffect(() => {
    if (!downloading) return;
    panelBox.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  }, [downloading]);

  // 终端自动滚到底：用户进来看到的是最新一行，而不是最老的
  useEffect(() => {
    if (logBox.current) logBox.current.scrollTop = logBox.current.scrollHeight;
  }, [logs.length]);

  const latest = check?.latest ?? null;
  const notes = latest?.notes?.trim() ?? "";
  const notesHtml = renderMarkdown(notes);
  const percent = progress?.percent ?? 0;
  const hasPercent = progress?.percent != null;

  const networkLabel = check?.via ?? proxy?.source ?? "直连";

  /** 进度文本；总长度未知时只说已下载多少。 */
  const progressText = progress
    ? progress.total
      ? formatBytes(progress.done) + " / " + formatBytes(progress.total)
      : formatBytes(progress.done)
    : "";

  const saveNetwork = useCallback(async () => {
    setSavingNetwork(true);
    try {
      await api.setNetworkSettings(network);
      setProxy(await api.detectedProxy());
      notify("success", "网络设置已保存");
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setSavingNetwork(false);
    }
  }, [network, notify]);

  function openRelease(): void {
    const url = latest?.html_url || repository + "/releases";
    void api.openUrl(url).catch((error) => notify("error", errorText(error)));
  }

  /** 更新说明里的链接交给系统浏览器打开，避免 WebView 自己跳走。 */
  function onNotesClick(event: React.MouseEvent<HTMLDivElement>): void {
    const anchor = (event.target as HTMLElement | null)?.closest("a");
    if (!anchor) return;
    event.preventDefault();
    const href = anchor.getAttribute("href") ?? "";
    if (!/^https?:\/\//i.test(href)) return;
    void api.openUrl(href).catch((error) => notify("error", errorText(error)));
  }

  return (
    <section ref={panelBox} className="card panel settings-update">
      <header className="panel__head">
        <h4 className="panel__title">更新</h4>
        <span className="panel__version">当前 {props.launcherVersion || "…"}</span>
      </header>

      <p className="panel__note">
        启动时<strong>自动检查</strong>一次启动器更新。发现新版本后，右上角显示下载标记。
        自动模式下，代理连接失败时会尝试直连。
      </p>

      <div className="row">
        <Button variant="tonal" disabled={checking} onClick={props.checkNow}>
          {checking ? "检查中…" : "重新检查"}
        </Button>
        <Button onClick={openRelease}>打开发行页面</Button>
        <span className="row__hint">网络：{networkLabel}</span>
      </div>

      {latest && check?.available ? (
        <div className="release">
          <div className="release__head">
            <span className="release__version">{latest.version}</span>
            {latest.prerelease && <span className="tag tag--warn">预发行</span>}
            <span className="release__date">{latest.published_at.slice(0, 10)}</span>
          </div>

          {notesHtml && (
            <div
              className={"markdown release__notes" + (showNotes ? "" : " release__notes--folded")}
              onClick={onNotesClick}
              dangerouslySetInnerHTML={{ __html: notesHtml }}
            />
          )}
          {notes.length > 160 && (
            <Button onClick={() => setShowNotes((value) => !value)}>
              {showNotes ? "收起说明" : "展开说明"}
            </Button>
          )}

          {/* 进度条 */}
          {(downloading || progress) && (
            <div className="progress">
              <div className="progress__track">
                <div
                  className={"progress__fill" + (hasPercent ? "" : " progress__fill--unknown")}
                  style={hasPercent ? { width: percent + "%" } : undefined}
                />
              </div>
              <div className="progress__meta">
                {hasPercent && <span className="progress__percent">{Math.round(percent)}%</span>}
                <span className="progress__bytes">{progressText}</span>
              </div>
            </div>
          )}

          <div className="row">
            {canUpdate ? (
              <>
                <Button variant="primary" disabled={downloading} onClick={props.downloadNow}>
                  {downloading ? "下载中…" : staged ? "重新下载" : "下载"}
                </Button>
                <Button variant="primary" disabled={!staged} onClick={props.applyNow}>
                  安装并重启
                </Button>
              </>
            ) : (
              // Windows 与 macOS 都支持应用内更新；能力表说不行的平台只留手动下载
              <span className="row__hint">
                当前平台不支持应用内自动更新，请通过「打开发行页面」手动下载新版本。
              </span>
            )}
            {staged && <span className="row__hint">已就绪：{staged.version}</span>}
          </div>
        </div>
      ) : check && !check.error && !check.available ? (
        <p className="panel__ok">已经是最新版本。</p>
      ) : check?.error ? (
        <p className="panel__warn">{check.error}</p>
      ) : null}

      {/* 内嵌终端 */}
      <div className="console">
        <div className="console__head">
          <span className="console__title">更新日志</span>
          <span className="console__hint">显示本次更新的完整过程</span>
        </div>
        <div ref={logBox} className="console__body">
          {logs.length === 0 ? (
            <p className="console__empty">暂无日志。启动时自动检查完成后将显示日志。</p>
          ) : (
            logs.map((line, index) => (
              <p key={index} className="console__line">
                {line}
              </p>
            ))
          )}
        </div>
      </div>

      <hr className="divider" />

      <h5 className="panel__sub">网络与更新通道</h5>

      <label className="field">
        <span className="field__label">代理</span>
        <select
          className="field__input"
          value={network.proxy_mode}
          onChange={(event) =>
            setNetwork({ ...network, proxy_mode: event.target.value as NetworkSettings["proxy_mode"] })
          }
        >
          <option value="auto">自动（依次尝试：环境变量、系统代理、直连）</option>
          <option value="off">不使用代理</option>
          <option value="manual">手动指定</option>
        </select>
      </label>

      {network.proxy_mode === "manual" && (
        <label className="field">
          <span className="field__label">代理地址</span>
          <input
            className="field__input"
            type="text"
            placeholder="http://127.0.0.1:7897"
            value={network.proxy_url ?? ""}
            onChange={(event) => setNetwork({ ...network, proxy_url: event.target.value })}
          />
        </label>
      )}

      <label className="check">
        <input
          type="checkbox"
          checked={network.use_mirrors}
          onChange={(event) => setNetwork({ ...network, use_mirrors: event.target.checked })}
        />
        <span>下载时自动尝试 GitHub 镜像加速（中国大陆网络推荐）</span>
      </label>

      <label className="check">
        <input
          type="checkbox"
          checked={network.receive_prerelease_updates}
          onChange={(event) =>
            setNetwork({ ...network, receive_prerelease_updates: event.target.checked })
          }
        />
        <span>接收预发行版本（alpha / beta）</span>
      </label>

      <div className="row">
        <Button variant="tonal" disabled={savingNetwork} onClick={() => void saveNetwork()}>
          {savingNetwork ? "保存中…" : "保存网络设置"}
        </Button>
      </div>
    </section>
  );
}
