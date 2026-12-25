import { useEffect, useRef, useState, type MouseEvent } from "react";
import { createRoot } from "react-dom/client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import "../styles/tokens.css";
import "./player.css";

interface PlayerPayload {
  url: string;
  title: string;
}

function readInitial(): PlayerPayload {
  const params = new URLSearchParams(location.search);
  return { url: params.get("url") ?? "", title: params.get("title") ?? "" };
}

function hasTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 浏览器预览里没有 Tauri 窗口 API，退回无操作状态。 */
function appWindow() {
  if (!hasTauri()) return null;
  return getCurrentWindow();
}

/**
 * 弹幕小窗：无边框小窗口，舞台区域由子 WebView 加载完整 B 站视频页并自动进入网页全屏，
 * 保留完整清晰度切换与弹幕；顶栏负责拖动、置顶、窗口化全屏、最小化与关闭。
 */
function PlayerWindow() {
  const [video, setVideo] = useState<PlayerPayload>(readInitial);
  const [pinned, setPinned] = useState(true);
  const [maximized, setMaximized] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const stageRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    let off: (() => void) | undefined;
    void listen<PlayerPayload>("player://load", (event) => {
      if (!cancelled) setVideo(event.payload);
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else off = unlisten;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      off?.();
    };
  }, []);

  useEffect(() => {
    const win = appWindow();
    if (!win) return;
    void win.isAlwaysOnTop().then(setPinned).catch(() => {});
    const syncMaximized = () => {
      void win.isMaximized().then(setMaximized).catch(() => {});
    };
    syncMaximized();
    window.addEventListener("resize", syncMaximized);
    return () => window.removeEventListener("resize", syncMaximized);
  }, []);

  useEffect(() => {
    document.title = video.title ? video.title + " · 弹幕小窗" : "弹幕小窗 · 哔哩哔哩";
  }, [video.title]);

  useEffect(() => {
    if (!hasTauri()) return;
    const stage = stageRef.current;
    if (!stage || !video.url) return;
    let frame = 0;
    const sync = () => {
      window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(() => {
        const rect = stage.getBoundingClientRect();
        if (rect.width < 2 || rect.height < 2) return;
        // 右下角留出 16px 给调整大小的拖拽角，子 WebView 不遮挡它
        void invoke("player_video_show", {
          x: Math.round(rect.left),
          y: Math.round(rect.top),
          width: Math.max(1, Math.round(rect.width - 16)),
          height: Math.max(1, Math.round(rect.height - 16)),
          url: video.url,
        })
          .then(() => setError(null))
          .catch((reason) => setError(errorText(reason)));
      });
    };
    sync();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
    observer?.observe(stage);
    window.addEventListener("resize", sync);
    return () => {
      window.cancelAnimationFrame(frame);
      observer?.disconnect();
      window.removeEventListener("resize", sync);
    };
  }, [video.url]);

  async function togglePinned() {
    const next = !pinned;
    const win = appWindow();
    if (!win) {
      setPinned(next);
      return;
    }
    try {
      await win.setAlwaysOnTop(next);
      setPinned(next);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function toggleMaximize() {
    const win = appWindow();
    if (!win) {
      setMaximized((current) => !current);
      return;
    }
    try {
      await win.toggleMaximize();
      setMaximized(await win.isMaximized());
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function minimize() {
    const win = appWindow();
    if (!win) return;
    try {
      await win.minimize();
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function close() {
    const win = appWindow();
    if (!win) return;
    try {
      await win.close();
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  function startDrag(event: MouseEvent) {
    if (event.button !== 0) return;
    if ((event.target as HTMLElement | null)?.closest("button")) return;
    void appWindow()?.startDragging().catch(() => {});
  }

  function startResize(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    void appWindow()?.startResizeDragging("SouthEast").catch(() => {});
  }

  return (
    <div className="player">
      <header className="player__bar" onMouseDown={startDrag}>
        <span className="player__mark" aria-hidden="true">
          B
        </span>
        <span className="player__title" title={video.title}>
          {video.title || "弹幕小窗播放"}
        </span>
        <div className="player__actions">
          <button
            type="button"
            className={"player__btn" + (pinned ? " player__btn--on" : "")}
            title={pinned ? "取消置顶" : "置顶窗口"}
            aria-label={pinned ? "取消置顶" : "置顶窗口"}
            aria-pressed={pinned}
            onClick={() => void togglePinned()}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M9.5 2.5l4 4-2.2.7-1.6 1.6.8 3.2-1.1 1.1-2.7-2.7-3.2 3.2-.8-.8 3.2-3.2-2.7-2.7 1.1-1.1 3.2.8 1.6-1.6z" />
            </svg>
          </button>
          <button
            type="button"
            className="player__btn"
            title={maximized ? "还原小窗" : "窗口化全屏"}
            aria-label={maximized ? "还原小窗" : "窗口化全屏"}
            onClick={() => void toggleMaximize()}
          >
            {maximized ? (
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <rect x="2.5" y="5.5" width="8" height="8" rx="1.4" />
                <path d="M5.5 5.5v-1a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-1" />
              </svg>
            ) : (
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10" />
              </svg>
            )}
          </button>
          <button
            type="button"
            className="player__btn"
            title="最小化"
            aria-label="最小化"
            onClick={() => void minimize()}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M3.5 8h9" />
            </svg>
          </button>
          <button
            type="button"
            className="player__btn player__btn--close"
            title="关闭"
            aria-label="关闭"
            onClick={() => void close()}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M4 4l8 8M12 4l-8 8" />
            </svg>
          </button>
        </div>
      </header>
      <main className="player__stage" ref={stageRef}>
        {!hasTauri() ? (
          <div className="player__empty">
            <strong>弹幕小窗预览</strong>
            <span>{video.url || "没有拿到视频地址"}</span>
          </div>
        ) : (
          <div className="player__empty">
            <span>正在加载视频…</span>
          </div>
        )}
      </main>
      <div
        className="player__grip"
        onMouseDown={startResize}
        title="拖动调整小窗大小"
        aria-hidden="true"
      />
      {error && <div className="player__error">{error}</div>}
    </div>
  );
}

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

const container = document.getElementById("player-root");
if (container) {
  createRoot(container).render(<PlayerWindow />);
}
