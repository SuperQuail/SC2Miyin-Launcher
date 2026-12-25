---
type: fix
scope: release
packages:
  rust@miyin-launcher: patch
---

修复 `miyin-core` 开发依赖固定版本在预发布时无法匹配新版本号的问题，改为仅使用路径依赖。
