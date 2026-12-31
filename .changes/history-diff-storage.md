---
type: feat
scope: library
packages:
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

版本历史改为相对当前版本的差异存储：只保存被改动或删除的旧文件（按 SHA-256 去重）与待移除路径，未变化的文件不保存也不复制；切换时由当前版本目录加差异清单还原，旧的全量历史目录仍可读取与切换。
