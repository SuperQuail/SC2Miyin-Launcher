# 前端

> **现状（2026-10）：单包、两个入口、都是 React 18。Vue 已迁完并从依赖里移除。**
> 本文是前端唯一的说明文档 —— 原先的 `frontend-architecture` / `frontend-modernization` /
> `frontend-migration` 三份已并到这里（那三份里有大半是**已经不存在的代码**的体检数字，
> 和一份**从没采用**的包结构方案）。

> 开发者页的编辑器的**设计稿**（工作区、落点预览、metadata 生成）见 [dev-editor.md](dev-editor.md)。

## 结构

```text
ui/index.html → src/main.tsx      用户侧（普通模式与增强模式）
ui/ide.html   → src/ide/main.tsx  开发者页（IDE 工作台 + #gallery 控件展台）

ui/src/
  api/        框架无关：bridge / types / markdown / art / format —— 不许 import react
  react/
    app/      外壳、战役库：AppShell / TopBar / Library / Dialogs / ContextMenu
    state/    领域状态：useInstallation / useLibrary / useSaves / useUpdate / useTheme / …
    ui/       控件层（Button / Field / Sheet）—— 用户侧唯一的控件来源
    views/    页面：campaigns / custom / mods / settings / cheats / room
    lib/      useCommand / clipboard / devMode / contextMenu
  ide/        workbench / gallery / lib（Ring UI）
  styles/     tokens.css（设计令牌）+ base.css
```

## 界面模式

普通模式默认显示「战役」「自制战役」「快捷键设置」「战役库」「设置」。
「设置」顶部的「增强模式」开关即时显示或隐藏「转盘」「模组」「存档」和「开发」及存档隔离管理。
偏好只存于本机的 `miyin.enhancedMode`。旧的开发者开关不会自动开启增强模式。
普通模式沿用上游精简、标准或自定义标签页偏好，标准模式显示五栏。增强模式显示全部入口。普通模式访问未勾选的转盘、模组或存档地址时显示设置页。切换模式不改变隔离状态、存档服务和异常警示。

设置和存档页使用主题卡片承载更新面板、筛选和分组标题，筛选控件按可用宽度换行。
切换页签时重置内容滚动位置。控件展台保留增强模式下的 `?view=room` 和 `#room` 调试入口。

## 战役库与首次引导

顶栏的「战役库」使用 `?view=catalog`，转盘保留 `?view=wheel`。它只浏览随程序分发的作品目录。
本地导入和启用仍由「战役」「自制战役」负责，玩家的安装清单由 `useLibrary` 管理。

- `react/app/catalog.json` 每个版本一条，`id` 唯一，`family` 关联同一作品的改版。
  `series` 和 `author` 用于筛选。只把公开作品名写进 `aliases`，不要放入原始路径或解压口令。
- 每个条目的 `shareUrl` 提供资源，`linkLabel` 标明对应版本。SC2绝迹的实况与下载入口并列，
  核对视频的作者 UID、标题和版本后填写 `videoTitle` 与 `videoUrl`。
- 用 `extraUrl` 和 `extraLabel` 单列配套模组、其他难度或原作，`shareNote` 写明版本差异和合集内的选择方式。
  当前 334 条作品及版本中，288 条关联 SC2绝迹实况，按 BV 号去重后为 269 个视频。不同版本可关联同一实况，下载与提取码按所选版本分别展示。
  另有机翻版时保留 `translationUrl`。只在用户点击时复制对应的公开资源提取码。
- `librarySearch.ts` 在本地建立索引。输入搜索词会重新查全库，左栏按种族、作者或系列筛选。
  左栏的数量按当前搜索结果中的版本数统计。「其它」收录跨战役与合集。联合作品归入各署名作者，同一玩法的不同作者共用系列。
  中栏按作品归组，展开后版本名下只显示作者，缺少署名时省略该行。收起时保留所选版本，右栏介绍、实况和资源入口随版本切换。
  网盘名称显示在下载按钮的悬停提示中。有提取码的资源在按钮右端提供独立的复制图标。
  搜索框监听 `input`，以兼容启动器右键粘贴时直接更新输入值的方式。
- `StartupAnnouncements` 只在关闭一次性致谢后记录已读。作者的话及反馈渠道归属社区版作者。致谢不包含更新列表，不改变官方更新来源。
- 自动分步引导默认开启。可在设置中关闭（`miyin.guide.auto` 为 `0`），也可单独重看任意一项。
  `Guide.tsx` 以真实入口为目标。弹窗、菜单和按键录制期间暂停，关闭后继续。缺少相应控件时显示示意。
- 「导入 Mod」在首次打开战役首页时介绍压缩包和文件夹导入。战役库和快捷键设置各在首次进入时单独引导。
  「选择与启用 Mod」等待成功导入后的回跳。地址包含 `slot` 和 `guideMod`，所选卡片的 `data-guide-mod`
  必须等于 `guideMod` 且 `aria-pressed="true"`。后两步使用 `data-guide="activate-mod"` 和
  `data-guide="manage-mod"`。结束后只清除 `guideMod`，保留当前页面与选择。
- 首次进入「管理此 Mod」时，`editorTabs` 的五个页签与引导共用索引。未安装改版时重看示意不会消耗实际首次进入的引导。
- 跳过或完成后写入 `miyin.guide.<id>.complete`，分别对应 `campaigns`、`manage`、`editor`、`catalog` 和 `hotkeys`。
  旧版 `miyin.guide.complete` 继续覆盖原有三页。设置顶部可分别重看，未安装 Mod 时重看管理示意不影响首次成功导入。
  本地存储不可用时，完成状态保留至当前会话结束。
- `views/campaigns/Support.tsx` 在定时器开启时按北京时间 18:01 到次日 18:00 显示提醒。
  点击后用 `miyin.support.clickedCycle` 记录本轮起始时间，跨午夜、重启或切换窗口不重复提醒。
  仅查询 UID 32724316 的公开投稿。查询失败时转到投稿列表。关闭定时器后不预取，点击直接进入列表。
  NeoBot 星标按钮独立于投稿提醒。

## 单个 Mod 的版本面板

`views/campaigns/VersionPanel.tsx` 接收 `slot`、`variant`、`host`、`onRemoved`。可选的 `initialPackagePath` 只触发一次预览，确认后才导入。面板用槽位和卡片 ID 隔离状态，删除最后一版才通知父页面退出。卡片上的整体删除仍走原入口。版本列表和旧增量备份的区别见 [IPC 契约](ipc.md#单个-mod-的版本管理)。

## 说明与指令

只有打开「管理此 Mod → 说明与指令」才会挂载 AuthorNotesPanel。说明原文和游戏指令分别调用 variant_author_notes 与 variant_game_commands，独立显示加载、错误和空状态。切换 Mod 或版本后按当前槽位和版本重建面板，不显示上一个版本的结果。常规请求允许读取后端缓存，点击「重新扫描」时携带 refresh=true。首页、导入和首次管理引导不触发扫描。

GameCommandsPanel 按 developer 分组，默认展开玩家指令、折叠调试指令。搜索会显示匹配的分组，覆盖指令、别名、用途、参数和关卡。复制时仅写入选中的指令原文或别名，保留参数提示供玩家自行填写。说明和指令都作为纯文本显示，不执行脚本。

## 两条边界（越了必出事）

1. **两个入口不共享组件。** 用户侧只 import `react/**` 与 `api/**`；开发者页只 import `ide/**` 与 `api/**`。
   Ring UI 不进用户侧（绿色版体积）。跨页 = **换入口整页加载**，不是路由。
2. **共享的只有 `api/**` 那层纯 TS**，那里不许 import react。

## 构建：两次，顺序不能乱

`pnpm -C ui build` = 清 dist → 用户侧（`vite.config.ts`）→ 开发者页（`vite.ide.config.ts`）。
**放一次构建里，rolldown 会把两边公共块塞进 `index.html` 预加载，用户侧白屏。**

两个坑：

- tsconfig 的 include 要含 `.tsx`，**且** `jsx` 必须是 `react-jsx` —— 只改一半，`.tsx` 直接报 invalid JS syntax。
- 原来 Vue 的 `<style scoped>` 搬过来会变成全局 CSS，同名选择器打架。合并多份样式时按「首个定义优先」，
  并**用括号配对解析**（扁平正则会切开 `@keyframes`，报 Invalid empty selector）。

## 预览草稿（`ui/src/preview/`）

设计方案的渲染草稿放这里（gitignore 的），`?preview=<名字>` 打开，机制在 `AppShell.tsx` 的 `previewModules`。
**`src/preview` 也会被类型检查**（tsconfig 的 include 是 `src/**/*.tsx` + `noUnusedLocals`）——
草稿里有类型错误或未用变量会让 `pnpm -C ui build` **直接失败**。写草稿时就当它在生产代码里写。

## 控件规矩

见 AGENTS §18.1：**控件先在开发者房间（`#room`）展示过，再上生产**。
房间分两页：用户侧（`react/ui`）与开发者工具侧（`iframe` 嵌 `ide.html#gallery`）。

## 截图用的开关（都只影响演示模式）

| 开关 | 作用 |
| --- | --- |
| `?theme=dark` | 固定深色主题 |
| `?layout=hub` | 固定枢纽布局（左侧导航栏 + 页头标题），不写偏好 |
| `?view=settings` | 直接进某个视图 |
| `#slot=wol` / `#room` / `#room=dev` | 直接进某个战役 / 开发者房间的两页 |
| `?noupdate=1` | 跳过启动时的自动更新检查 —— 不跳过的话 6 秒后会自动下载，公告与「重启安装」弹窗把内容区挡死 |

## 界面样式与控件样式

设置页把两件事分开：

- **界面样式**（页面布局）：`默认样式`（顶栏页签）与 `枢纽样式`（左侧 160px 导航栏、56px 页头标题、居中的 1024px 内容区，布局参考 scnexus 的 AppLayout / AppSidebar）。状态在 `react/state/useLayout.ts`（`miyin.layout`，贴为 `html[data-layout]`），外壳切换在 `react/app/TopBar.tsx` 与 `AppShell.tsx`，样式在 `styles/hub-layout.css`。枢纽样式的卡片外观适配只在战役与自制战役页（`styles/hub-cards.css`）：沿用 1px 描边、10px 圆角和更紧的内边距，材质仍是半透明玻璃，壁纸照常显示。
  - 枢纽样式下战役与自制战役换成独立版式（`views/campaigns/HubCampaignsView.tsx`、`views/custom/HubCustomView.tsx`，样式 `styles/hub-pages.css`），布局参考 scnexus 的战役 / 自制作品页：顶部「总览 / 改版」切页与刷新，战役总览是 2×2 战役卡 + 底部「开始游戏」与来源卡，改版视图复用 `SlotMenu` 并在上方加战役分类切换；自制战役是说明行 + 来源卡 + 两列卡片，地图与模组面板放在宽弹窗里。默认样式继续使用原 `CampaignsView` / `CustomView` 版式。
- **控件样式**（原有）：`经典` / `Ring UI`，沿用 `react/state/useStyle.ts`（`html[data-style]`）。两者互不覆盖，可自由组合。

## 状态与组件规矩

- 状态跟着「谁在用」走：一个组件用 `useState`；一个领域多个组件用该领域 context；跨页面才进 app 级 provider。
- **禁止上帝 store** —— 原来那个 697 行的 `useLauncher` 就是这么烂掉的。
- 异步统一走 `react/lib/useCommand`，别每个组件手写 try/catch/notify。
- 一个文件一个组件；>200 行该拆，>500 行 CI 告警。
- 叶子组件不知道 IPC：数据由页面 / hook 传进来。
- 弹窗、菜单只有一份实现（`react/ui/Sheet`、`react/app/ContextMenu`）。
- 颜色只从令牌拿；页面里不写 CSS。

## 文案：默认不写解释

**没有开发者明确允许，界面里不写解释性文案。** 说明段落、操作提示、功能解释、空状态说教、设计说明都不写；只保留名称、状态、数据、动作和必要的错误信息。
流程不自明时先改结构、标签或控件，不要用一段话补。

### 布局：别给滚动内容容器留 transform / filter / contain

**每个有 `transform`、`filter`、`backdrop-filter`、`perspective`、`contain: paint` 的祖先
都会成为 `position: fixed` 的包含块。** 页面内容一长（比如自制战役地图很多），
固定定位的遮罩弹窗就不再按视口居中，而是按那一大坨内容居中、跟着内容滚 ——
用户得先滚下去才看得见「确定 / 删除」。2026-10 删除确认框就是这么坏的。

- `.view` 的进场动画 `view-in` **不能带 `animation-fill-mode: both`**：
  动画结束后 transform 会残留成 identity matrix（`matrix(1,0,0,1,0,0)`，不是 `none`），
  见 `react/app/shell.css`。
- 给滚动容器加 `filter` / `backdrop-filter` 之前先想一遍：里面有没有 fixed 弹层。
  有的话把弹层搬进 portal（`Select` 已经是这个做法），或者别加这个属性。
- 验的办法很短：把页面撑到比视口高（`.view { min-height: 2000px }`），打开弹窗量
  `.sheet` 的 `getBoundingClientRect()` —— 应该等于视口，不是内容框。

### 顶栏宽度预算：窗口按钮永远不能被挤出去

顶栏（`react/app/TopBar.tsx`）是**单行 flex**，自绘的最小化/最大化/关闭在**最右边**；
系统边框已经关掉（`decorations: false`），按钮一被挤出窗口，用户就关不了窗。

- 默认窗口 1200 逻辑像素，而带「新版本」徽标 + 两个版本标签时整行自然宽度会超过它；
  高 DPI 只是让有效逻辑宽度更小（1920×1080 @150% → 1280，1366×768 @125% → 1093），
  所以「默认窗口够宽」这个假设不成立。
- **加任何新按钮/标签前先看 `shell.css` 的窄窗 `@media` 段**：那里按信息价值从低到高
  收标签（SC2 版本 → 演示标记 → 更新徽标文字 → 启动器版本），窗口按钮和页签永远保留。
- 页签那层还有最后一道保险：`.tabs` 可缩、可横向滚（滚动条藏起来）—— 宁可页签滚动，
  也不能把窗口按钮顶出去。
- `.winctl` 的 `margin-right` **只能**是 `-6px`（正好抵掉顶栏右内边距）；多给负值整组会
  被窗口裁掉，关闭按钮首当其冲（以前是 -14，切掉 8px）。
- 验的办法：在 960 / 1200 / 1440 宽下量 `.winctl` 的 `getBoundingClientRect().right <= innerWidth`，
  并对关闭按钮中心做一次 `document.elementFromPoint`，命中它自己才算数。

## 为什么现在是这个样子（历史，2026-10 体检）

改之前的数字：用户侧是 Vue；`useLauncher` **697 行 / 26 个导出**、`App.vue` **1109 行**、`ModsView` **1312 行**；
手写遮罩 **16 处**、颜色硬编码 **130 处**、**40 个源文件只有 2 个测试**。

结论是**缝补不如重写**：先立 `react/ui` 控件层与 `react/lib` 四件设施，再一个视图一个视图**整块**换掉，
每迁一块立刻删掉旧文件。现在 Vue 已完全移除。

**没采用的方案**：曾设想过把 `ui/` 拆成 `apps/launcher` + `apps/devtools` + `packages/{shared,tokens}`
的 pnpm 工作区。实际迁移是整块换视图，没动包结构 —— 单包两个入口已经够用，**先不引工作区**。
