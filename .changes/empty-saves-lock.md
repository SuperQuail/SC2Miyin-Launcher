---
type: fix
scope: library
packages:
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

修复 Windows 上首次导入战役前，启动器因空的存档锁文件误判默认数据目录为迁移残留，导致每次重启都生成 `.incomplete` 目录的问题。
