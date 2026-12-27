# SC2Miyin Launcher · 弥音启动器

> 用 Rust 写的《星际争霸 II》**战役与补丁管理器**。产品形态借鉴 [HMCL](https://github.com/HMCL-dev/HMCL) 的「启动器即管理中心」思路。

[![CI](https://github.com/SuperQuail/SC2Miyin-Launcher/actions/workflows/ci.yml/badge.svg)](https://github.com/SuperQuail/SC2Miyin-Launcher/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/SuperQuail/SC2Miyin-Launcher?include_prereleases&label=release)](https://github.com/SuperQuail/SC2Miyin-Launcher/releases)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

---

## 它解决什么问题

玩家自制战役的现实是：**同一个战役有七八个版本、几十个补丁**，装第二个就得删第一个；
补丁要手动覆盖到 `Mods/`，想撤销只能重装；包格式五花八门，一大半根本不是 CCM 包。

| 痛点 | 这个启动器的做法 |
| --- | --- |
| 版本互相覆盖 | **战役库**：同一战役多版本共存，随时切换，库在软件目录里不污染游戏 |
| 补丁装了就撤不掉 | **分层合成**：补丁是覆盖层，不复制本体，按优先级叠加，关掉即撤销 |
| 包格式看不懂 | **任意打包形式**：zip / 7z / rar / tar… 直接导入，不用转格式 |
| 不知道是哪个战役的包 | **归属判定链**：元数据 → 包内路径 → 地图内依赖声明 → 地图文件名，认不出就问你 |

## 特性

- **战役库**收录 340 条作品及版本记录，其中 288 条有 SC2绝迹实况，涉及 269 个不同的视频。按 Ctrl + F 搜索名称、作者、版本或玩法，再按种族、作者和系列筛选。分享链接由第三方维护，启动器不附带战役文件。
- **战役快捷键**可从本机游戏和战役包读取单位与技能图标，按命令卡位置定位冲突。导入后空闲时预读，点击「刷新」可重建缓存。「智能解决」保留已有改键和手动草稿，避开全局键与快捷施法键。应用方案只更新草稿，保存时先备份再写入所选热键档。恢复会还原上次保存前的整份档案，包括其他战役与全局键位。
- **首页投稿提醒**默认开启。北京时间每天 18:01 到次日 18:00 显示「点它」，点击后本轮不再提示。点击 SC2绝迹 最新视频可打开预取的投稿，查询失败时打开投稿页。关闭定时器后不再预取，点击直接打开投稿页。首页另有 NeoBot 星标入口。
- **存档隔离默认关闭。** 开启前请退出游戏，另行备份 Banks 和游戏存档。此功能仍在测试，分组错误可能损坏进度。确认开启后，首次归组将已有进度归入「原版」，并在数据目录的 `save-original/` 留存首次快照。切换存档组时 Banks 与游戏存档按组完整切换，所有账号的全部 `.SC2Save` 都随组保存与恢复，不会自动删除。原版存档不清理，Banks 整套保留。旧版仅隔离 Banks 的配置须手动关闭并重新确认开启，才会管理游戏存档。启动器内的 Banks 备份不包含 `.SC2Save`。

- 🎯 **自动识别战役归属** —— 优先读包内元数据；没有元数据时读地图内部的依赖声明
  （暴雪自己的依赖系统，`.SC2Map` 里的 `DocumentHeader`）；再退回地图名前缀。
  **每一层都会告诉你是凭什么判的**，认不出来绝不瞎猜，会请你选。
- 📦 **兼容任意压缩格式** —— zip 原生读，7z / rar / tar / cpio 交给系统自带的 `tar`
  （Windows 10 1803+ 的 bsdtar/libarchive），找不到再试 7-Zip、UnRAR。
- 🧩 **补丁系统** —— 覆盖层 + 优先级 + 快捷开关。声明了依赖的补丁可自动匹配，
  没声明的只能手动挂（这是现实里的常态）。
- 💾 **省空间且可恢复** —— 补丁全程只存一份；铺进游戏的文件全部记账，撤下即还原。
  最坏情况是「多留几个文件」，而不是「官方战役没了」。
- 📤 **导出 CCM 兼容包** —— 我们自己的数据全放在 `Miyin/` 子目录里，
  CCM 读不到也不冲突；可以把补丁一起带走。
- ✏️ **元数据可编辑** —— 名称 / 作者 / 注册 ID / 描述都能改，只改启动器记录，不动包内容。
- 🎨 界面参考 HMCL 的视觉语言（Material 3 + 蓝色主色 + 大圆角卡片）。

## 快速开始

从 [Releases](https://github.com/SuperQuail/SC2Miyin-Launcher/releases) 下载
`SC2Miyin-Launcher-<版本>-win64.zip`，解压到普通文件夹后双击 `SC2Miyin-Launcher.exe`。

- **免安装**，绿色版压缩包包含启动器和 [metadata 编写约定](docs/metadata.md)。战役库默认位于星际争霸 II 安装目录同级的 `miyin_launcher_data/`（macOS 在 `~/Documents/Miyin Launcher/`）。
- 首次启动会自动查找星际争霸 II（Windows 读注册表，macOS 扫描应用程序目录）；找不到时在「设置」里手动指定游戏根目录。
- **升级只替换程序本体**（Windows 换 exe，macOS 换整个 `.app`）。默认检查正式版。如需测试版，在「设置 → 更新」勾选「接收预发行版本」，再点「保存网络设置」。
- 直接把压缩包**拖进窗口**也能导入。地图和模组支持单文件及组件目录两种形态。通过对应页面的「从文件夹导入…」可选择整个 `.SC2Map` 或 `.SC2Mod` 目录。

### 管理已导入的 Mod

默认显示战役、自制战役、快捷键设置、战役库、转盘和设置。打开「设置 → 开发者」的「开发者模式」可以再显示模组、存档和开发入口；「设置 → 标签页模式」可选精简、标准或自定义模式，自定义模式自由勾选要显示的标签页。

打开战役或自制战役，选择卡片，点击「管理此 Mod」。

分卷包请放在同一文件夹中，选择任意一卷或整组拖入。支持 `.7z.001`、`.zip.001`、`.part1.rar` 或 `.part01.rar`、`.z01` 配 `.zip`、`.r00` 配 `.rar`。提示缺卷时先补齐文件，再点「重新检测」。独立模组也可以选择中间卷导入，遇到加密包时输入密码，密码错误可重试。

- **基本信息**可以修改名称、作者和简介。
- **补丁管理**支持拖入单个 .SC2Mod 文件、补丁压缩包或文件夹。导入时只为当前 Mod 启用，优先级数值越大越优先。移除补丁后，补丁库仍保留一份。
- **版本管理**支持拖入完整更新包和弥音增量包。完整包需要标明版本，增量包必须适用于当前版本。核对作品和版本后确认，当前版会保留。聚合包还可以选中间版本。退出游戏后，更新和切换版本均保留原有启用状态。
- **说明与指令**保留作者的原文。打开这个页面时，弥音会在后台查找游戏内的作弊码、玩法指令和调试指令。可以按指令、效果或关卡搜索，点「复制」后在游戏里输入，带参数的指令还需补上参数。调试指令默认收起，可能仅在特定条件下有效。
- 扫描结果保存在本机。切换版本或调整补丁后，弥音会核对当前文件。也可手动点「重新扫描」。动态生成的指令可能无法识别，实际效果以游戏为准。
- 删除当前版本时可选择接替版本。删除最后一个版本等于移除整个 Mod。战役卡片上的删除操作会移除该 Mod 及其所有历史版本，保留玩家存档和外部下载的原包。

## macOS (Apple Silicon)

从 [Releases](https://github.com/SuperQuail/SC2Miyin-Launcher/releases) 下载
`SC2Miyin-Launcher-<版本>-macos-arm64.dmg`（或同名的 `.zip`，里面就是那个 `.app`），把 `SC2Miyin Launcher.app`
拖进「应用程序」后打开。

- **未签名发行**：构建不做签名与公证，首次打开会被 Gatekeeper 拦截。两种绕过方式：
  - 在 Finder 里**右键点击 .app → 打开 → 再点「打开」**（只需做一次）；
  - 或在终端执行 `xattr -cr "/Applications/SC2Miyin Launcher.app"` 清除 quarantine 后直接双击。
- **星际争霸 II 客户端是 x86_64 二进制**，Apple Silicon 上需先安装 **Rosetta 2**
  （`softwareupdate --install-rosetta --agree-to-license`）；启动器缺失时会给出安装提示。
- **启动器内更新可用**：检查到新版本后点「下载」会取 `SC2Miyin-Launcher-<版本>-macos-arm64.zip`，
  再点「安装并重启」—— 启动器退出后由脚本用新 `.app` 换掉原位那一个（旧的先备份，换不上会滚回去）并重新打开。
  从 dmg 安装的那份同样适用，前提是启动器确实从 `.app` 包里运行。
- 提权 worker（macOS 没有 UAC 对应物）、7-Zip 文件管理器窗口、Companion 的原生 `.exe` 启动器托管
  在 mac 上不可用，对应入口会自动隐藏。

macOS 支持的实现说明见 [docs/macos-port.md](docs/macos-port.md)。

## 从源码构建

桌面版和核心库通过 `whiteoutlib` 读取本机星际 II 资源。构建需要 CMake 和支持 C++20 的编译器。玩家运行成品时无需安装这些工具。

```bash
# 前端
pnpm -C ui install
pnpm -C ui build

# 桌面版（release 必须带 custom-protocol，否则不会内嵌前端）
cargo build --release -p miyin-launcher --features custom-protocol
# Windows 产物：target/release/miyin-launcher.exe
```

调试运行需要先起 dev server（debug 版连 `http://localhost:5183`）：

```bash
pnpm -C ui dev            # 另开一个终端
cargo run -p miyin-launcher
```

只跑前端（浏览器演示模式，自带示例数据，不需要桌面壳）：

```bash
pnpm -C ui dev
```

## 质量门禁

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
pnpm -C ui build            # 含 vue-tsc 类型检查
```

CI 在 `main` 上跑，见 [.github/workflows/ci.yml](.github/workflows/ci.yml)。

## 分支模型

| 分支 | 用途 |
| --- | --- |
| `main` | 唯一长期分支：日常开发 + 稳定发布 |
| `feat/*` `fix/*` `chore/*` `docs/*` | 短分支，PR 到 main，合并后删除 |

发布由 [QuailEgg](https://github.com/SuperQuail/QuailEgg) 自动完成：PR 里附上
`.changes/*.md` 变更记录，合入 `main` 后工作流会创建发布 PR；合并发布 PR 后自动升版本、
打 tag、构建 Windows 与 macOS 的发行包与 CLI 压缩包，并创建（预）发行 Release。详见 AGENTS.md §7.3。

## 项目结构

```text
crates/miyin-core/     领域核心：不含任何 GUI 依赖
  sc2/                 安装发现（注册表 / .build.info）
  campaign/            包格式：元数据、预检、归属判定、任意打包形式
  library/             战役库：多版本、补丁合成、启用回滚、导出
src-tauri/             桌面壳：只做状态持有与命令转发
ui/                    React 18 + TypeScript 前端
docs/                  格式规范与设计文档
```

**依赖方向不可违反**：`miyin-core` ← `src-tauri` ← `ui`。
核心层不依赖 GUI、不弹窗、不自己去读配置目录。

## 文档

- [战役包打包指南](docs/package-authoring.md) —— 编写 `metadata.json`、填写简介和声明说明文档的示例
- [战役包 / 补丁包格式规范](docs/package-format.md) —— 兼容 CCM 与枢纽标准，
  扩展放在 `miyin` 命名空间
- [AGENTS.md](AGENTS.md) —— 项目约定（含 SC2 领域知识）

## 授权与合规

代码以 [MIT](LICENSE) 授权。

⚠️ **仓库内不含任何游戏版权资源**。`ui/public/campaigns/` 下的战役 key art 与
主 Logo 是 Blizzard 版权素材，仅作**标识性使用**；弥音立绘由项目作者提供。
详见 [ui/public/NOTICE.md](ui/public/NOTICE.md)。公开发布前请自行复核这部分的权利风险。

本项目不提供、不分发游戏本体，不绕过任何授权校验，也不内置盗版资源站。
