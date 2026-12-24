# macOS（Apple Silicon）

> 目标平台 `aarch64-apple-darwin`。发行形态是未签名的 `.app` 与 `.dmg`。
> 与 Windows 的共用实现一律保留 Windows 路径的语义与文案不变；平台差异集中在
> `#[cfg(target_os = "macos")]` 模块与 `platform.rs` 的分支里。

## 1. 安装布局

```text
/Applications/StarCraft II/
├── .build.info                    # Branch "kr"，Version 5.0.17.98310；最后一段即构建号
├── StarCraft II.app               # CFBundleExecutable "StarCraft II"，x86_64
├── StarCraft II Editor.app        # x86_64
├── Support/SC2Switcher.app        # 版本切换器
├── Versions/Base<build>/SC2.app   # 真正的客户端，x86_64
└── maps/                          # 注意是小写；含 Campaign/{nova,swarm,void,voidprologue}
```

- 暴雪二进制全是 x86_64，Apple Silicon 上依赖 **Rosetta 2**；缺失时启动游戏返回
  `softwareupdate --install-rosetta --agree-to-license` 提示。
- 用户数据根 `~/Library/Application Support/Blizzard/StarCraft II/`：
  `Accounts/<账号>/<地域>/{Banks,Hotkeys,Saves,Campaign}`、`GameLogs/` 等。
  该目录不存在时才退回 `~/Documents/StarCraft II`。
- `/Applications/Battle.net.app` 存在即认为战网可用（`battle_net_executable()`）。

## 2. 平台差异

### 安装发现（`crates/miyin-core/src/sc2/`）

- `macos.rs`：`candidate_roots()` 依次尝试 `/Applications/StarCraft II`、`~/Applications/StarCraft II`，
  并在两级 `Applications` 里扫一层 `*/StarCraft II.app`、`*/SC2.app` 兜底；
  `is_install_root()` 要求 `StarCraft II.app` 与 `.build.info` 同时存在；
  `layout()` 给出 `StarCraft II.app`、`Support/SC2Switcher.app`、`StarCraft II Editor.app` 与用户数据根；
  `bundle_executable()` 从 `Contents/Info.plist` 的 `CFBundleExecutable` 取包内可执行文件，
  读不到则取 `Contents/MacOS/` 下唯一文件。
- 没有注册表发现，`DiscoverySource::Applications`（序列化为 `"applications"`）表示按目录扫到的结果。

### 数据根（`crates/miyin-core/src/library/data_root.rs`）

规则见 AGENTS.md §14.1「macOS」。要点：默认 `~/Documents/Miyin Launcher/`（纯 ASCII 名，路径会传给
7-Zip 与游戏）；「文稿」不可写时退到 `~/Library/Application Support/Miyin Launcher/`；
`/Applications/miyin_launcher_data/` 这类旧根装着用户数据就整个迁入，只剩骨架（`temp/ tools/ logs/`）则删除；
启动器配置仍在 `~/Library/Application Support/net.miyin.launcher/`。

### 进程与窗口（`src-tauri/src/`）

| 能力 | 实现 |
| --- | --- |
| 单实例 | `platform::claim_single_instance` 用 `flock` 锁 `single-instance.lock`（进程退出自动释放），失败则聚焦已有窗口后退出 |
| 崩溃与错误对话框 | `rfd::MessageDialog`（没有 `MessageBoxW`） |
| 资源管理器定位 | `/usr/bin/open -R <path>` |
| 启动游戏 / 编辑器 | `launch.rs`：直接执行包内可执行文件（`current_dir` 为安装根，独立进程组），失败退回 `open -a --args`；入口优先 `Support/SC2Switcher.app`，缺失退 `StarCraft II.app` |
| 提权助手 | 无。`privileged_worker = false`，UI 显示文件权限指引；`worker` 模块只编 Windows |
| WebView2 安装器 | 无对应物（WKWebView 系统自带），`webview2_install` 只编 Windows |
| 7-Zip 文件管理器 | 无。`sevenzip_file_manager = false`，只内嵌 `7zz` 命令行 |
| 原生启动器托管 | 无。`lib.rs` 用 `#[path = "native_panel_unsupported.rs"]` 顶上同名模块，三个 `native_launcher_*` 命令在建窗前返回错误 |

### 内嵌 7-Zip（`src-tauri/src/sevenzip.rs`）

- 资产 `src-tauri/assets/7zip-mac/7zz`（universal，x86_64 + arm64）随二进制内嵌，释放到
  `<数据根>/tools/7zip-2409-mac/`，写出时带执行位；依次退到系统临时目录下的同名目录，再退到本机
  Homebrew / PATH 的 `7zz`、`7z`。来源与 sha256 见 [third-party.md](third-party.md)。
- 七层资产与 Windows 相同（`register_program` 注册控制台版），`probe` 只跑 `<bin> i`，不要求 dll。
- SC2Diff 只发 Windows 构建：`ToolStatus::Unsupported`，文案「该工具只提供 Windows 版本，macOS 上不可用」。

### 战役控制面板（companion）

- 带 companion 的包**可以安装**，内容照常铺盘；面板托管（`SetParent` 收进宿主窗口）只有 Windows 版。
- 便携运行时 `runtime.kind = portable-python` 在 macOS 上被静态预检拒绝（文案「面板运行时不支持 macOS」），
  内容安装不受影响；面板因此不会启动。
- 进程回收用 `libc` 的进程组（`process_group(0)` + `kill(-pgid, SIGKILL)`），对应 Windows 的 Job Object。

### 应用内更新

- `update/check.rs`：`AssetPlatform` / `pick_launcher_asset` / `pick_installable_asset` 是跨平台纯函数，
  Windows 上即可单测 macOS 规则。macOS 只认 `*-macos-arm64.zip`（dmg 不能就地替换 `.app`），
  任何平台都排除名字含 `-cli` 的附件。
- `update/macos.rs` + `update/apply.rs`：`/usr/bin/ditto -x -k` 解 zip（**不用内置 7zz**：
  `.app` 的权限位、符号链接与扩展属性会丢），从 `current_exe` 往上定位所在 `.app`；
  生成 `temp/updates/apply-update.sh` 并以独立进程组执行：等旧进程退出（`kill -0`，最多 60 秒）
  → 旧 `.app` 移到 `staging/previous.app` → `ditto` 换新包 → 失败则挪回并 `open` 回滚
  → `xattr -dr com.apple.quarantine` → 清理暂存 → `open` 重启 → 删除脚本自己。
  脚本与引号转义由纯函数生成（`build_macos_script` / `sh_quote`），在任何平台都有单测。
- `get_platform_capabilities().self_update` 在 Windows 与 macOS 都为 `true`；
  前端按能力表显示「下载 / 安装并重启」，只有能力表不支持时才退回「打开发行页面」。

### 平台能力表（IPC 契约）

`get_platform_capabilities()` 返回 `{ os, privileged_worker, native_launcher, sevenzip_file_manager,
self_update, battle_net }`。`os` 为 `"windows"` / `"macos"` / `"other"`；
macOS 上前三项（`privileged_worker`、`native_launcher`、`sevenzip_file_manager`）为 `false`，
`self_update` 为 `true`。前端只在 `ui/src/api/types/platform.ts` 与 `useCapabilities` 消费它，
不在 `navigator.userAgent` 里自行判断平台。

## 3. 打包与发布

- `src-tauri/tauri.macos.conf.json`：`bundle.targets = ["app", "dmg"]`、`icon = ["icons/icon.icns", "icons/128x128@2x.png"]`、
  `macOS.minimumSystemVersion = "11.0"`；不签名的配置保持默认（不设 `signingIdentity` / `entitlements`）。
  图标由 `scripts/prepare-icons.py` 一并产出 `icon.icns`。
- 本地构建：`pnpm -C ui build` 后 `pnpm -C ui exec tauri build --features custom-protocol --bundles app,dmg`
  （Apple Silicon 宿主机默认即 `aarch64-apple-darwin`）。tauri CLI 只在 `ui/` 的 cwd 下找 `src-tauri`，
  非 Windows 需先 `ln -sfn ../src-tauri ui/src-tauri`（不入库，`.gitignore` 已忽略）。
- CI（`.github/workflows/ci.yml`）：核心测试矩阵为 `[ubuntu-latest, windows-latest]`；
  桌面端矩阵仅保留 `windows-latest`，macOS 不再随 PR 自动构建。自动发布同样只出 Windows 包。
- 手动 CI 构建（仅特定版本执行）：在 GitHub Actions 手动触发「macOS 手动构建」（`.github/workflows/macos-build.yml`），
  填写目标 Release 标签（如 `v1.0.2-alpha.7`）并选择是否直接上传。工作流 checkout 该标签，在 `macos-15` 上依次校验三处版本号、
  检查内置 `7zz`、安装前端依赖、执行 `tauri build --features custom-protocol --bundles app,dmg` 与
  `cargo build --release -p miyin-cli`，生成以下文件并上传 artifact `macos-assets`：
  - `SC2Miyin-Launcher-<版本>-macos-arm64.zip`（应用内更新只认这个文件名，`ditto` 保留权限与符号链接）
  - `SC2Miyin-Launcher-<版本>-macos-arm64.dmg`
  - `miyin-cli-<版本>-macos-arm64.zip`
  勾选上传时，工作流校验标签与版本号一致后用 `gh release upload` 附到该 Release，并合并更新 `checksums.txt`。
  自动发布流程不要求每个预发布版本都提供 macOS 资产。

## 4. 验证

自动化覆盖（Linux / Windows）：

- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、
  `cargo test --workspace` 在 Windows 跑；核心库另在 Ubuntu 跑一遍。
- 资产挑选规则（`update::check`）在任意平台跑；替换脚本的生成在任何平台跑。

以下行为需在 Apple Silicon 真机上确认：手动触发「macOS 手动构建」并抽检产物（含 arm64 校验与
`update::apply::macos_tests` 中 `ditto` 解包与替换流程）；未签名 `.app` 首次打开被 Gatekeeper 拦截
（需右键 → 打开或 `xattr -cr`）、dmg 打包依赖 `hdiutil` 与 AppleScript、LaunchServices 传地图参数
与直接执行包内可执行文件的行为一致、单实例锁在多用户会话下的互斥。

## 5. 已知限制

- **不签名、不公证**：首次启动需要用户放行；更新替换 `.app` 后也可能再被拦截一次。
- 区分大小写（case-sensitive）的 APFS 卷：core 写 `Maps/…`，而游戏目录中的目录名是小写 `maps/`，
  这类卷上会造出第二个目录，不受支持。
- 提权助手、7-Zip 图形文件管理器、原生启动器托管、WebView2 安装器都为 Windows 专属，
  前端按能力表隐藏入口。
- companion 面板在 macOS 不可用（便携运行时被拒），带面板的包仍可安装并正常铺盘。
- 星际枢纽（scnexus）在 macOS 上的存储路径未核实；读不到即该入口为空，不影响其它功能。
- SC2Diff 只发 Windows 构建，macOS 上该工具标记为不支持。
