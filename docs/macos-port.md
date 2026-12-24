# macOS（Apple Silicon）移植方案

> 状态：设计文档（2026-12）。本文是 macOS 移植的实现依据、验收清单与任务切分依据。
> 行号以撰写时的仓库为准（`git rev-parse HEAD` 见文末「调研基线」），实现时若行号漂移，以符号名为准。
>
> 约定：
> - **【实测】**：在开发机（macOS 27.3，Apple Silicon，已装 Rosetta 2）上用 `ls` / `plutil` / `file` 核实过。
> - **【未实测】**：推断或依据公开资料，后续任务必须验证；验证结论回写到本文。
> - 标注 **【依赖】** 的方案会新增 crate / 工具，附理由与替代方案（AGENTS.md §3.2）。

---

## 0. 目标、范围与硬约束

| 项 | 结论 |
| --- | --- |
| 目标平台 | `aarch64-apple-darwin`（Apple Silicon）。不保证 x86_64 macOS、不保证 Intel Mac。 |
| 发行形态 | `.app` + `.dmg`（Tauri bundler 生成）。**不签名、不公证**，用户需在「隐私与安全性」里放行（右键 → 打开）。 |
| Windows 零回归 | Windows 代码一律保持 `cfg(windows)`；mac 分支优先写成 **新文件 + `cfg(target_os = "macos")]`**，少改共用行；凡改共用函数，Windows 路径的语义与文案不变。 |
| 上游 PR | Conventional Commits；一个提交只做一件事；新依赖写明理由与替代方案；不提交游戏版权文件与构建产物（`.dmg` / `.app` / `target/` 已被 `.gitignore` 覆盖）。 |
| 明确不做 | 提权助手（macOS 无 UAC 对应物）、7-Zip 文件管理器托管窗口、原生启动器嵌入（`SetParent`）、WebView2 运行时安装。**应用内自更新已做**（§2.5：下载 zip → 退出后换 `.app` → 重启），不作为「不做」项。 |

---

## 1. 本机实测事实（macOS 星际争霸 II 安装布局）

安装根 `/Applications/StarCraft II`【实测】：

```text
/Applications/StarCraft II/
├── .build.info                 # Branch "kr"，Version 5.0.17.98310，Tags 含 "OSX"
├── .product.db  Launcher.db  Errors/  Interfaces/  Mods/  SC2Data/
├── StarCraft II.app            # CFBundleIdentifier net.battle.bootstrapper，CFBundleExecutable "StarCraft II"，x86_64
├── StarCraft II Editor.app     # com.blizzard.starcraft2.editor，CFBundleExecutable "StarCraft II Editor"，x86_64
├── Support/SC2Switcher.app     # com.blizzard.starcraft2switcher
├── Versions/Base98310/SC2.app  # com.blizzard.starcraft2，CFBundleVersion 97671，Contents/MacOS/SC2，x86_64
│   └── Versions/Base97425、Base97563 同构
└── maps/                       # 注意：小写；含 Campaign/{nova,swarm,void,voidprologue,metadata.txt}；无 CustomCampaigns
```

- **所有暴雪二进制都是 x86_64**【实测】→ Apple Silicon 上依赖 **Rosetta 2**。启动器需要检测并在缺失时给出可执行提示（AC-5）。
- 用户目录 `~/Library/Application Support/Blizzard/StarCraft II/`【实测】：
  `Accounts/<账号>/<地域>/{Banks,Campaign,Hotkeys,Saves,Replays,Variables.txt}`、`EditorLogs/`、`GameLogs/`、`UserLogs/`、`Interfaces/`（空）、`ExecuteInfo.txt`、`Variables.txt`。
  **没有**顶层 `Hotkeys/`、`Banks/`；`~/Documents/StarCraft II` 在本机**不存在**。
- `/Applications/Battle.net.app`【实测】：`CFBundleIdentifier net.battle.app`，`CFBundleURLSchemes` 含 `battlenet`、`starcraft`。
- `.build.info` 的 `Version` 最后一段 = `Versions/Base<build>` 目录名 = 最高版本目录【实测】（98310）。

---

## 2. 逐模块：Windows 耦合点 → macOS 方案

每条格式：**耦合点**（文件:行号）→ **方案**（改动文件 / 依赖 / 未实测假设）。

### 2.1 core · `sc2/discovery.rs`（安装发现）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 校验标记 | `crates/miyin-core/src/sc2/discovery.rs:21`（`MARKER = "StarCraft II.exe"`）、`:102` | 根目录无该 exe 即判无效 |
| 目录拼装 | `:132-150`（`build`） | `Support64/SC2Switcher_x64.exe`、`Support64/SC2Editor_x64.exe`、`documents_root = dirs::document_dir()/StarCraft II` |
| 客户端 | `:169`（`client_executable`） | 扫 `Versions/Base<build>/SC2_x64.exe` |
| 注册表 | `:297`（`registry_install_location`，`cfg(windows)`），`:327` 非 Windows 返回 `Ok(None)` | mac 永远发现不到，只能手选 |

**方案**：

- 新文件 `crates/miyin-core/src/sc2/macos.rs`（`#[cfg(target_os = "macos")] mod macos;`），提供：
  - `candidate_roots() -> Vec<PathBuf>`：`/Applications/StarCraft II`、`~/Applications/StarCraft II`【未实测：用户级安装是否存在】；再用 `(/Applications, ~/Applications)` 下 `*/StarCraft II.app`、`*/SC2.app` 两层 glob 兜底【未实测：是否有人把 app 拖到别处】。
  - `bundle_executable(app: &Path) -> Option<PathBuf>`：读 `Contents/Info.plist` 的 `CFBundleExecutable` → `Contents/MacOS/<name>`；读不到时取 `Contents/MacOS/` 下唯一文件。**core 只做路径解析，不解析 plist 语法**：用 `serde plist`？—— **不新增依赖**，用简单文本定位 `<key>CFBundleExecutable</key>` 后的 `<string>`（plist 文件体积小，正则足够；测试用本机真实 plist 的脱敏副本放 `testdata/`）。
  - `rosetta_installed() -> bool`：`/Library/Apple/usr/share/rosetta/rosetta` 存在【未实测：该路径在 macOS 11+ 是否稳定】；替代：`Command::new("arch").args(["-x86_64", "/usr/bin/true"]).status().success()`【未实测】。实现两者取或。
- 改 `discovery.rs`（共用文件，改动最小化）：
  - `MARKER` 校验改为 `validate(root)`：Windows 仍要求 `StarCraft II.exe`；macOS 要求 `StarCraft II.app` 与 `.build.info` 同时存在。实现：`#[cfg(windows)] const MARKER` 保持；`#[cfg(target_os="macos")] fn is_install_root(root)`。
  - `build()`：macOS 分支 `executable = <root>/StarCraft II.app`、`switcher = <root>/Support/SC2Switcher.app`、`editor = <root>/StarCraft II Editor.app`、`documents_root = ~/Library/Application Support/Blizzard/StarCraft II`（存在时），否则退回 `~/Documents/StarCraft II`【未实测：旧版本是否用过 Documents】。
  - `client_executable()`：macOS 扫 `Versions/Base<build>/SC2.app/Contents/MacOS/SC2`。
  - `registry_install_location()`：macOS 分支 `applications_install_location()` = 按 `candidate_roots` 顺序取第一个 `is_install_root` 的路径。
  - `DiscoverySource` 增加 `Applications`（序列化 `"applications"`）。前端联合类型同步（I3）。
- 依赖：无新增。
- 假设【未实测】：
  - 直接执行 `Contents/MacOS/StarCraft II` 而不经过 LaunchServices，游戏能正常定位资源（macOS app 一般靠 `_NSGetExecutablePath` 定 bundle，预期可行）。若不可行，shell 侧退回 `open -a <bundle>`（见 2.7）。
  - 游戏目录里 `maps/` 是小写【实测】；core 写 `Maps/...`，在默认（不区分大小写）APFS 上落同目录；**区分大小写的 APFS 上会造出第二个 `Maps/`** —— 本方案不处理，只在文档声明。

### 2.2 core · `saves/roots.rs`、`saves/*`（存档）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 文档注释与路径约定 | `crates/miyin-core/src/saves/roots.rs:4-5,18` | `Documents/StarCraft II/...` |
| 发现 | `roots.rs:45`（`SavesRoots::discover(documents)`） | 以 `documents` 为参数，**逻辑本身平台无关** |

**方案**：不改逻辑；只改注释为「用户目录（Windows：Documents/StarCraft II；macOS：~/Library/Application Support/Blizzard/StarCraft II）」。mac 上 `Accounts/<账号>/<地域>/Banks` 结构与 Windows 相同【实测】。改动文件：`roots.rs`（注释）、`saves/mod.rs`（若有注释提及 Documents）。依赖：无。假设：无。

### 2.3 core · `hotkeys.rs`（热键）

| 耦合点 | 位置 |
| --- | --- |
| 注释 | `crates/miyin-core/src/hotkeys.rs:49` |
| 根目录扫描 | `:50`（`roots(documents)`）—— 参数化，逻辑平台无关 |

**方案**：同 2.2，只改注释。mac 实测 `Accounts/<id>/Hotkeys/*.SC2Hotkeys`【实测】。依赖：无。

### 2.4 core · `companion/*`（面板 / 自定义启动器）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| Job Object | `crates/miyin-core/src/companion/mod.rs:10`（`#[cfg(windows)] mod windows_process;`）、`windows_process.rs`（整文件） | Windows 用 `KILL_ON_JOB_CLOSE` 收整棵进程树 |
| 非 Windows 启动 | `companion/process.rs:25-64`（`CompanionProcess::start`） | `std::process::Command`，未设进程组 |
| 非 Windows 终止 | `process.rs:113`（`terminate`） | 只 `kill()` 直接子进程，**孙进程泄漏** |
| 端口归属校验 | `companion/port.rs:21`（`ensure_port_owner`） | 非 Windows 直接 `Ok(true)` |
| `requirements.os` | `companion/validation.rs:248-283` | 只认 `windows`/`win`，其它值报「未知 requirements.os」；不匹配报「面板只支持 Windows」 |
| 启动器形态 | `companion/paths.rs:63,83,92` | 只认 `exe|com|bat|cmd` 为路径；拒绝 shell |
| 文档 | `docs/companion-launcher.md:108,160,218` | 「requirements.os 只写 windows」「托管只在 Windows 上有效」 |

**方案（降级形态）**：

1. **进程组回收**：`process.rs` 非 Windows 分支用 `std::os::unix::process::CommandExt::process_group(0)` 建新进程组；`terminate` 用 `libc::kill(-pgid, SIGKILL)`。
   - **【依赖】`libc`**（`[target.'cfg(unix)'.dependencies]`，macOS/Linux）。理由：std 没有 `killpg`；`libc` 已在依赖树里（tauri/reqwest 间接依赖），零新增编译成本。替代：① 每次 `Command::new("/bin/kill").args(["-9", "-<pgid>"])` —— 多一个进程、字符串拼参；② `nix` —— 体积大、API 变动频繁。选 `libc`。
2. **`requirements.os`**：`validation.rs` 增加 `"macos"`（`"darwin"` 作为别名）为合法值；错误文案「面板只支持 Windows」改为「面板只支持 <os 列表>」。`requirements.os` 缺省时沿用现状（不限制）。**`runtime.kind = portable-python`** 在 mac 上：资产是 Windows 构建【未实测：上游包是否提供 mac 运行时】→ 返回「面板运行时不支持 macOS」。
3. **`exe` 式启动器**（`CompanionLauncher.exe`）：mac 上没有可执行文件，shell 在 `companion` 状态里新增 `native_launcher_available: false`（见 2.7），前端据此隐藏三个入口（I3）。
4. `port.rs::ensure_port_owner`：mac 保持 `Ok(true)`（无法核验端口归属，接受风险，写注释）。
5. 文档：`docs/companion-launcher.md` 补一段「macOS 支持范围」——面板模式可用、`.exe` 启动器不可用。
- 改动文件：`companion/process.rs`、`companion/validation.rs`、`companion/paths.rs`（路径判定加 `app`？**不加**，mac 启动器不开放）、`crates/miyin-core/Cargo.toml`、`docs/companion-launcher.md`。
- 假设【未实测】：面板 command 常见形态是 `python script.py` + `url` + `health`，在 mac 上由用户提供 PATH 里的 `python3`，能跑通；WKWebView 加载 `127.0.0.1` 面板无 CSP 阻塞（tauri.conf.json 的 csp 已放行 `127.0.0.1`/`localhost`）。

### 2.5 core · `update/*`（自动更新）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 资产挑选 | `crates/miyin-core/src/update/check.rs:45`（`ReleaseInfo::platform_asset`） | 只认 `*-win64.zip`，否则任意 `.zip` |
| 测试 | `check.rs:469,535` | 断言 win64 优先 |
| 暂存 | `update/apply.rs:37,46,99,108`（`find_payload`） | 只认顶层 `.exe`，排除名含 `cli` |
| 应用 | `apply.rs:142,169`（`apply` / `build_script`） | 写 `apply-update.cmd`，`cmd /c` 启动；batch 里 `copy` 重试 30 次 |
| 系统代理 | `update/net.rs:124,161` | 非 Windows `None`（环境变量代理仍生效，正确） |

**实现（2026-12 定稿：应用内更新已启用，不再只是「检查 + 手动下载」）**：

- `check.rs`：把资产挑选抽成**跨平台纯函数** —— `AssetPlatform`（`Windows` / `MacOs`，`host()` 取当前编译目标）、`pick_launcher_asset()` 与 `pick_installable_asset()`。这样 Windows 上就能单测 macOS 的挑选规则（macOS job 平时只保证编译）。
  - macOS 认 `*-macos-arm64.zip`，其次 `*-macos-arm64.dmg`；Windows 仍是 `*-win64.zip` 优先、任意 `.zip` 兜底。
  - **任何平台都排除名字含 `-cli` 的附件**（a9 事故：CLI 也以 `.zip` 结尾，排在前面时被当成更新包下下来）。
  - `ReleaseInfo::platform_asset()` 只用于展示「可下载什么」；`installable_asset()` 才给下载用 —— macOS 只认 zip（dmg 要先挂载，替换不了 `.app`）。
  - 没有本平台包时的日志与命令提示按平台措辞（`missing_asset_message(AssetPlatform)`），不再一律写「适用于 Windows」。
- `apply.rs` 的 macOS 分支（`#[cfg(target_os = "macos")]`，其余平台照旧走 `.cmd` 那套）：
  - `stage_macos`：下载 zip → `/usr/bin/ditto -x -k` 解到 `temp/updates/staging/unpacked`。**不用内置 7zz**：`.app` 的权限位、符号链接与扩展属性是签名和启动的一部分，7zz 解出来会丢，装上去就是「应用已损坏」。解完由 `find_app_bundle()` 找顶层 `.app`。
  - `apply_macos`：从 `current_exe` 往上找所在 `.app`（`current_app_bundle()`，不在包内运行就报 `UpdateUnsupported`），写 `temp/updates/apply-update.sh` 并用**独立进程组**的 `/bin/sh` 跑它（不吃终端 Ctrl-C）。
  - 脚本由纯函数生成（`build_macos_script` / `sh_quote`，Windows 上也有单测）：等旧进程退出（`kill -0`，最多 60 秒）→ 旧 `.app` 挪到 `staging/previous.app` → `ditto` 换新包 → 换失败就把旧包挪回原位并 `open` 回滚 → `xattr -dr com.apple.quarantine` → 清备份与暂存 → `open` 重启 → `rm -f "$0"`。所有路径按 sh 单引号字面量转义（单引号自身写成 `'\''`）。
- shell：`commands/settings.rs::download_update` 在 Windows 与 macOS 都放行（其它平台仍拒绝），资产取 `installable_asset()`；只有 dmg 时的文案是「该发行版只提供 xxx.dmg，不能应用内安装」；`get_platform_capabilities().self_update` 在 Windows 与 macOS 都为 `true`。
- 前端：`useCapabilities.tsx` 的 `canSelfUpdate()` 因此对 macOS 放行，`UpdatePanel` 照常显示「下载 / 安装并重启」；只有能力表说不行的平台才退回「打开发行页面」手动下载。
- 改动文件：`update/check.rs`、`update/apply.rs`、`src-tauri/src/commands/settings.rs`、`src-tauri/src/commands/platform_caps.rs`、`ui/src/react/state/useCapabilities.tsx`、`ui/src/react/views/settings/UpdatePanel.tsx`。依赖：无（`ditto` / `xattr` / `open` 都是系统自带）。
- 假设【未实测：本机是 Windows】：`ditto -x -k` 对 `ditto -c -k --keepParent` 打的包能原样还原权限位（macOS CI 的 `apply::macos_tests` 覆盖）；不签名的 `.app` 换完之后 Gatekeeper 仍可能拦一次，实测后可考虑在文档里提示「首次需右键 → 打开」。

### 2.6 core · `archive.rs`、`tools/*`（7-Zip / SC2Diff）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 调试资产 | `crates/miyin-core/src/archive.rs:55`（`program()`）、`:427-440`（`bundled_for_tests`，`cfg(all(test, windows))`） | mac 测试里返回 `None` → 依赖 7z 的测试被跳过 |
| 调试 PATH 探测 | `debug_asset` 非 Windows 分支 | 只认 `7z`，不认 `7zz` |
| SC2Diff | `crates/miyin-core/src/tools/mod.rs:46-51,384`、`tools/sc2diff.rs:45,66` | 资产 `sc2diff.exe`，校验 PE 头 |

**方案**：

- `program()`：macOS 下 `MIYIN_7Z` 由 shell 指向内嵌 `7zz`（见 2.8）；`debug_asset` 的 mac 分支按 `7zz`、`7z` 顺序探 PATH（`7z i`）。
- `bundled_for_tests`：增加 `cfg(all(test, target_os = "macos", target_arch = "aarch64"))` 指向 `src-tauri/assets/7zip-mac/7zz`；资产不存在时仍返回 `None`（跳过而不是失败）。
- `tools/mod.rs`：`ToolSpec` 在 mac 上标记 `sc2diff` 不可用（`ToolStatus::Unsupported`，文案「SC2Diff 只提供 Windows 构建」），`looks_like_pe` 不改。
- 改动文件：`archive.rs`、`tools/mod.rs`。依赖：无（`7zz` 是资产不是 crate）。
- 假设【未实测】：`7zz` 支持 `-sccUTF-8`（7-Zip 21+ 支持，`7zz` 24.09 基于同一代码库）；`7zz x` 对加密 rar 行为与 Windows 一致。

### 2.7 shell · `platform.rs`、`lib.rs`、`commands/*`、`worker/*`

| 耦合点 | 位置 | 说明 / mac 编译状态 |
| --- | --- | --- |
| 崩溃对话框 | `src-tauri/src/platform.rs:356-366`（`fatal_dialog`，`MessageBoxW` 无 cfg） | **编译错** |
| `windows` crate 引用 | `platform.rs:357` | **编译错** |
| 单实例锁 | `platform.rs:103` / `:146` | 非 Windows 恒 `true`（多开无拦截） |
| 聚焦已有窗口 | `platform.rs:152` / `:172` | 非 Windows 桩 |
| 已运行提示文案 | `platform.rs:177`（`notify_already_running``） | 提「任务栏」 |
| 资源管理器定位 | `platform.rs:216` / `:264` | 非 Windows 返回「不支持」 |
| 战网 | `platform.rs:465` / `:520`（`battle_net_executable`） | 非 Windows `None` → `launch_game` 报「没有找到暴雪战网客户端」 |
| WebView2 版本 | `platform.rs:428`（`webview2_version`，`cfg(windows)`） | mac 无对应，保持 |
| `window.hwnd()` | `src-tauri/src/lib.rs:480`、`src-tauri/src/native_panel.rs:211` | **编译错** |
| WebView2 安装 | `lib.rs:33,450,457`（`webview2_install::ensure_runtime` / `demo_mode`） | 模块整体 Windows 专属 |
| 提权助手 | `src-tauri/src/worker/mod.rs:11`（`use windows …`） | **编译错**；`:82,98` 非 Windows 已返回「只在 Windows 上有」 |
| 配置目录 | `lib.rs:275,395`（`config_dir` 用 `APPDATA`） | mac 为 `None`，setup 内改用 `app_config_dir`（`:494`） |
| exe 名回退 | `lib.rs:402`（`current_exe` 回退 `"miyin-launcher.exe"`） | mac 无扩展名 |
| 低完整性检测 | `lib.rs:395` 附近调 `is_low_integrity()` | `cfg(windows)`，mac 桩返回 false，OK |
| 启动游戏 | `src-tauri/src/commands/campaign.rs:596`（`launch_game`）、`:659`（`launch_game_with_map`：`Command::new(preferred_launcher).current_dir(root).arg(path)`）、`:369`（`open_map_in_editor`：`Command::new(&installation.editor)`） | mac 上 `preferred_launcher` 是 `.app` **目录**，`Command::new` 会失败 |
| 编辑器文案 | `campaign.rs:369` 附近返回文案「按 Ctrl+F9」 | 前端 `ui/src/api/demo/campaign.ts:659` 同 |
| 星际枢纽托管 | `src-tauri/src/commands/scnexus.rs:173`（`find_storage` 用 `APPDATA`） | mac `None` → 功能空 |
| 面板窗口参数 | `src-tauri/src/commands/companion.rs:684`（`ensure_window` → `additional_browser_args`） | tauri 2.11.6 该方法非 cfg 门控，mac 上无效果，可编译 |
| 自定义启动器三入口 | `src-tauri/src/commands/companion.rs`（`native_launcher_*` 命令）、前端 `ui/src/react/lib/companion.ts:7,17` | 无平台判断 |

**方案**：

- `platform.rs` 拆 `platform/windows.rs`（现 `cfg(windows)` 段原样搬入）、`platform/macos.rs`、`platform/stub.rs`（其它 Unix），`platform.rs` 只留 `pub use`（AGENTS.md §6「平台分支集中到独立模块」）。为控制 diff，**允许**第一步只在 `platform.rs` 内把 `cfg(not(windows))` 改成 `cfg(target_os = "macos")]` 分支 + `#[cfg(not(any(windows, target_os = "macos")))]` 桩；拆文件作为独立 `refactor` 提交。
- `fatal_dialog`：mac 用 `rfd::MessageDialog`（已有依赖）弹出，文案不变。
- `claim_single_instance`：mac 用 `libc::flock` 锁文件（`~/Library/Application Support/net.miyin.launcher/single-instance.lock`，BSD 文件锁，进程退出/崩溃时内核自动释放，句柄 `mem::forget` 保锁；目录解析或开文件失败时**放行启动**并打日志）。不引入 `tauri-plugin-single-instance`：第二实例只需被拒绝启动，无需透传 argv（argv 透传是 Windows 侧已有的独立功能，本次不动）；这样零新依赖，Cargo.lock 无变化。【未实测】多用户同时登录时的锁语义（同一 Home 下会正确互斥）。
- `reveal_in_file_manager`：`/usr/bin/open -R <path>`（`open` 在 macOS 自带【实测】）。
- `battle_net_executable`：`/Applications/Battle.net.app` 存在则返回。
- `notify_already_running`：文案「任务栏」→「Dock」按平台选。
- `lib.rs:480` `hwnd()` 检查：mac 改为 `app.webview_windows().is_empty()` 即「窗口没建出来」；错误文案 L700-705 在 mac 上换成不含 WebView2 / 受限目录 的版本（「窗口未能创建，请查看崩溃日志」）。
- `lib.rs:33` `mod webview2_install;` 与两处调用加 `#[cfg(windows)]`；mac 无需等价物（WKWebView 系统自带）。
- `worker/mod.rs:11`：`use windows …` 移入 `#[cfg(windows)]`；mac 保持 `request_privileged_worker` 返回 Err（文案改「macOS 不需要提权助手，请检查目录权限」）。写游戏目录被拒（`[PERMISSION]`）时前端 PermissionDialog 在 mac 显示「请在「访达 → 显示简介 → 共享与权限」里给当前用户读写权限」（I3），不提供提权按钮。
- `current_exe` 回退名按平台 `miyin-launcher` / `miyin-launcher.exe`。
- `scnexus.rs:173`：mac 读 `~/Library/Application Support/@scnexus/app-main/SCNexusStorage`【未实测：枢纽 mac 版是否存在及路径】；不存在即功能空，前端提示「未检测到星际枢纽」。
- **启动游戏 / 编辑器**（新文件 `src-tauri/src/launch.rs`，`#[tauri::command(async)]`）：
  - `launch_game`：mac 直接执行 `bundle_executable(StarCraft II.app)`，`process_group(0)`，`current_dir(root)`，stdin null、输出丢弃；失败（`ENOENT`/`EACCES`/启动后 3 秒内退出）退回 `open -a "<bundle>"` 并记日志。
  - `launch_game_with_map`：同上，`.arg(map_path)`；若直接执行失败退回 `open -a <bundle> <map>`【未实测：LaunchServices 传文件给 SC2 是否等价于命令行参数】。
  - `open_map_in_editor`：执行 `bundle_executable(StarCraft II Editor.app).arg(path)`；返回文案 mac 用「⌘F9」。
  - 启动前检查 `rosetta_installed()`，缺失则返回错误「需要 Rosetta 2 才能运行星际争霸 II，请在终端执行 `softwareupdate --install-rosetta --agree-to-license`」。
  - 以上全部以 `#[cfg(target_os = "macos")]` 分支挂在现有命令里，Windows 路径不动。
- 依赖：无新增 crate（`flock` 直接 `unsafe extern "C"` 声明，`libc` 不在 shell 新增）。
- 假设【未实测】：直接执行 bundle 二进制可运行；`process_group(0)` 后 LaunchServices 不会把它重新归属别的进程组；Rosetta 检测路径。

### 2.8 shell · `sevenzip.rs`（内嵌 7-Zip）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 内嵌资产 | `src-tauri/src/sevenzip.rs:79-92`（`ASSETS`：`7z.exe`/`7z.dll`/License/readme） | Windows PE |
| 候选目录 | `:122`（数据根 → `LOCALAPPDATA` → temp） | `LOCALAPPDATA` mac 为 None |
| 系统安装 | `:195`（`system_install`：ProgramFiles / PATH `7z.exe`） | mac 常见为 Homebrew `7zz` |
| 探测 | `:250`（`probe` 要求同目录有 `7z.dll`） | `7zz` 是单文件 |

| 第三方声明 | `docs/third-party.md`（7-Zip 24.09 LGPL-2.1+） | 需补 mac 资产来源 |

**方案**：

- 资产：`src-tauri/assets/7zip-mac/7zz`（aarch64，来自 ip7z/7zip 官方 Release `7z2409-mac.tar.xz` 内 `7zz`，**提交前核对 sha256 并写进 `docs/third-party.md`**）+ 同目录 `License.txt`、`readme.txt`（复用现有）。`.gitignore` 已有 `!**/src-tauri/assets/7zip/*.exe`；`7zz` 无扩展名，默认不被忽略，**需确认不会被 `*.exe`/`*` 规则误伤**。【未实测】：下载与哈希。
- `sevenzip.rs`：`ASSETS` 按 `cfg` 切两套；mac 解到 `<数据根>/tools/7zip-2409-mac/7zz`（`+x` 权限：`fs::set_permissions(0o755)`）；候选目录 mac 去掉 `LOCALAPPDATA`，退回 `app_config_dir/tools/`；`system_install` mac 探 `/opt/homebrew/bin/7zz`、`/usr/local/bin/7zz`、PATH 的 `7zz`/`7z`；`probe` mac 不要求 dll，只跑 `<bin> i`。
- `SevenZipStatus` 增加 `file_manager: bool`（Windows `true`，mac `false`；`sevenzip.rs` 内 `file_manager: cfg!(windows)`）。上游 HEAD 已无 `open_sevenzip` 命令，「7-Zip 解压工具」独立窗口本就不存在，无需命令层降级；`get_platform_capabilities.sevenzip_file_manager` 同样按平台返回，前端 I3 据此换文案。
- 改动文件：`sevenzip.rs`、`src-tauri/assets/7zip-mac/*`、`docs/third-party.md`。依赖：无 crate 依赖；新增第三方二进制资产（理由：与 Windows 对等、用户零配置；替代：要求用户 `brew install sevenzip` 并在 UI 引导 —— 对非开发者不友好，不选）。

### 2.9 shell · `native_panel.rs`（原生启动器嵌入）

| 耦合点 | 位置 |
| --- | --- |
| `window.hwnd()` | `src-tauri/src/native_panel.rs:211`（**编译错**） |
| 进程树终止 | `:307`（`kill_tree` 调 `taskkill /PID /T /F`） |
| 嵌入 | `:329`（`embed`：`SetParent`、`SetWindowRgn`、`WRY_WEBVIEW` 裁剪） |
| 非 Windows 桩 | `:437-631`（`first_top_window` 等全空实现） |
| 命令 | `native_launcher_open :94` / `native_launcher_spawn :108` / `native_launcher_stop :137` |

**方案**：整个 Windows 实现只在 Windows 参与编译 —— `lib.rs` 里 `#[cfg(windows)] mod native_panel;`，非 Windows 用 `#[path = "native_panel_unsupported.rs"] mod native_panel;` 顶上同名占位模块：三个命令在建窗前直接返回 Err「控制面板窗口只支持 Windows：macOS 版请直接打开战役自带的启动器」。这样上游的 `native_panel.rs`（Win32 嵌入、`hwnd()`、`taskkill`）一个字节都不用改，以后合并也不会冲突。`lib.rs` 里判断窗口是否建出来的 `window.hwnd()` 检查加 `#[cfg(windows)]`，mac 用 `webview_windows().is_empty()`。前端 I3 隐藏三入口（以 `canHostNativeLauncher` 为准）。前端 I3 隐藏三入口（以 `native_launcher_available=false` 为准）。改动文件：`native_panel.rs`、`commands/companion.rs`（状态字段）。依赖：无。

### 2.10 shell · bundle / icons

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 打包目标 | `src-tauri/tauri.conf.json:36`（`"targets": ["nsis"]`） | 无 app/dmg |
| 图标 | `tauri.conf.json:37`（`32x32.png,128x128.png,icon.ico`，**均为 RGB 非 RGBA**） | `tauri-codegen 2.6.3 image.rs:83` `panic!("icon … is not RGBA")`：非 Windows 目标把 `bundle.icon[0]` 的 png 当窗口图标 → `generate_context!` 在 mac 编译失败（`lib.rs:696`） |
| 无 `.icns` | `src-tauri/icons/`（仅 ico + 3 png） | bundler 需要 `icon.icns` |
| 窗口参数 | `tauri.conf.json:24`（`additionalBrowserArgs`，WebView2 专用） | mac 忽略，无害 |
| 图标脚本 | `scripts/prepare-icons.py`（Pillow，只出 png/ico） | 不出 icns |
| tauri-cli | 未安装（无 `cargo-tauri`、ui 无 `@tauri-apps/cli`） | `.app/.dmg` 必须经 `tauri build` |

**方案**：

- 新文件 `src-tauri/tauri.macos.conf.json`（Tauri 平台覆盖文件，`tauri-utils config/parse.rs:54`）：
  ```json
  { "bundle": { "targets": ["app", "dmg"],
                 "icon": ["icons/icon.icns", "icons/128x128@2x.png"],
                 "macOS": { "minimumSystemVersion": "11.0" } } }
  ```
  `128x128@2x.png` 必须是 RGBA（prepare-icons.py 统一以 RGBA 输出，`icon.png`/`128x128@2x.png` 重新生成；Windows 侧 png 变 RGBA 无影响，ico 不动）。不签名：`signingIdentity` 保持 `null`（默认），**不要**设置 `entitlements`。
- `scripts/prepare-icons.py`：增加输出 `src-tauri/icons/icon.icns`（Pillow ≥ 8.3 支持 ICNS 写入，`img.save("icon.icns")`）；源图沿用立绘 `portrait.png`。新增 `scripts/prepare-icons-mac.sh`？——不加，一个脚本足够。
- `ui/package.json` devDependencies 加 **【依赖】`@tauri-apps/cli ^2`**：理由：`tauri build` 是产出 `.app/.dmg` 的唯一途径，pnpm 版是预编译二进制、CI 与本机秒装；替代：`cargo install tauri-cli`（CI 每次编译约 5–10 分钟，不可接受）。`packageManager` 字段已是 pnpm，`pnpm -C ui exec tauri build --bundles app,dmg`。
- Release 构建命令（mac）：`pnpm -C ui build && pnpm -C ui exec tauri build --bundles app,dmg -- --features custom-protocol`【未实测：参数透传写法】。产物 `target/release/bundle/macos/SC2Miyin Launcher.app`、`target/release/bundle/dmg/SC2Miyin Launcher_1.0.1_aarch64.dmg`。
- 本地开发：pnpm **≥ 10**（pnpm 9 读不了 `ui/pnpm-workspace.yaml`，CI 用 pnpm 11）；tauri CLI 只在 `ui/` 的 cwd 下找 `src-tauri`，构建前先 `ln -s ../src-tauri ui/src-tauri`（链接不入库，`.gitignore` 已忽略，CI 在 tauri build 前自动创建；Windows 不需要）。
- 改动文件：`src-tauri/tauri.macos.conf.json`、`src-tauri/icons/*`、`scripts/prepare-icons.py`、`ui/package.json`、`ui/pnpm-lock.yaml`。依赖：`@tauri-apps/cli`（dev）。
- 假设【未实测】：dmg 打包调用 `hdiutil` + AppleScript（本机都有）；CI `macos-latest` runner 上 `tauri build` 无签名可成功；Tauri 对 `tauri.macos.conf.json` 的合并优先级（平台文件覆盖主文件）。

### 2.11 CI / Release

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 核心矩阵 | `.github/workflows/ci.yml:25`（`[ubuntu-latest, windows-latest]`） | 无 mac |
| 7-Zip 安装 | `ci.yml:37-39`（apt p7zip） | mac 需 `brew install sevenzip`（可选） |
| 桌面端 | `ci.yml:75-76`（仅 `windows-latest`） | clippy/test/release 仅 Windows |
| 发布 | `.github/workflows/release.yml:16`（`runs-on: windows-latest`），`:68-70` cargo build，`:77-95` 打 `*-win64.zip` + `miyin-cli-*.zip`，`:110` release-notes，`:119-120` 上传 | 无 mac 产物 |
| PR 标题 | `.github/workflows/pr.yml` | Conventional Commits，不动 |

**实现（2026-12 定稿：发布已改由 QuailEgg 托管，`release.yml` 已删除，不要再加回来）**：

- `ci.yml`：核心矩阵 `[ubuntu-latest, windows-latest, macos-latest]`，macOS 走「安装 7-Zip（macOS）」`brew install sevenzip`（让 core 的 7z 测试真跑而不是跳过）；桌面端矩阵 `[windows-latest, macos-latest]`，Windows 专属步骤（exe 内嵌检查）加 `if: runner.os == 'Windows'`，mac 用 `ln -sfn ../src-tauri ui/src-tauri`（`.gitignore` 已忽略 `/ui/src-tauri`）+ `pnpm -C ui exec tauri build --target aarch64-apple-darwin --features custom-protocol --bundles app` 验证能出 `.app`（只出 app 不出 dmg，CI 里省掉 hdiutil/AppleScript 那段时间）。
- **发布侧**：`.quailegg.toml` 加了第二个 `[[release.build]]`（`name = "macos"`，runner `macos-latest`，timeout 60 分钟），由 `qegg init` 生成 `.github/workflows/qegg-release.yml` 的 `build-macos` job：
  - 先确认随仓库走的 `src-tauri/assets/7zip-mac/7zz` 真能跑（`chmod +x` + `7zz i`）—— 不额外装 brew 的 sevenzip，避免发行流水线挂在一个网络步骤上；
  - `pnpm -C ui build`，然后 `tauri build --target aarch64-apple-darwin --features custom-protocol --bundles app,dmg`，再 `cargo build --release --target aarch64-apple-darwin -p miyin-cli`；
  - 版本号三处一致用 **python3 + bash** 校验（这条跑在 macOS 上，不能写 pwsh）；
  - `ditto -c -k --keepParent` 打 `SC2Miyin-Launcher-<version>-macos-arm64.zip`（启动器内更新认这个包），`.dmg` 直接改名成同名，`miyin-cli-<version>-macos-arm64.zip` 同样用 ditto；
  - 上传 artifact `qegg-assets-macos`；`publish` job 以 `qegg-assets-*` 一并收集，和其它平台资产一起附到 Release。
- 改配置后重跑 `qegg init --force --no-input --no-add-packages` 刷新生成的工作流（`.quailegg.toml` 的 `yaml = """…"""` 是 TOML 多行字符串，里面的反斜杠要写 `\\` —— sed 的 `\(` 直接让配置解析失败，所以版本号改用 `awk`/python3）。
- 假设【未实测】：`tauri build --bundles dmg` 在无签名、headless 的 runner 上能跑完 hdiutil + AppleScript；若失败，先只发 `.app.zip`，dmg 由发布者手工做。

### 2.12 前端（ui）

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 平台判断 | `ui/src/api/webview.ts:13`（`isMac` 仅用于快捷键） | 无后端能力集 |
| 提权对话框 | `ui/src/react/components/PermissionDialog.tsx:7,30`、`ui/src/react/state/usePermission.tsx:11,103,105`、`ui/src/api/types/bridge.ts:150` | 文案「UAC」 |
| 自定义启动器入口 | `ui/src/react/lib/companion.ts:7,17`、`ui/src/react/views/campaigns/VariantEditorView.tsx:41`、`ui/src/react/views/campaigns/CustomCampaignPanel.tsx:222` | 以 `companion.exe` 存在即显示 |
| 编辑器文案 | `ui/src/api/demo/campaign.ts:659`（「Ctrl+F9」） | 演示模式 |
| 更新卡 | `ui/src/react/views/settings/UpdatePanel.tsx`（「下载 / 安装并重启」按钮） | 按 `self_update` 能力裁剪（macOS 已放行，见 §2.5） |
| 7-Zip 入口 | `ui/src/react/views/settings/ToolsPanel.tsx:145`（文案提「Windows 文件关联」；「7-Zip 解压工具」） | mac 无文件管理器 |
| 安装类型 | `ui/src/api/types/install.ts`（`discovery_source` 联合） | 缺 `applications` |
| 存档/热键路径展示 | 存档页、热键页显示 `documents_root` | mac 路径长，仅展示，无需改逻辑 |

**方案**：

- shell 新增命令 `get_platform_capabilities() -> PlatformCapabilities { os: "windows"|"macos"|"other", privileged_worker: bool, native_launcher: bool, sevenzip_file_manager: bool, self_update: bool, battle_net: bool }`（I2 实现，I3 消费）；前端在 `ui/src/api/types/platform.ts` 定义类型并由 `bridge.ts` 暴露，`ui/src/react/state/useCapabilities.tsx` 在外壳挂 Provider 取一次（`null` = 未读到，按可用对待，不让 Windows 入口闪没）；**`ui/src/api/*` 不得 import react**（AGENTS.md §18）。
- `PermissionDialog`：`privileged_worker=false` 时隐藏「再次提权」按钮，正文换为 mac 权限指引。
- `companion.ts`：`launch === "custom-launcher"` 且 `native_launcher=false` 时按「面板 / 无」处理；`VariantEditorView` / `CustomCampaignPanel` 隐藏 `.exe` 启动器入口。
- `UpdatePanel`（设置页更新卡）：`self_update=false` 时隐藏「下载 / 安装并重启」，保留「重新检查」与「打开发行页面」并提示手动下载。**macOS 的 `self_update` 已是 `true`**（§2.5），所以 mac 上照常显示下载与安装按钮；这个兜底只对既不支持也不认的平台生效。
- `ToolsPanel`：平台不支持的第三方工具（如 SC2Diff 只发 Windows 构建）按钮置为「不支持」并展示 `unsupported_reason`（`ToolStatus.supported/unsupported_reason`，t9 已加字段）；`CompanionLauncher` 的原生启动器入口按 `native_launcher` 隐藏。
- `types/install.ts`：`discovery_source: "registry" | "manual" | "applications"`。
- `demo/campaign.ts:659`：文案按 `os` 切 `⌘F9`/`Ctrl+F9`。
- `check-ipc.py` 必须通过（新命令名两边一致）。
- 改动文件：`ui/src/api/platform.ts`（新）、`ui/src/api/bridge.ts`、`ui/src/api/types/bridge.ts`、`ui/src/api/types/install.ts`、`ui/src/react/components/PermissionDialog.tsx`、`ui/src/react/state/usePermission.tsx`、`ui/src/react/lib/companion.ts`、`ui/src/react/views/campaigns/VariantEditorView.tsx`、`ui/src/react/views/campaigns/CustomCampaignPanel.tsx`、`ui/src/react/views/SettingsView.tsx`、`ui/src/react/views/settings/ToolsPanel.tsx`、`ui/src/api/demo/campaign.ts`。依赖：无。
- 假设：无。

### 2.13 core · `library/data_root.rs`（数据根位置）【已实现，2026-12】

**问题**（mac 实测）：沿用 Windows 规则把库挂在游戏同级，结果 `/Applications/` 下出现
`miyin_launcher_data/` 与 `.incomplete`、`.incomplete-1/-2/-3` 四个空壳 —— 用户要求「放在当前登录用户的
文稿里，建一个总文件夹，细分放里面」。

| 耦合点 | 位置 | 说明 |
| --- | --- | --- |
| 默认根 | `crates/miyin-core/src/library/data_root.rs` `default_data_root` / `mac_root_choice` | mac：`~/Documents/Miyin Launcher/`（`MAC_DATA_DIR_NAME`）；「文稿」不可写时退到 `~/Library/Application Support/Miyin Launcher/`，`DataRootPlan::note` 说明 |
| 旧根迁移 | 同上 `resolve_data_root_with` | 游戏同级旧根装着用户数据 → 经 `.partial` 迁入；只剩骨架 → 删除；旧根旁 `.incomplete*` 只剩骨架的清掉 |
| 半份判据 | `has_user_content` | 顶层除 `temp/ tools/ logs/ updates/ webview2/` 外为空 = 没导入过东西，不算半份（修掉每次启动攒 `.incomplete`；Windows 同样受益） |
| 白名单 | `src-tauri/src/worker/ops.rs` `validate_data_root` / `merge_local` | 接受 `default_data_root` 与 `MAC_DATA_DIR_NAME` |
| 文案 | `ui/src/react/views/settings/SettingsView.tsx`、`ui/src/api/types/bridge.ts` | 设置页数据目录说明按 `isMac` 切「文稿/Miyin Launcher」 |
| 配置目录 | 不变 | 仍为 `~/Library/Application Support/net.miyin.launcher/` |

测试：`crates/miyin-core/src/library/tests/data_root.rs`（mac 专属用例在 `#[cfg(target_os = "macos")] mod mac`，
通过 `resolve_data_root_with` 把「文稿」/退路目录指到临时目录，不碰真实 `~/Documents`）。规则说明见 AGENTS.md §14.1「macOS」。

---

## 3. 新增依赖汇总

| 依赖 | 加到 | 理由 | 替代方案（未选原因） |
| --- | --- | --- | --- |
| `libc`（unix target） | `crates/miyin-core` | `killpg` 收进程树；std 无此 API；已在依赖树 | `/bin/kill` 子进程（字符串拼参、多一次 fork）；`nix`（体积、API 稳定性） |
| （不引入 `tauri-plugin-single-instance`） | `src-tauri` | —— | `libc::flock` 锁文件（`platform.rs`，零新依赖；理由见 §2.7） |
| `@tauri-apps/cli`（dev） | `ui` | `tauri build` 产出 app/dmg 的唯一途径；pnpm 版预编译 | `cargo install tauri-cli`（CI 多 5–10 分钟） |
| （`@tauri-apps/api` 降为 `~2.11.0`，非新增） | `ui` | 与 Rust `tauri` crate 2.11.x 对齐：`@tauri-apps/cli` 会强校验 Rust crate 与 npm api 的 minor 一致，2.12.1 的 api 配 2.11.6 的 crate 每次构建都告警。降级是**为 macOS 构建铺路的跨平台 chore**，Windows 构建产物不受影响 | 升 Rust `tauri` crate 到 2.12+（牵动更大，超出本 PR 范围；后续升级应 api 与 crate 同步进行） |
| `src-tauri/assets/7zip-mac/7zz`（资产） | 仓库 | 与 Windows 内嵌 7z.exe 对等；LGPL-2.1+with unRAR restriction，`docs/third-party.md` 登记 | 要求用户 `brew install sevenzip`（非开发者不可行） |

---

## 4. 验收条件

每条可由验证任务用命令或观察核对。`cargo` 命令均在仓库根执行；mac 命令在 Apple Silicon 上执行。

### 编译与测试

- **AC-1** mac 上 `cargo check -p miyin-launcher --tests` 退出码 0（当前 5 个编译错全部消失）。
- **AC-2** mac 上 `cargo clippy --workspace --all-targets --all-features -- -D warnings` 退出码 0。
- **AC-3** mac 上 `cargo test --workspace` 退出码 0；`cargo test -p miyin-core archive::` 在安装了 `brew install sevenzip` 的机器上 **真跑**（输出含 `running N tests` 且 N>0，而不是 `skipped`）。
- **AC-4** `cargo fmt --all -- --check` 退出码 0。
- **AC-5** Windows 上 `cargo clippy --workspace --all-targets --all-features -- -D warnings` 与 `cargo test --workspace` 结果与改动前一致（CI `desktop (Windows)` job 绿）；`git diff --stat` 中 `#[cfg(windows)]` 块内的行改动为 0（允许例外：`platform.rs` 搬移到 `platform/windows.rs` 的 `refactor` 提交，`git diff -M` 显示纯移动）。

### 安装发现与启动

- **AC-6** 在装有 SC2 的 mac 上启动器无需手选即显示安装路径 `/Applications/StarCraft II`、版本 `5.0.17.98310`（或本机实际值）、`discovery_source = "applications"`；用户目录显示 `~/Library/Application Support/Blizzard/StarCraft II`。核对：设置页「游戏启动器」卡片；或 `cargo test -p miyin-core sc2::macos` 通过且新增单测用 `testdata/Info.plist` 样本断言 `bundle_executable`。
- **AC-7** 存档页列出 `Accounts/<账号>/<地域>/Banks` 下的真实 Banks 条目（观察）；热键页列出 `Accounts/<账号>/Hotkeys/*.SC2Hotkeys`（观察）。
- **AC-8** 「启动游戏」在 mac 上拉起 SC2（Dock 出现图标）；编辑器「打开地图」拉起 `StarCraft II Editor.app` 并加载该地图（观察）；返回文案含「⌘F9」。
- **AC-9** 卸载 Rosetta 的机器上（或 `rosetta_installed()` 被测试桩成 false）启动游戏返回错误文案，含 `softwareupdate --install-rosetta`（单测断言字符串）。
- **AC-10** 战役启用（`activate`）后，文件落在 `/Applications/StarCraft II/Maps/Campaign/...`（`ls` 核对与 `maps/Campaign` 是同一目录，`stat -f %i` inode 相同）。

### 进程与面板

- **AC-11** companion 面板启动一个会 `sleep 300` 的 shell 孙进程（测试包 command 用 `sh -c 'sleep 300 & python3 -m http.server'`），点「结束」后 `pgrep -f "sleep 300"` 无结果（进程组被整组回收）。
- **AC-12** `requirements.os = ["macos"]` 的测试 manifest 通过校验；`["windows"]` 在 mac 上报「面板只支持 windows」；`["mac"]` 仍报「未知 requirements.os」。`cargo test -p miyin-core companion::validation` 覆盖。
- **AC-13** mac 上设置页 / 战役页**不出现**「在弥音中打开原生启动器 / 作为独立进程打开 / 结束启动器子进程」三项；直接调用 `native_launcher_open` 命令返回「原生启动器托管只在 Windows 提供」。
- **AC-14** mac 上双开启动器：第二个实例退出，第一个实例窗口被激活（观察 Dock 只有一个running 图标）。

### 7-Zip

- **AC-15** mac 上设置页「诊断 7-Zip」显示 `ok=true`、路径在 `<数据根>/tools/7zip-*-mac/7zz`、`file_manager=false`，且不依赖 Homebrew（`PATH=/usr/bin:/bin` 下重新启动仍 ok）。
- **AC-16** 导入一个 `.7z` 与一个 `.rar`（含中文文件名、无密码与带密码各一）战役包，mac 上成功并列出条目；错误密码返回 `WrongPassword`。
- **AC-17** mac 上不显示「7-Zip 解压工具」入口；`docs/third-party.md` 含 `7zz` 来源 URL 与 sha256。

### 更新

- **AC-18** mac 上 `check_update` 返回最新版本（与 GitHub Releases 一致）且**不**把 `*-win64.zip` 或含 `-cli` 的附件当作可下载资产；`download_update` 下 `*-macos-arm64.zip`，`apply_update` 退出后由脚本换掉 `.app` 并重启；只有 dmg 的发行版给出「请用打开发行页面手动下载」提示。资产挑选的回归测试在**任意平台**都跑（`cargo test -p miyin-core update::check` 用显式平台参数覆盖 macOS 规则），`ditto` 解包与替换脚本的实跑在 macOS（`update::apply::macos_tests`）。
- **AC-19** mac 上不存在 `%APPDATA%` 依赖：`grep -rn "APPDATA\|LOCALAPPDATA" src-tauri/src` 的每一处命中都在 `cfg(windows)` 块内或有 mac 分支（审查核对）。

### 打包与 CI

- **AC-20** mac 上 `pnpm -C ui build && pnpm -C ui exec tauri build --bundles app,dmg -- --features custom-protocol` 成功；`ls target/release/bundle/macos/*.app target/release/bundle/dmg/*.dmg` 存在；`file target/release/bundle/macos/*.app/Contents/MacOS/*` 显示 `Mach-O 64-bit executable arm64`。
- **AC-21** `codesign -dv target/release/bundle/macos/*.app` 输出 `code object is not signed at all`（确认未签名）；`plutil -p .../Contents/Info.plist` 含 `LSMinimumSystemVersion 11.0`、`CFBundleIconFile`；`ls .../Contents/Resources/*.icns` 存在。
- **AC-22** 双击 `.app` 能启动（右键 → 打开绕过 Gatekeeper），窗口显示首页；`pnpm -C ui exec tauri build` 后 `git status` 无 `*.dmg`/`*.app` 待提交（`.gitignore` 生效）。
- **AC-23** CI `core (macos-latest)`、`desktop (macos-latest)` 绿；发布 PR 合入 `main` 后 `qegg-release.yml` 的 `build-macos` 产出并附上 `SC2Miyin-Launcher-<ver>-macos-arm64.zip` / `.dmg` 与 `miyin-cli-<ver>-macos-arm64.zip`，Windows 两个 zip 不变。
- **AC-24** `python scripts/check-ipc.py` 退出码 0（新命令 `get_platform_capabilities` 两端一致）；`python scripts/check-file-size.py 800` 无新增超过 800 行的文件。
- **AC-25** PR 标题与每个提交符合 Conventional Commits；`git log` 中格式化与功能不混在同一提交。

---

## 5. 任务切分（inScope）

三个实现任务目录互不重叠；INT 负责根配置、文档与发版说明。

| 任务 | 范围 | inScope |
| --- | --- | --- |
| **I1 core** | `crates/miyin-core/**` 全部（含 `Cargo.toml`） | `sc2/discovery.rs`、`sc2/macos.rs`（新）、`sc2/mod.rs`、`saves/roots.rs`（注释）、`saves/mod.rs`（注释）、`hotkeys.rs`（注释）、`companion/process.rs`、`companion/validation.rs`、`companion/mod.rs`、`update/check.rs`、`update/apply.rs`、`archive.rs`、`tools/mod.rs`、`crates/miyin-core/Cargo.toml` |
| **I2 shell** | `src-tauri/**`、`docs/third-party.md`、`docs/companion-launcher.md` | `platform.rs`（或拆 `platform/{windows,macos,stub}.rs`）、`lib.rs`、`worker/mod.rs`、`sevenzip.rs`、`native_panel.rs`、`launch.rs`（新）、`commands/campaign.rs`、`commands/settings.rs`、`commands/companion.rs`、`commands/scnexus.rs`、`commands/platform.rs`（新）、`tauri.macos.conf.json`（新）、`icons/*`、`assets/7zip-mac/*`（新）、`src-tauri/Cargo.toml`、`src-tauri/capabilities/*.json`（single-instance 权限若需要）、`scripts/prepare-icons.py` |
| **I3 frontend + CI** | `ui/**`、`.github/**`、`README.md` | `ui/package.json`、`ui/pnpm-lock.yaml`、`ui/src/api/platform.ts`（新）、`ui/src/api/bridge.ts`、`ui/src/api/types/bridge.ts`、`ui/src/api/types/install.ts`、`ui/src/api/demo/campaign.ts`、`ui/src/react/components/PermissionDialog.tsx`、`ui/src/react/state/usePermission.tsx`、`ui/src/react/lib/companion.ts`、`ui/src/react/views/campaigns/VariantEditorView.tsx`、`ui/src/react/views/campaigns/CustomCampaignPanel.tsx`、`ui/src/react/views/SettingsView.tsx`、`ui/src/react/views/settings/ToolsPanel.tsx`、`.github/workflows/ci.yml`、`.github/workflows/release.yml`、`README.md`（macOS 下载与 Rosetta 说明） |
| **INT** | 根配置、文档、发版说明 | `Cargo.toml`、`Cargo.lock`、`docs/macos-port.md`（回写验证结论）、`docs/frontend.md`（若前端结构描述需更新）、`CHANGELOG.md`、`docs/release-notes/**` |

跨任务契约（先定、后各自实现）：

1. 命令 `get_platform_capabilities() -> PlatformCapabilities`（I2 实现，I3 消费），字段见 §2.12。
2. `DiscoverySource::Applications` 序列化为 `"applications"`（I1 定义，I3 联合类型）。
3. `SevenZipStatus.file_manager: bool`（I2 定义，I3 消费）。
4. mac 资产命名：`SC2Miyin-Launcher-<ver>-macos-arm64.zip`（启动器内更新用）/ `.dmg`（手动安装），`qegg` 的 `build-macos` 产出，`check.rs::pick_launcher_asset` 按此匹配。
5. `src-tauri/assets/7zip-mac/7zz` 由 I2 落盘；I1 的 `bundled_for_tests` 以路径引用，不存在时跳过。

---

## 6. 风险与后续

| 风险 / 待办 | 处理 |
| --- | --- |
| 直接执行 bundle 二进制可能无法运行 | AC-8 失败则 shell 退回 `open -a`，进程组回收改为按 pid 文件 + `pkill -P`（面板场景不涉及 SC2 本体） |
| 区分大小写 APFS | 文档声明不支持；`is_install_root` 在 mac 上额外检查 `Maps` 与 `maps` 同时存在时报错 |
| 自更新替换 `.app` | 已实现（`apply.rs::apply_macos`：下载 zip → `ditto` 解 → 退出后脚本备份/替换/`xattr -dr com.apple.quarantine`/`open`，失败回滚）；**不签名时替换后仍可能被 Gatekeeper 拦一次，需真机实测** |
| 上游 companion 包无 mac 运行时 | 面板只能用用户 PATH 里的 `python3`；文档说明 |
| `macos-latest` runner 架构 | CI 里 `uname -m` 断言 `arm64`，否则改 `macos-14` 标签 |
| 星际枢纽 mac 版路径 | 不存在即功能空，不阻塞 |

---

## 7. 调研基线

- 行号对应仓库提交：见 `git log -1 --format=%H`（撰写时 `HEAD`）。
- 开发机：macOS 27.3（Apple Silicon），Rosetta 2 已装，`rustup` 仅 `aarch64-apple-darwin` 工具链，Node v26.7.0，pnpm 9.15.9，无 `7z`/`7zz`，无 `cargo-tauri`。
- 现状：`cargo check -p miyin-core --tests` 通过；`cargo check -p miyin-launcher` 5 错（`lib.rs:480,696`、`platform.rs:357`、`native_panel.rs:211`、`worker/mod.rs:11`）；`cargo test -p miyin-core archive::` 7 passed（7z 相关测试被跳过）。
