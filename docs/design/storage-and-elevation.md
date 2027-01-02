# 数据落盘与按需提权

> 本文描述启动器的落盘位置、启动顺序与提权边界。数据根布局见 AGENTS.md §14.1。

## 1. 落盘位置

- WebView2 profile：Tauri 默认 `%LOCALAPPDATA%\<identifier>\EBWebView`，不迁移 ——
  UI 因此始终能以普通权限启动。
- `config.json` / `network.json`：`%APPDATA%\net.miyin.launcher\`（`app_config_dir()`）。
- 临时文件：数据根 `temp/` 是**唯一**临时目录，启动时清空；启动流程把它设进 `MIYIN_TEMP`，
  战役包解压等 core 操作都走它。CLI / 测试没有该变量时才用 `%TEMP%`。
  创建与清理前会检查 `temp/` 及固定子目录 `updates/`、`tools/`、`webview2/`。
  如有链接或重解析点，会停止相应操作以保护链接目标。自定义数据根也适用此检查。
- 下载物：更新包、工具安装包、WebView2 安装器分别放在 `temp/` 下的子目录；
  工具进 `tools/`，日志进 `logs/`。
- 数据根：`<游戏安装目录的父目录>/miyin_launcher_data/`（AGENTS.md §14.1）。
  macOS 默认 `~/Documents/Miyin Launcher/`，不可写时退到
  `~/Library/Application Support/Miyin Launcher/`。
- 旧库与 `.partial` 同时包含索引或存档时，按实际内容判断恢复来源。顶层工具、日志、临时目录
  和空的普通存档锁文件不参与比较。双方各有独有内容或同一文件内容不同时，保留两份原件，
  桌面端显示冲突并在清理前停止启动。应先备份两份目录，核对内容，保留选定的完整库后重试。
- 旧版启动器旁的 `data/` 如果是指向独立完整库的目录链接，只在同卷移动链接本身。
  相对链接还需保持父目录不变。链接目标与迁移路径重叠，或从共同祖先到目标还要经过其他链接时，
  启动器会停止迁移。请先核对链接目标和中转目录，
  确认两份数据均已备份后，再将启动器放到数据根同卷或整理旧目录。
- 首次找不到游戏目录时：原生 rfd 选择 `StarCraft II.exe` 所在目录（配置动作，不是提权）；
  用户取消则提示后退出。

## 2. 启动顺序（普通权限）

1. 装 crash hook。
2. `worker::run_if_requested()`：若是 `--privileged-worker` 模式，跑助手后返回（不加载 Tauri）。
3. 单实例锁：命名内核对象 `Local\net.miyin.launcher.single`（`CreateMutexW` / `CreateEventW`）。
   已被占用 → 尝试聚焦已有窗口，失败则原生提示后退出。与数据根是否可写无关。
4. 解析安装：`%APPDATA%` 旧 config → 注册表（macOS 走目录扫描）→ rfd 选目录。
5. 数据根 = `library::data_root(&installation.root)`，库迁移沿用 `resolve_data_root`；
   建立 `DataPaths`（root / temp / updates / tool_downloads / webview2_download / tools / logs）
   并清空 `temp/`；设置 `MIYIN_TEMP`。
6. 数据根不可写**不拦启动、不提权**：bootstrap 照常跑，写操作失败时按 §3 现场提权。
7. 窗口按 `tauri.conf.json` 的普通配置创建。
8. setup 里起 bootstrap 线程，并保持 `tame_webview` 的 WebView2 调教。

## 3. 按需提权（Windows）

UI 始终以普通权限运行，**启动时不弹 UAC**。写操作返回 `[PERMISSION]` 时：

1. UI 调 `request_privileged_worker()`：助手未启动则用 `ShellExecuteEx(runas)` 启动，
   UAC 只弹一次，助手驻留复用；
2. 调 `privileged_op(op, args)` 把该操作交给助手执行；UI 状态不丢、不重启；
3. 用户拒绝 UAC：操作失败，UI 提示「需要管理员权限」，可再次提权或保持现状，
   其余功能继续可用。

助手只代理**写游戏目录 / 库根**的操作：activate、deactivate_all、disable_deploy_conflicts、clear_maps_and_mods、import_package、
update_variant、update_variant_from_package、delete_variant、manage_variant_version、
import_patch、bind_patch、unbind_patch、configure_patch、update_patch、delete_patch、
apply_incremental_patch、rollback_incremental_patch、delete_incremental_patch_backup、
mods（import / edit / remove / set_enabled / sync）、merge_apply。
**存档、导出、config / network 写**仍在 UI 进程内完成；游戏与编辑器始终由 UI（普通权限）启动。

macOS 没有 UAC 对应物，也不启动提权助手（`get_platform_capabilities().privileged_worker = false`）；
权限被拒时界面显示文件权限指引。

## 4. 权限错误约定

- `miyin_core::error::Error` 的权限错误 Display 以 `[PERMISSION] ` 开头，
  `is_permission_denied()` 供后端判断；Tauri 命令错误字符串保留该前缀。
- 前端只按前缀识别，不匹配 `os error 5` 一类文本。

## 5. 单实例

- 命名内核对象锁；不写文件、不依赖数据根权限。
- 第二个实例：聚焦已有「弥音启动器」窗口（`FindWindowW`），找不到则提示后退出。
- macOS 用 `flock` 锁文件，语义相同（见 docs/macos-port.md）。
