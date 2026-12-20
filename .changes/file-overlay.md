---
type: fix
scope: library
packages:
  npm@miyin-launcher-ui: patch
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

普通补丁按相对路径覆盖展开地图和模组，保留未命中的文件。预览、导出和指令扫描使用相同的合成结果。
