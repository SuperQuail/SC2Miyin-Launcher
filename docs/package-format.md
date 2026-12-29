# 弥音战役包 / 补丁包格式

> 本文是包作者与启动器实现之间的唯一格式契约。
> 当前 **`miyin.format = 3`**；战役自带控制面板使用独立的 **companion v1**，详见 [companion-launcher.md](companion-launcher.md)。

## 1. 基本约定

- 兼容 CCM 与星际枢纽标准包的既有内容；弥音扩展放在 `miyin` 命名空间。
- 压缩包与目录都可导入。zip、7z、rar、tar、cpio 等统一由内置 7-Zip 读取；加密包显式传密码。
- 条目名含 `..`、绝对路径、盘符或 UNC 时拒绝；解压上限为 8 GiB、100000 个条目。
- 元数据优先按 UTF-8 解码，失败退回 GBK。
- 包内路径是落点依据，但最终写盘仍须通过启动器的包含性与白名单校验。
- 覆盖、删除和接管既有文件前先备份并展示预演；启用和停用按安装清单精确回滚。

## 2. 包形态与元数据

| 形态 | 判据 |
| --- | --- |
| 标准包 | 包根或版本目录有 `metadata.json` |
| CCM 包 | 载荷之外有 `metadata.txt` |
| 镜像包 | 内容根直接含 `Maps/`、`Mods/` 或 `Interfaces/` |
| 最小地图包 | 只有地图、没有元数据 |

`metadata.txt` 使用大小写不敏感的 `键=值`，值取第一个 `=` 之后的内容。`metadata.json` 使用标准字段加 `miyin` 扩展；两者同时存在时标准元数据优先。

| JSON 字段 | CCM 键 | 说明 |
| --- | --- | --- |
| `name` | `title` | 显示名；缺失时用压缩包名 |
| `description` | `desc` | 面向玩家的简介与简短使用说明 |
| `author` | `author` | 作者；无元数据时记为「未知作者」 |
| `campaign` | `campaign` | 归属资料片或 `custom` |
| `version` | `version` | 自由版本字符串；建议含数字以便比较 |
| `id` | `id` | 注册 ID；`miyin.id` 优先 |
| `cover` | `cover` | 封面图相对版本目录的路径；`miyin.cover` 优先 |
| `main_map` | `mainmap` | 自制战役入口地图；`miyin.main_map` 优先 |
| `doc` | `doc` | 详细说明 PDF 在导入后版本目录内的相对路径；`miyin.doc` 优先 |
| `modid` | `modid` | 模组身份；`miyin.modid` 优先 |
| `mods` | `mods` | 依赖模组；`miyin.mods` 优先 |
| `tags` | `tags` | 标签；JSON 使用 `miyin.tags` 数组 |
| — | — | `miyin.format`：当前 `3` |
| — | `kind` | `miyin.kind`：`campaign`（默认）或 `patch` |
| — | — | `miyin.overrides`：覆盖规则，格式 3 |
| — | — | `miyin.patch.requires` / `miyin.patch.priority`：补丁依赖与优先级 |
| — | — | `miyin.companion`：companion v1 指针 |

注册 ID 缺失时由启动器生成；同一战役的多个版本通过它识别。版本号只用于比较，不承担格式协商。

`campaign` 接受 `WOL` / `wings` / `liberty`、`HOTS` / `swarm`、`HOTSEVO` / `evolution`、`LOTV` / `void` / `legacy`、`LOTVPROLOGUE` / `prologue`、`NCO` / `nova`，以及 `custom` / `自制`。前六类归入对应官方战役目录，`custom` 归入 `Maps/CustomCampaigns/<版本目录>/`。

## 3. 内容根与布局

**内容根**是解压时剥离的包内前缀，也是载荷相对路径的起点。普通包按以下规则确定：

| 情形 | 内容根 |
| --- | --- |
| 有元数据，且其上方某层直接装有游戏目录 | 该祖先目录 |
| 有元数据，上方没有这样的层 | 元数据所在目录 |
| 无元数据 | 最浅的直接装有游戏目录的目录 |
| 无元数据、无游戏目录 | 包根 |

规则：

- `metadata.txt` 只声明包身份，不把内容边界硬切成元数据所在目录。
- 多份元数据取最浅，同层按路径排序并给出 `MULTIPLE_METADATA` 警告；载荷目录树里的 `metadata.txt` 不算包元数据。
- 内容根下直接有 `Mods/` 时视为游戏目录镜像；与它并列的作者目录相对 `Maps/`，结构必须保留。
- `Miyin/` 是启动器附加数据，不是游戏载荷。
- 布局无法确定时给出 `CONTENT_OUTSIDE_METADATA` / `MULTI_ROOT` 等警告，不静默猜装。

### 随包文本说明

建议把 `README.md`、`说明.txt`、`开发指令.txt` 等放在导入后的版本根目录，或其下的 `docs/`、`说明/` 等文档目录。支持 UTF-8、GBK 的 TXT、MD 以及无扩展名的 README、说明。标题不明显的文本会检查正文中是否有使用说明、战役、指令等线索。已声明的符合条件的文本 `doc` 优先，现有 PDF 阅读入口保持独立。版本简介取自库中的 `description`。

从文件夹导入时，目录清单跳过包内的符号链接和 Windows 重解析点，避免把包外文件复制成普通文件。导入、覆盖、增量更新和回退时只在库索引的 `note_files` 记录候选相对路径。最多检查 4096 个目录项，优先收录名称明确的说明。旧索引在打开页签时查找。只读版本目录内已保留的文件，不访问原压缩包或相邻的下载说明，不进入地图、模组、脚本或控制面板数据目录。

最多读取 12 份文件，每份上限 1 MiB，总读取预算 4 MiB。跳过链接、二进制、明显的脚本及带常见凭证标记的文本。文件识别采用启发式规则，可能遗漏命名特殊的说明，打包时仍需移除私人信息。

### 3.1 companion 包的 content.root

companion v1 必须显式声明 `content.root`。它相对**版本目录**，优先于上述普通包布局推断；`.` 或空串表示版本目录。导入时先完整保留版本根，再把 `content.root` 下的内容提升为版本根（`content/` 包装消失），面板资产留在原相对位置；激活只铺提升后的地图和模组。

`content.root` 缺失、非法或越界属于安装错误，会阻断安装；面板清单、版本或运行条件问题只产生 `PackageInspection.companion_issue` 静态预检警告，不拦内容。详见 [companion-launcher.md](companion-launcher.md)。

## 4. 载荷与落点

地图和模组既可以是单文件 MPQ，也可以是解开目录树；导入和落盘保持原形态。

落点只看**内容根相对路径的开头**，不在整条路径中搜索 `Maps` / `Mods` 段：

| 包内路径 | 落点 |
| --- | --- |
| `Mods/Alenger/x.SC2Mod` | `<游戏>/Mods/Alenger/x.SC2Mod` |
| `x.SC2Mod`、`Alenger/x.SC2Mod` | `<游戏>/Mods/x.SC2Mod`、`<游戏>/Mods/Alenger/x.SC2Mod` |
| `x.SC2Map`（无目录层） | 官方改版进 `Maps/Campaign[/子目录]/`；自制战役进 `Maps/CustomCampaigns/<版本目录>/` |
| `Maps/x.SC2Map` | 同裸地图，游戏不扫描 `Maps` 根 |
| `Maps/Campaign/…`、`Maps/CustomCampaigns/…`、`Maps/<作者目录>/…` | 保持游戏目录相对路径 |
| `Campaign/…`、`CustomCampaigns/…` | 补上 `Maps/` |
| `voidprologue/…`、`swarm/…`、`swarm/evolution/…`、`nova/…` | 相对对应战役目录保留结构 |
| `evolution/…` | 相对虫群之心战役目录保留，落 `Maps/Campaign/swarm/evolution/…` |
| 镜像根兄弟目录 `Starcraft Mass Recall/…` | `Maps/Starcraft Mass Recall/…` |
| 其它分类目录中的地图 | 只取文件名，按战役地图处理 |

模组一律进 `Mods/`，其后的目录结构不能拍平。两个载荷算出同一落点时预检报 `DUPLICATE_TARGET`。

协议中的落点类型继续序列化为 `mirror` / `mod` / `map`：`mirror` 是游戏目录相对路径，`mod` 相对 `Mods/`，`map` 相对战役目录。

### 游戏内指令

「说明与指令」打开时，启动器按当前版本的模组挂载、补丁开关与优先级合成清单。只读取库内实际生效的地图、模组与战役文件。启动和导入不做指令扫描，扫描也不访问原始下载包或游戏安装目录。

- 支持目录式载荷和可读取的 MPQ。在载荷根目录、`Base.SC2Data` 及各自的 `TriggerLibs` 子目录查找 `MapScript.galaxy` 和自定义 `Lib*.galaxy`。MPQ 通过 `(listfile)` 查找库成员，缺少清单时仍尝试读取根目录的地图脚本。逐层拒绝路径越界、符号链接及 Windows 目录联接。
- 识别 `TriggerAddEventChatMessage` 的字面量、对应回调和常见聊天比较分支。相同回调不读取聊天内容且匹配方式相同时可合并别名。作者在回调中引用的 `GameStrings.txt` 提示按中文、英文、基础表的顺序读取，仅用于补充已经注册的指令。不会执行脚本、发送聊天消息或修改存档。
- 静态结果可能遗漏动态拼接、跨文件调用或特殊写法，也无法确认游戏中的其他生效条件。单个成员限 16 MiB，单次读取的成员总量限 128 MiB。每次最多检查 256 个载荷，每个载荷最多读取 64 份脚本，最多返回 512 组指令。
- 缓存位于库目录的 `cache/game-commands-v1/`，只保存指纹和识别结果。版本、挂载组合、启用补丁及其优先级、来源路径、文件大小、修改时间或可用的创建时间变化时重新扫描。手工替换文件后若这些属性完全相同，可点击「重新扫描」强制重建。缓存不可写时仍可查看本次结果。

### 战役快捷键

快捷键页按当前版本的挂载选择和补丁顺序读取目录及 MPQ 文件。每张地图单独加载基础游戏、战役、模组依赖和地图覆盖。快捷键配置和缓存保存在弥音数据目录，原包格式保持不变。

- `UnitData.xml` 的命令卡确定按钮、卡页及格位。主动命令即使没有 `GameHotkeys.txt`，在绑定目标明确时仍可手动设键。被动、隐藏、已删除或已清空命令的格位不参与智能改键。
- `ButtonData.xml` 可提供默认键引用、别名和共用规则。页面区分继承默认键、作者未指定按键、玩家清空和默认键未知。智能解决只为能确认缺键的主动技能补键。
- `campaign-hotkeys/` 按所选游戏热键档、槽位和版本 ID 记录专有改键。启用版本时只替换所需的 `[Commands]` 条目。切回原版或进入未配置的版本时，恢复之前的共用值。全局键和快捷施法在该档内共用。游戏档写入前备份到 `backup/hotkeys/`。
- `cache/campaign-hotkeys-v5/` 保存有效命令卡和各文件的解析结果。预读与普通读取共用缓存，玩家热键档与草稿单独读取。切换语言、游戏更新或相关地图和模组文件信息变化时重新解析。若替换文件后路径、大小和时间戳都没有变化，可在快捷键页点击「刷新」重建。

## 5. 归属识别与导入

无元数据或未声明归属时，按可靠度依次使用：

1. 元数据 `campaign`；
2. 镜像路径 `Maps/Campaign/void/…`；
3. 地图 `DocumentHeader` 中的战役依赖声明；
4. 地图文件名前缀 `t` / `z` / `p` / `n`（启发式）。

四层都无法识别时由用户手动指定。自动识别必须展示依据，不能把启发式说成确定结论。用户手动指定始终可用且优先级最高。

## 6. 格式 3 覆盖规则

`overrides` 用于把非地图、非模组文件放到游戏目录内指定位置：

```json
{
  "miyin": {
    "format": 3,
    "overrides": [
      { "from": "extra/Interfaces", "to": "Interfaces" },
      { "from": "tweaks/UnitData.SC2Mod", "to": "Mods" },
      { "from": "说明.txt" }
    ]
  }
}
```

- 只写 `from`：覆盖游戏目录中的同一相对路径。
- 写 `from` + `to`：`from` 的内容整体落到 `to`，`to` 始终按目录处理。
- 第一条命中的规则生效；具体规则放前面。
- `from` 与 `to` 都必须是游戏目录内的安全相对路径。
- 覆盖前备份，切回原版时还原。

companion 包不要用 `overrides` 搬动 `launcher/` 或 `runtime/`；它们通过完整版本目录保留，不参与游戏内容安装。

## 7. 补丁包

补丁是覆盖层，不是战役。元数据可写 `miyin.kind: "patch"`；没有地图、只有模组时也会被推断为补丁。

| 字段 | 含义 |
| --- | --- |
| `miyin.patch.requires` | 依赖战役的注册 ID 或名称；非空可自动匹配，为空只能手动指定 |
| `miyin.patch.priority` | 默认 100；数值大的后覆盖 |

在「管理此 Mod → 补丁管理」中，点击「导入补丁」或拖入压缩包、文件夹、单个 .SC2Mod 文件。单文件只复制所选文件，按 `Mods/<文件名>` 处理。选定的改版自动启用该补丁。通用导入页识别到普通补丁时，每个包都需单独选择目标 Mod，不根据依赖预选。

同一路径有多个来源时，数值大的优先级胜出。相同时按补丁 ID 升序叠加，后者覆盖前者。管理页可展开同路径覆盖详情。开关、优先级和移除只影响当前改版。移除后原件保留，可在「导入补丁」中从补丁库重新选择。已启用的改版在退出游戏后即可操作。弥音会同步更新选中改版的文件，若发现其他已启用 Mod 占用相同路径，会保留原状并提示冲突。

### 7.1 展开目录的逐文件覆盖

补丁可以只提供需要替换或新增的文件。压缩包可以包含一层外部目录，解压后的文件夹也可以直接导入。下列文件均以补丁根目录为起点。

```
Maps/Campaign/A.SC2Map/MapScript.galaxy
Maps/Campaign/A.SC2Map/zhCN.SC2Data/LocalizedData/GameStrings.txt
Mods/Kit.SC2Mod/Base.SC2Data/LibA.galaxy
```

- 目标 Mod 需要提供对应的 .SC2Map、.SC2Mod 展开目录。路径按实际安装位置匹配，忽略大小写并保留原文件名。封装成单个文件的地图或模组不能作为逐文件覆盖的目标。目标缺失、目录与文件冲突或含链接时，本次操作取消。
- 局部包的所有载荷都应为展开目录，且不含组件根部的 DocumentHeader、DocumentInfo、MapInfo 或 ComponentList.SC2Components。无元数据时，弥音识别 Maps/Campaign 下的局部地图、地图脚本、本地化文本，以及名称含“补丁”或“patch”的局部包。只有模组时，建议在补丁根目录的 patch.txt 写入 kind=patch。完整战役请使用战役元数据。
- 启用时按相对路径逐文件选择最高优先级的内容，未覆盖的文件沿用下一层。补丁附带的新增文件仅在启用期间出现。管理页可展开同路径覆盖详情，查看每个文件的来源。开关和移除会重新生成部署结果，原版库文件和原始下载包均保留。
- 已启用的 Mod 在组件归属、来源和目录布局不变时，只更新补丁改变的文件。原有文件内容与部署预期不一致，或新增路径已有同名文件时，先备份手动改动并检查提示。涉及新目录等布局变化时使用完整重铺流程。
- 局部更新会按改版缓存用到的库文件指纹。再次导入、开关或移除时，弥音会重新检查目录和待改动的游戏文件。缓存不可用时会重新读取原件。无需随包附带文件索引，也无需安装 CLI。
- 「合并补丁」导出包含最终生效的文件。单独导出逐文件补丁保留目录层次。使用该类补丁时，切回不支持逐文件合成的旧启动器前，请先在新版中移除相应绑定。

## 8. 导出

### 8.1 普通弥音包

默认导出形状：

```text
<战役名>.zip
├── metadata.txt
├── metadata.json
├── 平铺的地图与模组
└── Miyin/
    ├── metadata.json
    ├── cover.png
    ├── 说明.pdf
    ├── bindings.json
    └── patches/…
```

CCM 可读取根目录 `metadata.txt` 与平铺载荷；`Miyin/` 对 CCM 透明。补丁原件和绑定信息保留，导入后可继续单独开关。

### 8.2 companion 包保真

companion 版本使用弥音格式导出时，载荷平铺到包根；`launcher/`、`Payload/`、`runtime/`、`docs/` 和清单等非载荷资产按版本目录相对路径保留。清单中的 `content.root` 重写为 `"."`，所有路径仍相对版本目录。

导出明确排除载荷源、根元数据、封面/说明源和 `.miyin-companion.log`。`Config/`、`Runs/`、缓存不会自动排除，发行前须清理或确认；资产冲突时导出失败而非覆盖。星际枢纽兼容包不携带 companion，预览必须列出控制面板损失。

### 8.3 兼容包

星际枢纽兼容包按 SCNexus 标准 schema 写出 `metadata.json`，内容按 `Maps/**`、`Mods/**` 保留。补丁绑定、封面、说明、勾选配置、自制战役语义和 companion 等弥音专属内容可能丢失，必须在预览中逐项说明。

## 9. 安全与版本

- `miyin.format` 高于启动器支持的 `3` 时明确拒绝，不猜着解析。
- companion 使用独立版本 `1`；它的可选性不提升 `miyin.format`。
- 改变既有字段语义或新增正确安装必须理解的字段时，提升 `miyin.format`；新增可选扩展不提升。
- companion 的严格嵌套清单、Origin 校验、窗口导航、取消/单飞和导出保真规则以 [companion-launcher.md](companion-launcher.md) 为准。
