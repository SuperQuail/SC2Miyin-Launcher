// 演示后端：自动更新与网络设置。
import { subscribeDemoProgress } from "./progress";
import type { LauncherApi } from "../types";
import { repository, version as current } from "../../../package.json";

import { delay } from "./fixtures";

export const updateDemo = {
  appVersion: () => delay(current),
  networkSettings: () =>
    delay({
      proxy_mode: "auto" as const,
      proxy_url: null,
      use_mirrors: true,
      receive_prerelease_updates: false,
    }),
  setNetworkSettings: () => delay(undefined),
  detectedProxy: () => delay({ url: "http://127.0.0.1:7897", source: "Windows 系统代理" }),
  // 演示模式假装有一个新版本，这样整块更新面板（版本卡 / 进度条 / 按钮）都能看到
  checkUpdate: () =>
    delay({
      current,
      latest: {
        version: "2.0.1a1",
        tag: "v2.0.1a1",
        published_at: new Date().toISOString(),
        html_url: repository + "/releases",
        notes: [
          "## 本次更新内容",
          "",
          "### 自动更新",
          "",
          "设置页新增「更新」面板，**无需前往 Releases 页面查找安装包**：",
          "",
          "- 检查 → 下载（带进度条）→ 安装并重启",
          "- 下载后校验 SHA-256，校验不通过时重新下载",
          "- 内嵌终端逐行记录执行步骤",
          "",
          "### 国内可用性",
          "",
          "| 场景 | 处理 |",
          "| --- | --- |",
          "| 直连缓慢 | 展开「直连 + 6 个镜像」并发测速，采用最先完成的连接 |",
          "| 代理被限流 | 自动改用直连重试（额度按出口 IP 计算） |",
          "| 无法判定 | 保持现状，由用户手动安装 |",
          "",
          "### 一行命令验证",
          "",
          "```bash",
          "cargo run -p miyin-core --example check-update",
          "```",
          "",
          "> 更新仅替换程序本体，data/ 中的战役与补丁保持原样。",
          "",
          "详见 [包格式规范](" + repository + "/blob/HEAD/docs/package-format.md)。",
          "（演示数据，实际运行时此处显示 Release 正文。）",
        ].join("\n"),
        prerelease: true,
        assets: [],
      },
      available: true,
      via: "直连（代理被限流）",
      error: null,
    }),
  downloadUpdate: (version) =>
    delay({
      version,
      archive: "C:\\demo\\data\\updates\\" + version + "\\package.zip",
      root: "C:\\demo\\data\\updates\\" + version,
      executable: "C:\\demo\\data\\updates\\" + version + "\\miyin-launcher.exe",
      extras: [],
      url: "https://gh.ddlc.top/https://github.com/...",
      bytes: 6_061_384,
    }),
  applyUpdate: () => delay(undefined),
  // 演示模式不打开系统浏览器，避免离开当前页面。
  latestSc2Video: () => delay(null),
  openUrl: () => delay(undefined),
  // 演示模式：订阅模拟进度事件，让启用 / 补丁进度条也能动起来。
  onImportProgress: async (handler) => subscribeDemoProgress(handler),
  onUpdateProgress: async (handler) => {
    // 演示模式假装在下一次东西，让进度条也动起来
    let done = 0;
    const total = 6_061_384;
    const timer = setInterval(() => {
      done = Math.min(done + 900_000, total);
      handler({
        done,
        total,
        percent: (done / total) * 100,
      });
      if (done >= total) clearInterval(timer);
    }, 260);
    return () => clearInterval(timer);
  },
  onUpdateLog: async (handler) => {
    // 演示模式把一次真实的检查过程回放一遍，好让前端看到终端的实际样子
    const lines = [
      "开始检查更新（当前版本 " + current + "）",
      "网络：http://127.0.0.1:7897（Windows 系统代理）",
      "查询 GitHub Releases…",
      "代理被限流：HTTP 403 API rate limit exceeded（剩余额度 0）",
      "改用直连重试…",
      "直连成功",
      "读取到 3 个发行版本（含预发行）",
      "发现新版本 2.0.1a1（预发行，演示数据）",
      "可下载：SC2Miyin-Launcher-2.0.1a1-win64.zip（5.78 MB）",
    ];
    const timers = lines.map((line, index) =>
      setTimeout(() => handler(line), 260 * (index + 1)),
    );
    return () => timers.forEach(clearTimeout);
  },
} satisfies Partial<LauncherApi>;
