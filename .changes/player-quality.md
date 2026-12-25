---
type: fix
scope: browser
packages:
  npm@miyin-launcher-ui: patch
  rust@miyin-launcher: patch
---

修复小窗播放切换清晰度无效：小窗改为在子 WebView 中加载完整 B 站视频页并自动进入网页全屏，恢复完整清晰度切换与弹幕；小窗默认尺寸与最小尺寸同步放大，保证清晰度等控制条可见。
