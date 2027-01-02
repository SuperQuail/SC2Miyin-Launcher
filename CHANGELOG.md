# Changelog

本文件记录弥音启动器的**对外版本变化**。

版本号内外两种写法（见 AGENTS.md §15.1）：

- 仓库里的 `Cargo.toml` / `package.json` / `tauri.conf.json` 写 `0.1.0-alpha.8`（Cargo 只接受 semver）
- 界面、tag、发行说明统一写 `0.1.0a8`

详细的发行说明在 [`docs/release-notes/`](docs/release-notes/)。

---

<!-- qegg:release 1.0.8 -->
## v1.0.8 - 2027-01-02

### Features

- [`76a4e7a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/76a4e7a3a2a6ed96cc4b72fd579f33be93bfd2f0): 补丁管理页与补丁导入卡片使用半透明插画背景，补丁导入页的内部信息块与返回按钮同步改为半透明；导入与部署进度条重新设计并改为半透明玻璃面板，写入游戏目录阶段按文件数占据主要进度区间。

### Bug Fixes

- [`8954480`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/895448085373397b461354e9190dcde5d3576e52): 修复部分情况下更新或保存文件时误提示需要管理员权限的问题；文件被占用时明确提示关闭可能占用文件的星际争霸 II 游戏或战役独立外置启动器。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.7...v1.0.8
<!-- qegg:release:end -->

<!-- qegg:release 1.0.7 -->
## v1.0.7 - 2027-01-02

### Features

- [`209071a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/209071aa276c8d0ffcc936ef11015d4ecb608a22): 战役库新增《圣诞快乐》三部曲、火蝠爷爷版、《帝国之翼战斗爽版》和《UED计划》，共收录 341 条作品与版本；支持按“圣诞快乐”系列筛选。“猫灯”的作品统一归入“银河猫灯”，可用简称搜索。
- [`7be6c84`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7be6c84814fb46de54c1c3b86110e8bcfb606135): 战役库收录王枫的《星际尖塔》v2.2 正式版，并提供安装说明与下载入口。
- [`49753cb`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/49753cba62fb414cb67afed19317555f2382f590): 快捷施法页支持直接添加单键，重复录入时保留原有按键；支持展开查看各按键对应的单位和技能，长列表可搜索与翻页。

### Bug Fixes

- [`35f5b37`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/35f5b37ce5c897d2a7d901fde3aa78c11fa92995): 自带启动器或 Web 控制面板的自制战役在详情页仅显示自带的启动入口。
- [`4f808ac`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/4f808acc5909afc83915b033c0aa723b7ea43f27): 修复部分 Windows 环境下启动器反复产生残留目录的问题。
- [`dc827cb`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/dc827cb02c60c05f2b8718d11906fb720f869822): 大型战役（如《星际尖塔》）的快捷键表可正常读取；录制快捷键时支持将 Esc 设为快捷键，按键松开后提交，取消请点击「取消」按钮。
- [`7ad6eab`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7ad6eabe5be4fc640a399a00941149afaead3102): 修复《星际尖塔》等大型战役无法正常读取快捷键的问题，并补全长清单中的单位与技能信息。
- [`ad83883`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/ad83883f36bbe5efefa06808214b7925776885a4): 修复 macOS 上删除确认与版本下拉菜单点击无效的问题。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.6...v1.0.7
<!-- qegg:release:end -->

<!-- qegg:release 1.0.6 -->
## v1.0.6 - 2027-01-01

### Bug Fixes

- [`da49e29`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/da49e2951b978a994f7d524511c64a45979faa42): 启用 Mod 前快速检查部署目标冲突：冲突来自启动器托管的 Mod 时只提示停用冲突的 Mod（保留 Mod 内容，可重新启用）；存在未托管文件时提示清空游戏目录的 Maps 与 Mods 文件夹（移入回收站或直接删除）。所有 Mod 共用同一弹窗，不再静默接管导致部分失效。
启用 Mod 与安装补丁新增底部进度条：启用按写入游戏目录的文件数显示 0–99%，补丁导入/增量补丁显示解压与写入进度，完成或失败后短暂收起。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.5...v1.0.6
<!-- qegg:release:end -->

<!-- qegg:release 1.0.5 -->
## v1.0.5 - 2026-12-31

### Features

- [`ceab093`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/ceab0935fc7f6f2cd89db9e0cc5ba012afd46505): 版本历史改为相对当前版本的差异存储：只保存被改动或删除的旧文件（按 SHA-256 去重）与待移除路径，未变化的文件不保存也不复制；切换时由当前版本目录加差异清单还原，旧的全量历史目录仍可读取与切换。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.4...v1.0.5
<!-- qegg:release:end -->

<!-- qegg:release 1.0.4 -->
## v1.0.4 - 2026-12-31

### Bug Fixes

- [`8448afb`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/8448afb4f1c38df3e28f022d1b5ec2bda0a4d611): 恶性BUG修复:多部自制战役同时启用导致无法启动自定义启动器,游玩星际尖塔等自定义启动器mod请尽快更新。修正方式：启用状态改按安装清单判定，非最后启用的自制战役不再被误判为「未启用」——自定义启动器与控制面板不再提示「请先启用该版本」，按键档按实际启用判定，其携带的模组也不会在同步时被误撤。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.3...v1.0.4
<!-- qegg:release:end -->

<!-- qegg:release 1.0.3 -->
## v1.0.3 - 2026-12-31

### Features

- [`e8aa5e7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/e8aa5e7d80fac71e8b9e1fe68ae64be3ea7d86bb): 战役专有按键按账号热键档、战役和版本独立保存。切换改版或从弥音启动地图时自动加载，切回原版恢复共用设置。全局键和快捷施法继续共用，恢复上次保存只影响当前战役版本。
- [`5ff5170`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/5ff517037af0d302ba8b8834a0d8f61fdb867d69): 按关卡、依赖和命令卡的实际条件检查战役快捷键，合并同键冲突，单列需要实机核对的命令。智能解决只检查当前版本各关卡的共用绑定，保护全局键、玩家改键和手动清空的条目。支持预览、撤销草稿和恢复上次保存。根据游戏当前配置定位热键档，同名时提示选择账号或离线档。
- [`688d483`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/688d4839e97d968260d1da505cab76327fe8c598): 快捷键设置增加单位、技能和全局功能图标，以红绿标记区分冲突状态。移除网格键位，智能解决避开全局按键与快捷施法键，并在保存前复查。混编时只检查能在同一页同时显示的技能，按 Tab 切换子组才能使用的技能可继续共用按键。
- [`3cb5424`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/3cb542483ffa4f4f8313926573ed73c8e3631ac3): 新增启动器内哔哩哔哩页（内嵌 WebView、持久化并显示 B 站登录状态）；绝迹视频与实况入口改为内嵌浏览器播放，并支持带弹幕、可置顶与窗口化全屏的小窗播放器。
- [`3056f8a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/3056f8a710fe32b4a879bfed276046edb7cc57a9): 将设置页的存档隔离、存档组与备份管理迁移到存档页，设置页不再占用存档区块。
- [`dea68f9`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/dea68f9d7d3098f6994dc353eeba2c53a715bf40): 转盘改为使用完整战役库，抽取结果直接复用战役库资料卡；移除内置的旧战役数据库数据。

### Bug Fixes

- [`796428b`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/796428b0ac873f6b0e50067e30138c8ddf3fb9e1): 缓解启动器内嵌哔哩哔哩页的 412 风控：绕过系统代理直连、使用标准浏览器 UA 与浏览器环境参数、先访问首页预热 Cookie、自动重试并在仍被拦截时提供登录 / 刷新 / 搜索页恢复入口。
- [`7f0457f`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7f0457f9cac934bbbdf5ad8cfac0855f342634b6): 修复启动器内嵌哔哩哔哩页点击新窗口链接时跳到外部浏览器的问题，改为在当前内嵌浏览器内跳转。
- [`daea9f1`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/daea9f1f90f5e3e74d164edf8bc541530b556da9): 《星际尖塔》mod 适配：游玩星际尖塔前请更新弥音启动器。exe 式自定义启动器改为以独立进程直接启动：弥音只提供清单声明的启动参数（环境变量与配置文件），不再把启动器窗口收进自己的托管窗口，也不再接管它的进程；修复托管时启动器界面音效缺失与无法正常全屏的问题。
- [`e583e3e`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/e583e3ef0501e23533b7c9075a9149bcfb6fba10): 打开或切换小窗播放时自动暂停内嵌浏览器里的视频，避免两处同时播放产生重音。
- [`e583e3e`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/e583e3ef0501e23533b7c9075a9149bcfb6fba10): 修复小窗播放切换清晰度无效：小窗改为在子 WebView 中加载完整 B 站视频页并自动进入网页全屏，恢复完整清晰度切换与弹幕；小窗默认尺寸与最小尺寸同步放大，保证清晰度等控制条可见。
- [`b42395a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/b42395a055ee84a99bfe3c972bc5b063ee611a75): 修复内部开发依赖残留旧预发布版本导致预发布版本号同步失败的问题。
- [`b287208`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/b287208c663941285a301fd74f6e292326f71723): 修复 `miyin-core` 开发依赖固定版本在预发布时无法匹配新版本号的问题，改为仅使用路径依赖。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.2...v1.0.3
<!-- qegg:release:end -->

<!-- qegg:release 1.0.2 -->
## v1.0.2 - 2026-12-24

### Features

- [`a6ba78a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a6ba78aedd5365aa32628c2444d6a68799fc2157): Let users disable the background video reminder timer from settings while keeping the launcher usable offline. ([#74](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/74) by @Tang-Tian-dev)
- [`7226a1a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7226a1af2dc384ed0319abd0b7bacce543d70ae9): Add a Miyin custom cursor toggle and per-user cursor installer to settings, plus a link to the cursor repository. ([#81](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/81) by @Tang-Tian-dev)
- [`f9d33b0`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/f9d33b056f0d51c48f576bbe0e46a6cc54b9a232): 战役库补录 65 条作品及版本，给已有条目补上 6 个实况和 2 个独立下载入口。共 334 条记录，其中 288 条关联实况。
- [`a699f79`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a699f795d35d963a45ae51f862686e252afb52a7): 存档隔离仍默认关闭。确认开启后，首次归组保留独立快照，游戏运行时限制切组，保留全部存档并改善筛选与风险提示。
- [`998da3b`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/998da3bda41557bfcf8f05d85409a286babdb1bf): 战役快捷键增加预读与缓存、冲突定位、智能解决和 15 格网格方案，支持保留自定义键、预览并恢复最近一次备份。
- [`a6ba78a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a6ba78aedd5365aa32628c2444d6a68799fc2157): Add the campaign library, save isolation, first-run guide and faster campaign import. ([#74](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/74) by @Tang-Tian-dev)
- [`fbc9f2d`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/fbc9f2de9f2b2e949bf5c9c0ac198ea465f0f1c5): Add a layout style setting with default and hub layouts (sidebar navigation, header title and scnexus-style campaign / custom campaign pages), and rename the existing style picker to control style. ([#84](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/84) by @Tang-Tian-dev)
- [`025820a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/025820a9c039385b2e8961e3177702ba1483929b): 战役库新增系列与联合作者筛选、分组版本选择及独立的下载和提取码入口。
- [`998da3b`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/998da3bda41557bfcf8f05d85409a286babdb1bf): 战役库新增 Synergy 的八个换族版本和《杀戮际霸》1.3.8，支持按别名与系列查找。
- [`94ff61e`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/94ff61ed145ad6e7c8b91b559c7f2939c4d1f988): Add macOS (Apple Silicon) support: platform-aware data roots and game discovery, Tauri .app/.dmg packaging, macOS CI and QuailEgg release builds, and in-app updates that download the -macos-arm64.zip, replace the running .app bundle after quitting and relaunch.
- [`a699f79`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a699f795d35d963a45ae51f862686e252afb52a7): 按需查看作者说明和游戏指令，支持本地缓存、按关卡检索、手动重扫与调试指令分组。
- [`a699f79`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a699f795d35d963a45ae51f862686e252afb52a7): 在「管理此 Mod」中导入完整或增量更新、切换及删除版本。更新和回退保留原启用状态。
- [`9e9b760`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/9e9b760cdf46d18517e04d2c02da1ac430aef015): Add a random wallpaper pool (original backdrop plus nine built-in wallpapers) with random selection by default, per-launch reshuffling, manual wallpaper selection in settings, and custom wallpaper import persisted under the data directory.
- [`fbc9f2d`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/fbc9f2de9f2b2e949bf5c9c0ac198ea465f0f1c5): Add horizontal scrolling to the top bar tabs and simple, standard and custom tab visibility modes in settings. ([#84](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/84) by @Tang-Tian-dev)
- [`a699f79`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a699f795d35d963a45ae51f862686e252afb52a7): 普通补丁可拖入并仅绑定所选改版。迁移索引前备份旧库，解除无法确认归属的默认绑定并保留补丁原件。
- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Show a click-to-skip opening video with a white background and fade-out on launch. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)
- 支持从任意分卷识别整包、合并重复选择、提示缺卷和重新检测，覆盖战役、模组、补丁和版本更新。独立模组导入时可从中间卷预检，补齐缺卷或重新输入密码后继续。
- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Restore the NeoBot star link from 1.0.1 and add a separate latest video link. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)

### Bug Fixes

- [`fc97e0a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/fc97e0aa15621f0be65667622081a4d471c82c65): Raise the per-file size limit for bundled author notes to 1 MiB and the total read budget to 4 MiB.
- [`025820a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/025820a9c039385b2e8961e3177702ba1483929b): 从战役目录与 MPQ 读取命令卡、按钮和默认键，修正热键档读写、共享绑定与冲突提示。
- [`5cd8e4d`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/5cd8e4d94ca2c6689e0197fc7db97ccf8a592859): 修复 Windows 上战役库目录大小写与磁盘不一致时，元数据指定的作者说明和封面可能丢失的问题。
- [`7b95121`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7b951216222b6a5938c1de9e8ef52ff0ca599a24): 普通补丁按相对路径覆盖展开地图和模组，保留未命中的文件。预览、导出和指令扫描使用相同的合成结果。
- [`9e9b760`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/9e9b760cdf46d18517e04d2c02da1ac430aef015): Align settings page and hotkey editor panels with the translucent glass surface used by other pages, including hub layout opacity adjustments.
- [`a6ba78a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/a6ba78aedd5365aa32628c2444d6a68799fc2157): Keep every save file across accounts when switching save groups instead of the latest one. ([#74](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/74) by @Tang-Tian-dev)
- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Remove the first-run guide overlay and the gold highlight on the selected tab. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)
- [`fbc9f2d`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/fbc9f2de9f2b2e949bf5c9c0ac198ea465f0f1c5): Remove the startup announcement overlay and its configuration, docs and tests. ([#84](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/84) by @Tang-Tian-dev)
- [`025820a`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/025820a9c039385b2e8961e3177702ba1483929b): 投稿提醒按北京时间每日 18:01 至次日 18:00 计算，点击后本轮不再提醒，保留定时器开关。
- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Keep the tab ripple inside its control and reset content scroll on tab switches. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)
- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Render update release notes as Markdown in the settings update panel. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)

### Performance

- [`75ec771`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/75ec7719a0534939e4f7ee80ca64f40783a82835): Speed up macOS CI and release builds: use thin LTO with parallel codegen units, build once for arm64 without a separate `--target` directory, and pin macOS runners to the stable `macos-15` image.
- [`7b95121`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/7b951216222b6a5938c1de9e8ef52ff0ca599a24): 调整已启用补丁时按需更新文件，缓存库原件指纹、并行核对独立文件。每次重新检查待改的游戏文件，发现手动修改时中止。

### Refactors

- [`efb2ec7`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/efb2ec7460c85cf1d1ae83fb37fab78643f209f2): Rewrite user-facing copy in written Chinese and remove defensive filler text. ([#76](https://github.com/SuperQuail/SC2Miyin-Launcher/pull/76) by @Tang-Tian-dev)

### Documentation

- [`bc7cf92`](https://github.com/SuperQuail/SC2Miyin-Launcher/commit/bc7cf92719768f7fe1bfa53ec6c965751a2f8f16): 精简并规范本次改动涉及的注释、文档与界面文案：移除版本沿革叙述，统一书面语并删除无意义说明。

**Full Changelog**: https://github.com/SuperQuail/SC2Miyin-Launcher/compare/v1.0.1...v1.0.2
<!-- qegg:release:end -->

## 未发布

- 优化多层战役包识别、并行解压、归类、导入与切换，减少重复检查和写入。直接启动已安装的地图前也会核对存档组。
- 新增战役库、版本分组、全文搜索、资源分享与实况入口。区分《苏联之翼》各版本，更新 17 条资源链接。
- 增加首启说明与 SC2绝迹 最新投稿入口、每日提醒。感谢唐天和各位战役作者。
- 可选的存档隔离支持随战役切换游戏存档。开启并确认后，切组时按组完整保留所有 `.SC2Save`，不会自动删除；开启前请先备份。
- 自动代理失败时可直连重试。镜像下载须先通过 GitHub 提供的 SHA-256 校验。
- 新增 macOS (Apple Silicon) 支持：启动器可在 mac 上管理战役、补丁与组件目录，
  游戏与编辑器启动依赖 Rosetta 2（星际争霸 II 客户端为 x86_64）。
- mac 版以未签名 `.app` / `.dmg` 分发（`SC2Miyin-Launcher-<版本>-macos-arm64.*`），
  首次打开需右键 → 打开，或用 `xattr -cr` 清除 quarantine。
- mac 上自动更新、提权 worker 与 Companion 面板运行时不可用（入口自动隐藏并给出说明）。
- mac 上战役库默认放在 `~/Documents/Miyin Launcher/`（「文稿」下）。

## v1.0.1 —— 增量补丁与维护公告（稳定版）

- 支持导入战役增量补丁，应用前预览变更，应用后可管理备份并回退版本。
- 开发者工作台和 CLI 支持制作增量补丁；工作台也能合并多段补丁。
- 自动更新会同时更新绿色版附带的 `metadata.md` 打包指南。
- 本版本首次启动时显示暂停维护公告。

---

## v1.0.1a4 —— 组件目录与战役启动器入口（预发行）

- 支持 `.SC2Map` 与 `.SC2Mod` 组件目录的导入和挂载。
- 将自定义启动器入口移至战役卡片封面与操作栏，并统一相关界面文案。

---

## v1.0.1a3 —— 移除内置 7-Zip 文件管理器（预发行）

- 移除内置 7-Zip 图形文件管理器。压缩和解压仍使用内置命令行工具，「设置 → 可选工具」仍提供诊断和修复。
- 升级时保留已有的 Windows 文件关联。如需恢复，请在「Windows 设置 → 应用 → 默认应用」中按扩展名重新选择默认应用。

---

## v1.0.1a2 —— 预发行更新设置与打包指南（预发行）

- **更新**：接收预发行版本使用新的设置键。从旧版升级后默认关闭，重新勾选并保存后，重启或升级时会保留选择。
- **打包**：Windows 绿色版 ZIP 随附 [metadata 编写约定](docs/metadata.md)，介绍战役包的基本字段、简介与详细说明的写法。

---

## v1.0.1a1 —— 安装不再设体积门槛（预发行）

- **安装**：解压后体积无上限；条目数 10 万 → 200 万且超出只警告；单段路径名 100 → 200 字符。
- **更新**：竞速下载的进度只跟最快那条，数字不再来回跳。
- 仍需在设置里勾选「接收预发行版本」才会收到本版。

---

## v1.0.0 —— 第一个正式版

- **更新策略**：默认只跟稳定版；旧配置自动迁移并按稳定版处理（可手动打开预发行）。
- **新增**：战役自带的 exe 式启动器 —— 托管 / 独立进程 / 结束子进程三个入口，`miyin.launch` 可指定主按钮行为。
- **契约**：`launcher.panel` 变成可选，新增 `launcher.env` / `launcher.config`（`{sc2}` 占位符）。
- **修复**：托管窗口权限（拖动 / 最小化 / 最大化）、子窗口闪一下、exe 路径回落索引。

---

## v0.1.0a26 —— 控制面板窗口修复

- **修复**：点「进入自定义启动器」后窗口闪一下就消失、提示 `failed to receive message from webview`。根因是面板窗口没有继承主窗口的 WebView2 参数，同一进程里建不出第二个 WebView2 环境；现在启动时从配置继承，主窗口参数改了会自动跟随。
- **修复**：面板窗口改在**主线程**创建；地址与版本名通过查询串传入，不再依赖窗口启动时的 IPC。
- **修复**：CSP 放行回环 iframe（`frame-src http://127.0.0.1:*`），面板页面才能在窗口里显示。
- **修复**：没有自带控制面板的版本不再显示「进入自定义启动器」入口；入口按钮不再静默禁用，失败会给出原因。
- **修复**：版本号回到 0.1.0a25 序列（此前被工作区恢复覆盖回 a24）。
- **打包**：战役包内的「开始游戏.cmd」只负责启动面板，不再探测或同步游戏目录；检查交给面板自带的检查器。

---

## v0.1.0a25 —— 大包导入修复与安装进度条

- **修复**：导入内容多套一层目录的大包（上万文件）时不再逐文件搬运，改为一层目录整块搬 —— 同一份 499 MB / 11,095 文件的包从约 44 秒降到约 17 秒。
- **行为**：内容根不是唯一一条目录链（同一层有多个条目）时，仍按条目逐个搬，结果与以前一致。
- **界面**：导入与更新时显示安装进度条。解压阶段按 7-Zip 的百分比推进，其余阶段由 0–100 收尾；还没收到进度时显示不确定态条纹，订阅失败不影响导入本身。
- **无障碍**：进度条带 `progressbar` 角色与当前百分比，减少动态效果偏好下不做位移动画。

---

## v0.1.0a24 —— Ring UI 界面样式

- **新功能**：设置页顶部新增「经典 / Ring UI」样式切换，立即生效并记住选择。
- **界面**：Ring UI 使用 JetBrains 紧凑控件、方形小圆角、28px 控件高度与蓝色强调；顶栏标签改为下划线选中。
- **界面**：按钮、输入框、下拉、卡片、弹窗与快捷键块统一为 Ring UI 外观，保留原有角色壁纸。
- **兼容**：经典样式保持原样，默认仍为经典。

## v0.1.0a23 —— 快捷键改为游戏实际热键档

- **新功能**：快捷键设置直接读取并写回账号 `.SC2Hotkeys`；支持热键档切换、基础单位全量数据、战役专有快捷键、快捷施法 `TargetChoose`。
- **改变**：单位 / 全局 / 战役统一为左侧列表 + 中间编辑器 + 右侧命令卡；改键、添加按键、设置快捷施法、删除按键。
- **改变**：战役专有快捷键由顶部选择的战役决定，不再为每个战役创建标签页。
- **文案**：种族改为官方译名「泰伦 / 星灵 / 异虫」；删除演示占位单位。
- **界面**：标签过多时单行横向滚动并自动定位；删除按钮固定在按键块右上角。
- **界面**：自制战役模组区改为「关联的模组」，未启用按钮改为灰色「启用」。

## v0.1.0a22 —— 压缩包读写统一走内置 7-Zip

- **改变**：压缩包读写全部交给内置 7-Zip。读（列清单 / 读条目 / 整包解压）不再原生解 zip、
  不再调用系统 `tar`；写（导出战役包 / 补丁 / 模组）改为先铺暂存目录再压一次。
  RAR / 7z 的中文条目名不会再因 GBK 输出变成乱码。
- **移除**：内置 7-Zip 不可用时不再回退 PATH 里的 `7z` —— 那是程序自身故障，
  直接报错（`内置 7-Zip 不可用`），而不是让用户以为自己没装 7-Zip。
- **移除**：`zip` crate 从产品依赖降为测试专用。

## v0.1.0a21 —— 运行中可改战役与统一数据目录

- **改变**：取消「游戏运行时不能改战役」的拦截 —— 启用 / 停用 / 铺模组在游戏运行时照做。
  文件被占用时弹出确认框，询问「继续（跳过该文件）／取消」；跳过的文件保留在安装清单中，
  关闭占用该文件的程序后可重试。无人值守的同步直接停止，并把提示带回界面。
- **文案**：用户可见提示统一为书面语（错误串、原生对话框、界面文案），写作要求见 AGENTS §6。
- **落盘**：临时文件统一到 `<数据根>/temp/`（更新包、工具安装包、WebView2 安装器、解包中转），
  启动时清空；7-Zip 与崩溃日志改存 `<数据根>/tools`、`<数据根>/logs`；只有启动器配置仍在 `%APPDATA%`。
  更新包不再按版本建目录，下载失败不会留下半成品。
- **界面**：战役页左上角、开始游戏按钮上方增加「点 Star 支持作者」金色点赞入口。

## v0.1.0a20 —— 改版编辑页与按改版补丁

- **新功能**：改版独立编辑页；从底部固定操作栏进入，可切改版、启用、开始游戏。
- **新功能**：补丁绑定改为按改版；旧索引自动迁移并留 `library.json.v1.bak`。
- **界面**：补丁面板只保留启用复选框、优先级、重命名、删除。
- **界面**：底部操作栏固定、卡片半透明。
- **界面**：默认夜间主题，不再跟随系统。
- **已知限制**：改版卡片拖动排序暂时禁用。

## v0.1.0a19 —— 战役转盘与战役数据库

- **新功能**：顶栏新增「转盘」页，分「已有战役 / 战役数据库」。
- **新功能**：已有战役转盘读取战役库，可按资料片/具体战役筛选；默认剔除原版；支持自动应用、剔除已抽取与重置。
- **新功能**：战役数据库内置 98 部战役资料，抽中后显示资料卡，网盘链接交给系统浏览器打开。
- **新功能**：数据库数据区按五类分目录，一个 JSON 对应一部战役，构建时自动收录。
- **修复**：补丁面板补上删除按钮与确认流程。

## v0.1.0a18 —— 入口地图预设、导入体验与战网启动

- **新功能**：已知复刻战役的入口地图预设改为内嵌 JSON 数据文件
  （`crates/miyin-core/assets/known_campaigns.json`），新增「群雄纪元」
  （优先于原版复刻战役）与包根 `Launcher` 兜底；打表只认 `.SC2Map`、入口名不带后缀。
- **新功能**：导入战役时可编辑战役名，批量导入时逐行可改。
- **新功能**：没有元数据、或元数据没声明模组的包，导入时默认把包内全部模组记为依赖
  （作者声明了则以声明为准）；导出时随元数据写回。
- **新功能**：自制战役版本卡片右键补上「编辑信息…」与完整导出向导
  （弥音包 / 星际枢纽兼容包、可合并补丁）。
- **改变**：「开始游戏」改为启动暴雪战网 —— 直接拉星际争霸会停在未登录状态、无法游玩。
- **改变**：主地图自动解析结果标注为「推测」，并提示启动失败时如何纠正。
- **修复**：编辑信息、导出等长弹窗超出屏幕无法滚动、按钮够不到。

## v0.1.0a17 —— 战役包落点判定重做

- **修复**：游戏目录镜像形态的 CCM 包（`Maps/metadata.txt` + `Maps/*.SC2Map` + `Mods/…`，
  真实样本「机翻版（中文启动）」）导入后地图落到游戏不读的 `Maps/` 根，游戏里战役没有变化。
  现在地图按战役地图落到 `Maps/Campaign[/子目录]/`，模组照常进 `Mods/`。
- **重构**：包内「内容根 + 是否游戏目录镜像」只分析一次（`campaign::package::layout`），
  载荷落点改为固定判定表（`paths::payload_target`），不再在整条路径里搜索 `Maps`/`Mods` 段。
- **修复**：无元数据、外面多套一层包名目录的 `{Maps,Mods}` 包，内容根不再带上包名那层。
- **加固**：模组目录树里的 `metadata.txt` 不再冒充包元数据；多份元数据取最浅的一份并提示；
  多个载荷算出同一落点时提示 `DUPLICATE_TARGET`；`Miyin/` 附加数据不再被当成游戏目录。
- **注意**：落点判定变化的包需要重新导入；旧战役库记录照常读取（序列化协议没变）。

## v0.1.0a16 —— 镜像包模组丢失修复

- **修复**：有元数据、`Maps/` 与 `Mods/` 同在包名目录下、但 `metadata.txt` 埋在
  `Maps/Campaign/` 的战役包，导入后模组全部丢失（真实样本「叛逃皇卫完结版」）。
  旧逻辑把 `metadata.txt` 所在目录当内容根，同包的 `Mods/` 落在边界外，既不算载荷也不解压；
  现在改为按布局找内容根——从包根往下第一个直接放着 `Maps` / `Mods` / `Interfaces` 的目录。
- **注意**：旧版本已导入过的这类包需要重新导入，缺失的模组不会自动补回。

## v0.1.0a15 —— 星际枢纽托管、双格式导出与稳定性

- **修复**：发布包把 exe 改名成 `SC2Miyin Launcher.exe`（带空格），双击白屏/闪退 ——
  wry 会把 exe 名传给 WebView2，带空格令 msedgewebview2 启动即崩；发行物改名
  `SC2Miyin-Launcher.exe`（发布流程与使用说明同步）
- **新功能**：内嵌 7-Zip 26.05（LGPL-2.1+）—— 所有解压（含加密包）都交给内置 7z，不再调用系统 tar / unrar；
  设置页「可选工具」新增「7-Zip 解压工具」，直接嵌入 7-Zip 文件管理器窗口（同 exe 内置，
  运行时解到用户目录）
- **新功能**：单实例锁 —— 第二个实例聚焦已有窗口，不再抢同一个 WebView2 profile
- **新功能**：右下角托盘图标（左键显示主界面，右键「显示主界面 / 退出启动器」）——
  窗口异常消失时也能直接退出，不留后台进程
- **修复**：Tauri 启动失败（如目录权限受限、WebView2 起不来）时改为原生错误框 + 退出，
  不再「窗口消失、进程还在」
- **新功能**：按需提权 —— 写游戏目录/库根被拒时弹一次 UAC，用同一个 exe 的管理员助手
  重放该操作，UI 不重启、启动时不提权；拒绝后可重试或继续只读浏览
- **修复**：权限错误统一 `[PERMISSION]` 前缀，前端据此识别并走提权重放
- **修复**：自制战役勾选模组后启动仍提示「一个都没挂载」。根因是 `variant_mods()` 用
  `slot.active` 门控 `mounted`，把「用户配置」与「已铺进游戏目录」混成一个布尔。
  现在 `mounted` = 配置，新增 `in_game` = 实际铺盘；启动 / 编辑器拦截改看配置
  （`crates/miyin-core/src/library/mod.rs`、`src-tauri/src/lib.rs`）
- **新功能**：模组由启动器自动挂载 —— 启动引导与点「启动游戏」时都会把已启用版本的模组
  铺回 `<游戏>/Mods/`（幂等、只动 `Mods/`）；模组被误删或重装过游戏会自动补回
- **修复**：导入 / 更新后取消新模组时，未启用版本读回来全是「未挂载」，整份挂载清单会被
  写成空 —— 用户只想摘掉新模组，却连带把旧模组也关了
- **新功能**：检测星际枢纽（SCNexus）托管的战役 —— 读它的 `SCNexusStorage` 配置与战役库，
  在对应资料片页显示「来自于：星际枢纽」卡片；可一键转为启动器托管（先弹确认框，
  「删除枢纽副本」默认不勾、启用中的条目不能删）
- **新功能**：导出向导 —— 选「弥音包格式」（完整保真）或「星际枢纽兼容包」；
  星际枢纽格式先逐条列出会丢失的内容（补丁绑定、封面、说明、勾选配置等），
  不会静默丢文件
- **文案**：启动与挂载相关的拦截提示改为「发生了什么 + 用户能做什么」

### 本轮重构 / 修复（进行中）

- **解耦**：全仓单文件（含内联测试）压到 ≤800 行。拆掉 `library/mod.rs`、`library/tests.rs`、
  `library/mods.rs`、`saves.rs`、`campaign/package.rs`、`src-tauri/src/lib.rs`、
  `ui/src/api/bridge.ts`、`ui/src/api/types.ts`、`SlotMenu.tsx`、`ide/ide.css`；
  `scripts/check-file-size.py` 纳入 `.css`；AGENTS §6 把「≤800 行」写成硬规
- **修复（激活）**：启用 / 停用下沉为 core 的单一操作 —— 按安装清单撤掉槽位里**所有**已铺内容、
  铺盘失败**回滚**成原版、存档组跟着一起切；「启动进这张图」「用编辑器打开」「删除 / 更新改版」
  共用它，不再出现「文件换了、存档组没换」的串档
- **修复（清单可移植）**：安装清单里记录的内容源改为**相对库根**路径，库根搬家后仍能反查到
  游戏目录里的那份；读坏的清单会显式提示，不再静默当空
- **修复（游戏运行中）**：所有会写游戏目录的命令入口先检查游戏是否在跑，跑着就拒绝
- **修复（启动）**：「启动游戏」前会同步模组并检查游戏目录完整性，缺文件时明确提示；
  「用编辑器打开地图」在地图已就位时不再隐式重装整个战役
- **修复（自动挂载可见）**：启动时的模组自动挂载告警不再只进 stderr，新命令
  `take_mount_warnings` 交给前端在启动后提示一次
- **修复（合并）**：合并战役库时保留目标库的用户配置（勾选模组 / 主地图 / 声明依赖）
- **行为**：自制战役页不再要求「至少启用一个模组」才能启动（门槛与提示全部删除），
  改为**只读展示**「将挂载哪些模组」；导入对话框也不再询问要不要挂载
- **行为**：模组页用 `in_game` 标出「待生效 / 已生效」，勾选状态不再被说成「已启用」
- **存档管理 WIP**：存档页与设置页的隔离卡增加醒目警示「启用可能导致存档损坏、暂时无法正常工作」，
  开启隔离前二次确认
- **文案**：按审查表（`docs/review/colloquial-texts.md`，308 条）重写用户可见文案；
  玩家基于官方战役做的改版统一称「改版」

### 新功能（第二批）

- **加密压缩包**：导入时预检发现要密码会弹密码框（错了可重试）。zip 用 zip crate 原生解密
  （ZipCrypto / AES），7z / rar 交给系统解压器带密码，只有 tar 时明确提示「用 7-Zip 解压后重新导入」。
  `PASSWORD_REQUIRED` / `PASSWORD_WRONG` 与普通坏包分开显示，不再被当成「文件坏了」。
- **从文件夹导入**：可直接选目录（就地读取，不复制到临时目录）。若判不出归属、且目录顶层
  恰好只有一个子目录，就用那个子目录作为战役根再试一次（最多一层）。战役页 / 自制战役页 /
  安装页都有入口。
- **缺 WebView2 时自动补环境**：检测（`tauri::webview_version` + 注册表）→ 原生 Win32 进度窗
  下载并静默安装 Evergreen 运行时（实时百分比 + 阶段文案 + 取消按钮，需要时 UAC 提权），
  装好继续启动；失败给手动下载链接与排查。调试开关 `MIYIN_WEBVIEW2_DEMO=1`。
- **全部还原**：设置页「维护」新增「全部停用并还原游戏目录」—— 一键撤掉启动器写进游戏目录的
  所有战役文件（含历史上多装 / 半装的），索引与存档组回原版；不删战役库内容，游戏运行时会拒绝。
- **构建可辨认**：每次前端构建写 `dist/BUILD-INFO.txt`，并把构建时间注入「设置 → 关于」。
  产物名是内容哈希，源码没变时不会变 —— 以后别再靠文件名判断新旧。

### 修复（第二批）

- **修复（进化任务落点）**：带进化任务的虫群之心改版（真实样本：AI盟友虫群之心）此前把包内
  顶层 `evolution/…` 拍平到了 `Maps/Campaign/swarm/` 根，游戏在「进化」菜单里找不到这些地图。
  现在保留这一层落到 `Maps/Campaign/swarm/evolution/`；目标子目录本身是 `swarm/evolution`
  时也不会拼成两层。普通分类目录（`maps/`）的拍平规则不变。
- **存档隔离作用到真实路径**：游戏读的是 `Accounts/<账号>/<地域>/Banks`（不是顶层 `Banks`）；
  现在一组 = 所有账号的 Banks 一起快照 / 切换 / 还原，顶层 `Banks` 为空时不再空转。
- **存档状态机 7 个真 bug**：原版组被第二部战役抢走、reconcile 抢已归属的版本键、Banks 丢失时
  清空组（真丢进度）、关掉再打开隔离把未跟踪进度写进旧组、裸 `custom` 键凭空建组并清空 Banks、
  同秒建组目录重名、注释与代码相反。
- **OS Error 5（拒绝访问）统一提示**：追加「C 盘 / 管理员权限 / 杀软白名单」三步排查；
  非权限类 IO 错误不会被套上这句。
- **清单失配不再静默**：「装过但磁盘上没有」会明确告知并退回库里副本（提示可能打不开）；
  删除失败不再假装接管成功；损坏的 `installed.json` 在启动时提示。
- **激活去重**：`activate_variant` 不再在 core 切组之后再切一次存档组（每次启用少一份「还原前」备份）。

## v0.1.0a14 —— 顶栏窗口按钮不再被挤掉

- **修复**：顶栏是单行 flex、自绘的最小化/最大化/关闭在最右边且没有窄窗规则。默认 1200 窗口下（尤其顶栏多出「新版本 0.1.0a13」徽标时）整行自然宽度约 1375px，整组窗口按钮被推到窗口外 —— 完全看不见，只能靠 Alt+F4 关。现在顶栏随宽度收放：窗口按钮与页签永远保留，只按信息价值收起标签；页签可缩、最后可横向滚作为兜底
- **修复**：`.winctl` 的负外边距 -14px 比顶栏右内边距多伸出 8px，宽窗口下关闭按钮会被切掉一截；收到 -6px 正好贴齐
- **移除**：顶栏「资源网站」入口（站点已不再提供，也占宽度）

## v0.1.0a13 —— 存档页重做 + 启动白屏 / 弹窗定位修复

- **存档页重做**：读游戏真正在用的存档（`Accounts/<账号>/<地域>/Saves/**/*.SC2Save`），按战役分区、可按账号与位置筛选；引入自家 `Select` 控件与 Tailwind（只开 utilities）
- **按战役 / 版本隔离存档**：改成「每个导入的版本 + 原版」各一组，启用哪个版本就切到它那组；旧数据自动迁移重绑；**默认关闭**（用户在设置页主动打开才生效）
- **修复**：启动时的数据目录迁移 / 合并阻塞主线程，窗口要等很久才画得出第一帧（看起来是白屏）。现在挪到后台线程，期间显示「正在准备数据…」，失败有错误页可重载；另加 WebView2 缺失预检、崩溃日志（`miyin-crash.log`）与遮挡白屏预防
- **修复**：页面进场动画的 `animation-fill-mode: both` 会留下 identity transform，使遮罩弹窗按页面内容框居中 —— 自制战役地图一多，删除确认框要滚下去才点得到
- **修复**：下拉弹层被滚动容器裁切 / 错位（改用 portal + `position: fixed`）
- **修复**：「已启用」按激活清单（`active.json`）判定，不再看槽位的选中项

## v0.1.0a12 —— 启用冲突警告 + 自制战役页启用确认

- **新功能**：启用战役时检测与其它已启用战役的文件冲突（只读检查，先查后写），弹框列出会撞的位置与被谁占着，二选一「启用 <新战役>」/「启用 <另一个>」
- **修复**：自制战役页第一次点「启用」什么都不发生（确认框从未渲染）；抽成共用的 ActivationPreviewDialog，两页一致

## v0.1.0a11 —— 修复安装时的大小写问题

- **修复**：包里的地图文件夹叫 maps（小写）时认不出来，整包被塞成 Maps/maps/…，游戏找不到地图；现在 maps/、Mods/、Interfaces/ 按大小写不敏感识别并用规范拼写落盘
- 平坦的 maps/01.SC2Map 仍按作者分类习惯拍平；规范的 Maps/Starcraft Mass Recall/… 保持原路径（复刻战役依赖它联动关卡）
## v0.1.0a10 —— 修复更新器误装 CLI

- **修复严重问题**：更新器挑更新包只认「-win64.zip」结尾，a9 的 CLI 附件也符合，排在前面时会被当成更新包下载，解包后拿 miyin-cli.exe 顶替启动器，用户打不开启动器
- 两道闸：挑附件排除 -cli；解包时 CLI 不算启动器（只有 CLI 就明确拒绝）
- a9 的 CLI 附件改名为 miyin-cli-0.1.0a9.zip（不再符合旧版更新器的挑选规则，老用户升级也安全）
## v0.1.0a9 —— 数据搬家、安装页与提示重做

- **战役库搬家**：数据根改为星际争霸安装目录同级的 miyin_launcher_data/，多实例共用一份；旧数据启动时自动迁移；发现另一份数据时弹对话框逐个冲突让用户选
- **安装整合包独立成页**：拖入先预检、归属自动填（标「推断」）、**一次拖多个包一起装**（一个失败不中止、装完汇总）；单包是带封面的居中属性表
- **右下角提示重做**：卡片式、可堆叠最多 3 条、悬停暂停、精确关闭
- **战役卡片拖动排序**：版本卡片与自制战役卡片可拖（官方四大战役顺序固定，不可拖）
- **导航重做**：位置进 URL，装完/返回回到原页面与原战役，刷新不丢
- **新工具 miyin-cli**（发行版单独附件，仅开发者需要）：inspect / identify / placements / compat，给其他工具链检查打包结果
- 修复：打开目录改走 Shell API（不再跳到「文档」）；启用战役后不回列表；装完回来源页；依赖模组误报
## v0.1.0a8 —— 项目 React 重构

- 用户侧从 Vue 迁到 React 18，**Vue 依赖已从工程移除**（`ui/src` 下不再有 `.vue`）
- 开发者页全面改用 Ring UI，并新增 `#gallery` 控件展台；开发者房间分页（用户侧 / 开发者工具侧）
- 文档收了一遍：三份前端文档并成 `docs/frontend.md`，AGENTS 删掉重复与过期部分

## v0.1.0a7 —— 打包没完别走

- **修复：非同盘安装无法启用** —— 启动器与游戏不在同一个盘时，启用/停用战役、铺模组会失败。
  根因是跨卷用了 `fs::rename`；改成「同卷 rename，跨卷退回复制+删源」。
  已在 C: → F: 上实跑验证（含"先断言裸 rename 确实失败"）。
- 导出进行中离开开发者页（返回 / 关窗口 / 刷新）会问是否取消：不取消就留在页面继续导，取消则停手并删掉写了一半的包
- 流程约定：未经明确说明不发布 PR；代理不代替维护者 merge

## v0.1.0a6 —— 开发者页与写盘放开

**开发者页（新）**

- 独立 React 入口（JetBrains Ring UI），用户侧一个字节都没变大
- 完整扫游戏目录；勾目录 = 勾住底下全部（含空目录）
- 文本 / 图片 / 二进制三种打开方式；标签页、搜索、右键菜单
- 包信息可编辑（含封面与说明书），可导出压缩包，**带进度条**
- 勾选与设置存本地：重开页面、重启启动器都还在

**写盘**

- 落点放开到整个安装目录（出目录仍拒绝），铺盘前先出预演，动之前先备份
- 游戏运行时拦一道，不给切换
- `Interfaces/` 终于落得进去

**存档（issue #20）**

- 备份 / 还原 `Banks`，还原前自动留后路
- 按战役隔离（默认关，用户可手动指派）

**包格式**

- v3 覆盖规则 `miyin.overrides` 生效
- `miyin.format` 按实际用到的最高档声明（支持到 3）
- 导出补一份 CCM 的 `metadata.txt`

**界面**

- 主题三档（跟随系统 / 日间 / 夜间）；夜间照 IntelliJ New UI Dark 重做；顶栏 62 → 48px

**修掉**

- release 白屏、开发者页进不去、pnpm install 非零退出
- 元数据版本号自相矛盾、大包导出丢元数据（进度条 + 元数据先写）
- 战役停用后模组残留；模组落点撞车不吭声

## v0.1.0a5 —— 战役与模组的版本管理（未发布）

**模组**

- 引入 `modid`：决定「同一个模组的新版本」还是「另一个模组」
- 内容指纹（SHA-256）去重；导入时四条规则自动判定归属
- 导入时若库里已有同 id，问一句「作为新版本 / 独立改版」
- 模组元数据可编辑（独立模组和战役包带来的都行）
- 版本对比（装了 SC2Diff 时含语义 diff）、选择性导出

**战役**

- 版本号可编辑，带格式校验；注册 ID 由「作者名.战役名」自动派生
- 自制战役能停用（以前装进去卸不下来）
- 新增 library/known.rs：知名复刻战役的入口地图打表

**修掉的问题**

- 模组丢文件夹层级、被擅自加 `.SC2Mod` 后缀
- 自制战役导入报「未知的战役槽位：custom」
- 复刻战役的地图被拍平，启动器地图联动不了关卡
- 写盘白名单把正确落点拒了
- 1.4 GB 的包导入 34 秒 -> 14 秒（列清单不再整包解压）
- 删一个槽位的版本会把别的槽位也卸了
- 自制战役页的删除按钮是假的、没有右键菜单
- 自绘标题栏拖不动窗口（缺 capabilities）
- 解压时闪控制台窗口

**测试**

- 新增自己造包的端到端测试（不依赖真实战役包）
- 新增前端接线测试（vitest）
- 新增一键门禁 `scripts/check.ps1`

---

## v0.1.0a4 —— 界面不再卡死

- 命令层全部改成 `#[tauri::command(async)]`（同步命令跑在主线程，会把窗口卡住）
- 公告里点下载改成跳到更新面板，全程可见进度与日志
- 顶栏同时显示启动器版本与星际争霸 II 版本

## v0.1.0a3

发行流程改为按流向推 PR（`feat/*` -> `dev` -> `main` -> `release`），三个分支都开了保护。

## v0.1.0a2

自动更新：三层代理 + 镜像竞速、版本号两种写法、更新公告与内嵌终端。

## v0.1.0-alpha.1

首个预发行：战役发现、CCM 包导入、多版本共存与切换。
