import { useEffect, useRef, useState } from "react";

import "./splash.css";

/** 开屏动画：首次加载时全屏播放，点击或按 Esc 可跳过。 */
const FADE_MS = 350;

export function SplashScreen() {
  const [visible, setVisible] = useState(true);
  const [leaving, setLeaving] = useState(false);
  const video = useRef<HTMLVideoElement>(null);

  const skip = () => setLeaving(true);

  useEffect(() => {
    if (!visible) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setLeaving(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible]);

  useEffect(() => {
    if (!leaving) return;
    const timer = window.setTimeout(() => setVisible(false), FADE_MS);
    return () => window.clearTimeout(timer);
  }, [leaving]);

  useEffect(() => {
    const element = video.current;
    if (!element) return;
    void element.play().catch(() => {
      // 自动播放带声音被拦截时改为静音播放，保证动画正常开始。
      element.muted = true;
      void element.play().catch(() => undefined);
    });
  }, []);

  if (!visible) return null;

  return (
    <div
      className={"splash" + (leaving ? " splash--leaving" : "")}
      role="button"
      tabIndex={0}
      aria-label="跳过开屏动画"
      title="点击跳过"
      onClick={skip}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          skip();
        }
      }}
    >
      <video
        className="splash__video"
        ref={video}
        src="/开屏动画.mp4"
        autoPlay
        playsInline
        preload="auto"
        onEnded={skip}
        onError={skip}
      />
    </div>
  );
}
