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

### 战役快捷键

快捷键页读取已导入版本中的地图、模组和战役，支持展开的目录及 MPQ 文件。扫描范围是整包，切换挂载组合不会过滤命令列表。

- `UnitData.xml` 的命令卡决定哪些按钮可以编辑。主动命令缺少 `GameHotkeys.txt` 时仍可设键。明确标为被动、已删除或已清空命令的格位不提供改键入口。同名按钮在其他单位上的主动用法仍可编辑。
- `ButtonData.xml` 可提供默认键、键表引用、别名和共用规则。缺少默认键时，页面标明“战役未提供默认键”。明确留空或在玩家档案中清除后显示“未绑定”。
- 编辑结果写入所选玩家的 `.SC2Hotkeys`。同一档案中使用同一条目名的战役共用改键，原包保持不变。
- 启动器将整包命令卡和各文件的解析结果分开保存在库目录的 `cache/campaign-hotkeys-v1/` 下。预读、普通读取共用缓存，玩家热键档与草稿始终单独读取。新增、移除或更新地图、模组与相关散装表时，按相对路径、大小、修改时间和可用的创建时间判断变化。替换文件后如果这些属性完全相同，可在战役快捷键页点击“刷新”强制重建。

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

同一路径在多层出现时取最高优先级；优先级相同时按挂载顺序。合成不改动原始层，铺进游戏目录的文件全部记账，撤下即还原。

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
