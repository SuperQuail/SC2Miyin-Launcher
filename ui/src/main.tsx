import { createRoot } from "react-dom/client";

import { installWebviewGuards } from "./api/webview";
import { applyInitialCursor } from "./api/customCursor";

import { App } from "./react/app/App";
import { installStartupGuards } from "./react/app/startup";
import { applyInitialStyle } from "./react/state/useStyle";
import { applyInitialLayout } from "./react/state/useLayout";
import { applyInitialTheme } from "./react/state/useTheme";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/tailwind.css";
import "./styles/ripple.css";
import "./react/app/shell.css";
import "./styles/ring-style.css";
import "./styles/hub-layout.css";
import "./styles/hub-cards.css";
import "./styles/hub-pages.css";

// 先装兜底：下面任何一步炸掉（包括 render 里抛），用户看到的都不该是一片白
installStartupGuards();

// 首屏主题要在 render 之前贴上去，否则会先按浅色画一帧
applyInitialTheme(location.search);
// 同上：样式也要在首帧之前贴到 <html> 上
applyInitialStyle(location.search);
// 界面样式（布局）：默认 / 枢纽，同样要在首帧之前贴上去
applyInitialLayout(location.search);
// 自定义鼠标指针：默认开启，在首帧之前把样式表里的 cursor 规则换掉，避免闪一下系统指针
applyInitialCursor();

const container = document.getElementById("app");
if (!container) throw new Error("找不到挂载点 #app");

// index.html 里那段静态占位（「正在启动…」）该让位了 —— 留着会被 React 顶到下面
container.textContent = "";

// 别让它像浏览器：拦掉刷新 / 打印 / 缩放 / 中键 / 拖放导航这些默认行为
installWebviewGuards();

createRoot(container).render(<App />);
