---
type: fix
scope: deploy
packages:
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---
启用 Mod 前快速检查部署目标冲突：冲突来自启动器托管的 Mod 时只提示停用冲突的 Mod（保留 Mod 内容，可重新启用）；存在未托管文件时提示清空游戏目录的 Maps 与 Mods 文件夹（移入回收站或直接删除）。所有 Mod 共用同一弹窗，不再静默接管导致部分失效。
启用 Mod 与安装补丁新增底部进度条：启用按写入游戏目录的文件数显示 0–99%，补丁导入/增量补丁显示解压与写入进度，完成或失败后短暂收起。
