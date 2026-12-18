import { useEffect, useRef, useState } from "react";

import "./splash.css";

/** 开屏动画：首次加载时全屏播放，点击或按 Esc 可跳过。 */
export function SplashScreen() {
  const [visible, setVisible] = useState(true);
  const video = useRef<HTMLVideoElement>(null);

  useEffect(() => {
    if (!visible) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setVisible(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible]);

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

  const skip = () => setVisible(false);

  return (
    <div
      className="splash"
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
