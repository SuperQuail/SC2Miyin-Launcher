---
type: fix
scope: library
packages:
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

恶性BUG修复:多部自制战役同时启用导致无法启动自定义启动器,游玩星际尖塔等自定义启动器mod请尽快更新。修正方式：启用状态改按安装清单判定，非最后启用的自制战役不再被误判为「未启用」——自定义启动器与控制面板不再提示「请先启用该版本」，按键档按实际启用判定，其携带的模组也不会在同步时被误撤。
