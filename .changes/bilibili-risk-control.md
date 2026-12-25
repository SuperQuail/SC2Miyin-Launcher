---
type: fix
scope: browser
packages:
  npm@miyin-launcher-ui: patch
  rust@miyin-launcher: patch
---

缓解启动器内嵌哔哩哔哩页的 412 风控：绕过系统代理直连、使用标准浏览器 UA 与浏览器环境参数、先访问首页预热 Cookie、自动重试并在仍被拦截时提供登录 / 刷新 / 搜索页恢复入口。
