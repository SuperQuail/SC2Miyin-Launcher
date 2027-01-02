import { useEffect, useMemo, useRef, useState } from "react";

import type { BilibiliBrowserState } from "../../../api/types";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import {
  BILIBILI_HOME,
  BILIBILI_LOGIN,
  SC2_SPACE_VIDEO,
  bvidFromUrl,
  normalizeBilibiliInput,
  parseBilibiliLogin,
} from "../../lib/bilibili";
import { setParams, useRoute } from "../../lib/router";
import type { Notify } from "../../state/useNotify";
import "./bilibili.css";

const POPULAR_URL = "https://www.bilibili.com/v/popular/all";
const SC2_SEARCH_URL = "https://search.bilibili.com/all?keyword=" + encodeURIComponent("SC2绝迹");

/**
 * 哔哩哔哩页：桌面壳里在主窗口内容区挂一个内嵌 WebView 显示 B 站页面。
 *
 * 子 WebView 的显示区域由这里按舞台占位的矩形同步过去；登录态由内嵌页探回显示，
 * 视频链接可以用带弹幕的小窗播放器打开。
 */
export function BilibiliView({ isDesktop, notify }: { isDesktop: boolean; notify: Notify }) {
  const route = useRoute();
  const stageRef = useRef<HTMLDivElement>(null);
  const addressRef = useRef<HTMLInputElement>(null);
  const initialUrlRef = useRef<string | undefined>(route.url || undefined);
  const [browser, setBrowser] = useState<BilibiliBrowserState>({
    url: "",
    title: "",
    loading: false,
    login: null,
    risk: false,
  });
  const [address, setAddress] = useState(BILIBILI_HOME);
  const [error, setError] = useState<string | null>(null);
  const login = useMemo(() => parseBilibiliLogin(browser.login), [browser.login]);

  useEffect(() => {
    let cancelled = false;
    let offState: (() => void) | undefined;
    let offLogin: (() => void) | undefined;

    void api
      .onBilibiliState((next) => {
        if (cancelled) return;
        setBrowser(next);
        if (next.url) {
          setAddress((current) =>
            document.activeElement === addressRef.current ? current : next.url,
          );
        }
      })
      .then((off) => {
        if (cancelled) off();
        else offState = off;
      })
      .catch(() => {});
    void api
      .onBilibiliLogin((raw) => {
        if (!cancelled) setBrowser((previous) => ({ ...previous, login: raw }));
      })
      .then((off) => {
        if (cancelled) off();
        else offLogin = off;
      })
      .catch(() => {});
    void api
      .bilibiliState()
      .then((next) => {
        if (cancelled) return;
        setBrowser(next);
        if (next.url) setAddress(next.url);
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      offState?.();
      offLogin?.();
    };
  }, []);

  useEffect(() => {
    return () => {
      void api.bilibiliHide().catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!isDesktop) return;
    const current = stageRef.current;
    if (!current) return;
    const stage = current;
    let frame = 0;
    let disposed = false;
    let syncing = false;
    let queued = false;
    let lastKey = "";

    function sync() {
      if (disposed) return;
      window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(() => {
        frame = 0;
        send();
      });
    }

    function send() {
      if (disposed) return;
      if (syncing) {
        queued = true;
        return;
      }
      const rect = stage.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2) return;
      const bounds = {
        x: Math.round(rect.left),
        y: Math.round(rect.top),
        width: Math.round(rect.width),
        height: Math.round(rect.height),
      };
      const pendingUrl = initialUrlRef.current;
      const key = [bounds.x, bounds.y, bounds.width, bounds.height].join(",");
      if (!pendingUrl && key === lastKey) return;
      lastKey = key;
      initialUrlRef.current = undefined;
      syncing = true;
      void api
        .bilibiliShow({ ...bounds, url: pendingUrl })
        .then(() => {
          if (disposed) return;
          if (pendingUrl) setParams({ url: undefined });
          setError(null);
        })
        .catch((reason) => {
          if (disposed) return;
          if (pendingUrl) initialUrlRef.current = pendingUrl;
          lastKey = "";
          setError(errorText(reason));
        })
        .finally(() => {
          syncing = false;
          if (disposed) return;
          if (queued) {
            queued = false;
            sync();
          }
        });
    }

    sync();
    const observer = new ResizeObserver(sync);
    observer.observe(stage);
    window.addEventListener("resize", sync);
    // 页面滚动、切页入场动画结束都会改变舞台在窗口里的位置而不改变尺寸。
    window.addEventListener("scroll", sync, true);
    const view = stage.closest(".view");
    view?.addEventListener("animationend", sync);
    return () => {
      disposed = true;
      window.cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("resize", sync);
      window.removeEventListener("scroll", sync, true);
      view?.removeEventListener("animationend", sync);
    };
  }, [isDesktop]);

  useEffect(() => {
    if (!isDesktop) return;
    const timer = window.setInterval(() => {
      void api.bilibiliRefreshLogin().catch(() => {});
    }, 12_000);
    return () => window.clearInterval(timer);
  }, [isDesktop]);

  function go(input: string) {
    const target = normalizeBilibiliInput(input);
    setAddress(target);
    setError(null);
    if (!isDesktop) {
      setBrowser((previous) => ({ ...previous, url: target, loading: false, risk: false }));
      return;
    }
    void api.bilibiliNavigate(target).catch((reason) => {
      notify("error", errorText(reason));
      setError(errorText(reason));
    });
  }

  function runBrowserAction(action: () => Promise<void>) {
    if (!isDesktop) return;
    void action().catch((reason) => {
      notify("error", errorText(reason));
    });
  }

  function refreshLogin() {
    if (!isDesktop) return;
    void api.bilibiliRefreshLogin().catch((reason) => {
      notify("error", errorText(reason));
    });
  }

  function retryAfterRisk() {
    setError(null);
    if (!isDesktop) {
      setBrowser((previous) => ({ ...previous, risk: false }));
      return;
    }
    void api.bilibiliReload().catch((reason) => {
      notify("error", errorText(reason));
    });
  }

  function openMiniPlayer() {
    const url = bvidFromUrl(browser.url) ? browser.url : address;
    if (!bvidFromUrl(url)) {
      notify("info", "当前页面不是 B 站视频页。");
      return;
    }
    void api.openBilibiliMini(url, browser.title || undefined).catch((reason) => {
      notify("error", errorText(reason));
    });
  }

  const currentVideo = bvidFromUrl(browser.url || address);

  return (
    <div className="bilibili-page">
      <section className="card panel bilibili-chrome">
        <div className="bilibili-chrome__row">
          <div className="bilibili-nav" role="group" aria-label="页面导航">
            <button
              type="button"
              className="bilibili-iconbtn"
              title="后退"
              aria-label="后退"
              onClick={() => runBrowserAction(api.bilibiliBack)}
            >
              ←
            </button>
            <button
              type="button"
              className="bilibili-iconbtn"
              title="前进"
              aria-label="前进"
              onClick={() => runBrowserAction(api.bilibiliForward)}
            >
              →
            </button>
            <button
              type="button"
              className="bilibili-iconbtn"
              title="刷新页面"
              aria-label="刷新页面"
              onClick={() => runBrowserAction(api.bilibiliReload)}
            >
              ↻
            </button>
          </div>
          <form
            className="bilibili-address"
            onSubmit={(event) => {
              event.preventDefault();
              go(address);
            }}
          >
            <input
              ref={addressRef}
              value={address}
              aria-label="哔哩哔哩地址"
              placeholder="输入 BV 号、网址或关键词"
              onChange={(event) => setAddress(event.target.value)}
              onFocus={() => setAddress(browser.url || address)}
            />
            <button type="submit">前往</button>
          </form>
          <div className="bilibili-account" aria-label="B 站登录状态">
            {login?.isLogin ? (
              <>
                {login.face ? (
                  <img
                    className="bilibili-avatar"
                    src={login.face}
                    alt=""
                    referrerPolicy="no-referrer"
                  />
                ) : (
                  <span className="bilibili-avatar bilibili-avatar--text">
                    {login.uname.slice(0, 1) || "B"}
                  </span>
                )}
                <span
                  className="bilibili-account__name"
                  title={login.mid ? "UID " + login.mid : undefined}
                >
                  {login.uname || "已登录"}
                </span>
              </>
            ) : (
              <>
                <span className="bilibili-avatar bilibili-avatar--guest" aria-hidden="true">
                  B
                </span>
                <span
                  className="bilibili-account__name"
                  title={login?.error ? "登录状态读取失败：" + login.error : undefined}
                >
                  {login ? (login.error ? "读取失败" : "未登录") : "读取登录状态…"}
                </span>
                <button type="button" className="bilibili-linkbtn" onClick={() => go(BILIBILI_LOGIN)}>
                  去登录
                </button>
              </>
            )}
            <button
              type="button"
              className="bilibili-linkbtn"
              disabled={!isDesktop}
              onClick={refreshLogin}
              title="刷新 B 站登录状态"
            >
              刷新状态
            </button>
          </div>
        </div>
        <div className="bilibili-chrome__row bilibili-chrome__row--sub">
          <div className="bilibili-quicklinks">
            <button type="button" onClick={() => go(BILIBILI_HOME)}>
              首页
            </button>
            <button type="button" onClick={() => go(POPULAR_URL)}>
              热门
            </button>
            <button type="button" onClick={() => go(SC2_SPACE_VIDEO)}>
              SC2绝迹投稿
            </button>
          </div>
          <span className="bilibili-page-title">
            {browser.loading ? "加载中…" : browser.title || browser.url || "哔哩哔哩"}
          </span>
          <button
            type="button"
            className="bilibili-mini"
            disabled={!currentVideo}
            onClick={openMiniPlayer}
            title={currentVideo ? "用带弹幕的小窗播放当前视频" : "当前页面不是视频页"}
          >
            小窗播放
          </button>
        </div>
        {browser.risk && (
          <div className="bilibili-risk" role="alert">
            <span>
              B 站风控拦截了这次访问（412）。登录 B 站账号后再打开通常可恢复，也可以刷新或换搜索页重试。
            </span>
            <div className="bilibili-risk__actions">
              <button type="button" onClick={retryAfterRisk}>
                刷新重试
              </button>
              <button type="button" onClick={() => go(BILIBILI_LOGIN)}>
                去登录
              </button>
              <button type="button" onClick={() => go(SC2_SEARCH_URL)}>
                搜索 SC2绝迹
              </button>
              <button type="button" onClick={() => go(BILIBILI_HOME)}>
                打开首页
              </button>
            </div>
          </div>
        )}
      </section>

      <section className="bilibili-stage" ref={stageRef} aria-label="哔哩哔哩内嵌浏览器">
        {error ? (
          <div className="bilibili-placeholder" role="alert">
            <strong>内嵌浏览器打开失败</strong>
            <span>{error}</span>
          </div>
        ) : !isDesktop ? (
          <div className="bilibili-placeholder">
            <strong>哔哩哔哩内嵌浏览器</strong>
            <span>演示模式不加载真实网页；桌面版会在这里显示 B 站页面，并保留登录状态。</span>
            <span>当前地址：{browser.url || BILIBILI_HOME}</span>
          </div>
        ) : null}
      </section>
    </div>
  );
}
