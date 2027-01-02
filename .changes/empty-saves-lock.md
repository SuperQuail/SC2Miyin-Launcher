---
type: fix
scope: library
packages:
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

修复 Windows 上首次导入战役前，空存档锁文件导致每次重启都生成 `.incomplete` 目录的问题。迁移时保留已有文件，历史清理只移除空目录，启动清理不再跟随临时目录链接。
