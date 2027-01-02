# 启动器内浏览器（哔哩哔哩页与弹幕小窗）

> 相关：`ui/src/react/views/bilibili/`、`ui/src/react/lib/bilibili.ts`、
> `ui/src/player/`、`src-tauri/src/commands/browser.rs`、`src-tauri/capabilities/browser.json`。

## 1. 目标

- 启动器内提供「哔哩哔哩」页：直接打开 B 站网页，显示当前 B 站登录状态。
- B 站登录态随启动器保存，重启后仍有效（使用应用默认 WebView 数据目录里的 Cookie）。
- 绝迹投稿视频与战役库实况不再跳到系统浏览器：进入内嵌浏览器播放；
  视频还可以放进带弹幕的小窗播放器，小窗支持置顶与窗口化全屏。

## 2. 页面与内嵌 WebView

- 顶栏标签页新增「哔哩哔哩」（`?view=bilibili`，可带 `url` 参数作为初始地址）。
- `BilibiliView` 渲染浏览器工具栏（后退 / 前进 / 刷新 / 地址栏 / 登录状态 / 小窗播放 / 快捷入口），
  下方留出舞台占位；`BilibiliView` 把舞台的 `getBoundingClientRect()` 传给后端，
  后端在主窗口 `main` 上用 `window.add_child(WebviewBuilder…)` 挂子 WebView，并按主窗口缩放系数
  换算成物理像素后同步位置与大小。页面滚动、切页入场动画结束以及舞台尺寸变化都会重新同步，
  同步请求按最新矩形串行发送，避免高 DPI 下子 WebView 缩小、偏移或停在旧位置。
- 离开页面时调用 `bilibili_hide` 隐藏子 WebView，不销毁页面：返回时保留已打开的页面与登录态。
- 地址栏输入支持完整网址、`BV…`、`av…`、域名（补 `https://`）与普通关键词（B 站搜索）。
- 子 WebView 只允许 `http` / `https` 导航；`target=_blank` / `window.open` 的新窗口链接同样在当前内嵌 WebView 内跳转，不打开系统浏览器。
- 远程页面不获得任何 Tauri 命令权限：capabilities 只给 `main` 和 `bilibili-player`，
  且远程来源不匹配本地执行上下文。

## 3. B 站登录态

- 子 WebView 不指定自定义 `data_directory`，由 Tauri 落到应用的持久用户数据目录；
  Cookie 跨启动保留，所以登录一次后重启仍为登录状态。
- 头像图片以 `referrerpolicy="no-referrer"` 加载：B 站头像图床会拒绝
  `http://tauri.localhost/` 来源的 Referer（返回 403），不带 Referer 时正常返回图片。
- 页面加载完成（`PageLoadEvent::Finished`）时后端执行探针脚本：
  在 B 站页面内 `fetch('/x/web-interface/nav', { credentials: 'include' })`，
  把 `{isLogin, uname, mid, face, error}` 编码进 `document.title` 的 `MIYIN_NAV:` 前缀。
- 后端 `on_document_title_changed` 识别该前缀，更新快照并通过 `bilibili://login` 事件发给主界面；
  其它标题变化通过 `bilibili://state` 更新地址 / 标题 / 加载状态。
  该通道避开远程页面的 IPC 权限，也不依赖 WebView2 专用 COM 接口。
- 前端每 12 秒及点击「刷新状态」时调用 `bilibili_refresh_login` 重新探测；
  未登录时显示「未登录」与「去登录」入口（跳转 `passport.bilibili.com/login`）。

### 3.1 412 风控处理

- 子 WebView 与小窗使用标准桌面 Chrome User-Agent，并关闭 `navigator.webdriver` 标记、
  补齐 `window.chrome` 等常见浏览器环境标记，避免被 B 站当成自动化/不完整浏览器。
- **绕过系统代理直连**：WebView2 的 `additionalBrowserArgs` 加上 `--no-proxy-server`
  （并关闭自动化受控标记）。系统代理（如 Clash `127.0.0.1:7897`）的出口 IP 很容易被 B 站判定为
  风控并直接返回 412；直连时未登录也能正常打开视频页与空间页。
- 子 WebView 一律先在首页加载完成预热 Cookie（`buvid3` / `b_nut` 等），再跳转目标地址；
  首次从资料卡或投稿入口直接打开视频 / 空间页时不会以空 Cookie 直撞风控。
- 页面加载完成后检查正文是否命中「错误号 412 / security control policy」：
  命中后自动回首页刷新 Cookie 再打开目标页（最多两次），仍被拦截时工具栏显示提示条，
  提供「刷新重试」「去登录」「搜索 SC2绝迹」「打开首页」四个恢复入口。
- 未登录状态最容易触发空间页 / 视频页 412；登录后 Cookie 持久化，可明显降低触发概率。

## 4. 视频入口与弹幕小窗

- `lib/bilibili.ts`：`normalizeBilibiliInput`、`bvidFromUrl`、`openBilibiliPage`。
- 战役页「SC2绝迹最新视频」与战役库资料卡的「观看实况」调用 `openBilibiliPage(url)`，
  路由到哔哩哔哩页并打开对应视频；资料卡与绝迹入口另提供「小窗播放」按钮。
- 小窗由 `bilibili_open_mini` 创建独立无边框 Tauri 窗口 `bilibili-player`，外壳是本地
  `player.html`（Vite 多入口 `ui/src/player/main.tsx`）：舞台区域通过 `player_video_show`
  挂子 WebView `miyin-player-web`，直接加载完整视频页 `https://www.bilibili.com/video/BV…`。
- 子 WebView 的注入脚本在页面加载后自动点击 B 站播放器的「网页全屏」按钮（`.bpx-player-ctrl-web`，
  页面 body 进入 `webscreen-fix`），让完整播放器铺满小窗，保留完整清晰度切换菜单、弹幕、字幕等控件。
  > 不再使用 `player.bilibili.com/player.html` 内嵌 iframe：该嵌入播放器会强制 360P、隐藏清晰度按钮，
  > 切换分辨率无效；完整视频页（登录后）可切 1080P / 720P / 480P 等。
- 小窗顶栏可拖动，按钮提供：置顶切换（默认置顶，`setAlwaysOnTop`）、窗口化全屏（无边框最大化 / 还原）、
  最小化、关闭；右下角留出拖拽角调整大小。再次打开小窗时复用现有窗口并通过 `player://load` 更新视频。
- 打开小窗或切换小窗视频时，先执行 `document.querySelectorAll('video').forEach(v => v.pause())`
  暂停内嵌浏览器里的视频，避免两处同时出声。
- 小窗默认 720×450、最小 640×400：保证 B 站播放器在网页全屏下仍显示清晰度等控制条
  （实测播放器内容宽度小于约 600px 时 B 站会隐藏清晰度按钮）。

## 5. 接口表（后端命令 / 前端桥）

| 命令 | 作用 |
| --- | --- |
| `bilibili_show` | 创建或显示子 WebView，同步矩形，可选导航地址 |
| `bilibili_hide` | 隐藏子 WebView |
| `bilibili_navigate` / `bilibili_back` / `bilibili_forward` / `bilibili_reload` | 页面导航 |
| `bilibili_refresh_login` | 主动探测一次登录状态 |
| `bilibili_state` | 返回当前地址、标题、加载状态与登录信息原始编码 |
| `bilibili_open_mini` | 创建或唤起弹幕小窗，并推送视频地址 |

前端通过 `onBilibiliState` / `onBilibiliLogin` 订阅 `bilibili://state` / `bilibili://login`；
演示后端 `api/demo/bilibili.ts` 返回固定的演示登录态，页面用占位层说明。

## 6. 验收

1. 进入哔哩哔哩页，在子 WebView 内登录 B 站后，工具栏显示头像与用户名。
2. 重启启动器后再次进入哔哩哔哩页，仍显示已登录。
3. 点击「SC2绝迹最新视频」或资料卡「观看实况」，不跳系统浏览器，而是进入哔哩哔哩页播放。
4. 点击「小窗播放」，打开带弹幕的无边框小窗；置顶可切换，窗口化全屏可还原，关闭后再开可换视频。
5. 离开哔哩哔哩页后子 WebView 隐藏，不遮挡其它页面的控件。
