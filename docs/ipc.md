# 前后端契约（IPC）

> 前端 `ui/src/api/` ↔ 桌面壳 `src-tauri/src/commands/`。
> 本文只写**约定**；命令清单以代码为准，一致性由 `scripts/check-ipc.py` 检查。

### 分卷预检

`package_groups({ paths })` 按同目录、同名和分卷格式归组，返回入口 `path`、卷数 `count`、合计字节 `bytes`、卷组标识 `stamp` 和错误 `error`。普通文件或目录的标识为空。选择任意一卷后，预检、确认和权限助手使用同一入口路径。确认时重新读取卷组，标识变化时要求重新检测。标识只用于发现文件变动，内容完整性由解压程序校验。

独立模组的 `preview_mod`、`import_mod` 接收可选 `password`，预检返回 `MOD_PASSWORD` 时通过密码框重试。完整更新包的预检信号为 `VERSION_PASSWORD`。

## 1 形状

```text
React 视图 ── api.xxx(...) ──> ui/src/api/bridge.ts ──invoke──> #[tauri::command] ──> miyin-core
                                   │
                                   └─ 浏览器演示模式：ui/src/api/demo（同一个 LauncherApi）
```

- **单一接口**：`ui/src/api/types/bridge.ts` 的 `LauncherApi`。前端只通过 `api` 调用，不直接写 `invoke`。
- **双实现**：`desktop`（真实 IPC）与 `demo`（浏览器演示）都声明为 `LauncherApi` —— 少一个方法编译不过。
- **命令层是薄壳**：参数校验、状态转发；领域逻辑一律在 `crates/miyin-core`。

## 2 命名与参数

| 位置 | 写法 | 例子 |
| --- | --- | --- |
| Rust 命令名 | snake_case | `companion_open` |
| 前端方法名 | camelCase | `openCompanion` |
| 前端实参 | camelCase 对象 | `{ campaignId, variantId }` |
| Rust 形参 | snake_case | `campaign_id: String` |
| 返回结构字段 | **snake_case**（serde 默认） | `{ campaign_id, variant_id }` |

Tauri 自动把 `campaignId` 映射到 `campaign_id`；**不要**在 TS 侧手写转换。

## 3 返回值与错误

- 一律 `Result<T, String>`，错误串是**给人看的中文**（会直接显示在提示里）。
- 唯一的结构化信号是前缀 `[PERMISSION]`（[error.rs](../crates/miyin-core/src/error.rs) 的 Display 加）：
  界面据此弹提权说明（`ui/src/react/state/usePermission.tsx`）。**不要用中文文本判断错误类型。**
- 需要新增一类可判断的错误时，加一个 `[CODE] ` 前缀并写进这张表，不要靠文本匹配。
- 新命令返回 `Result`，别静默成功：`companion_panel_action` 的未知动作现在是 `Err`。

### 说明与指令

`variant_author_notes(slot, variantId)` 返回当前版本的 `{ source, text }[]`，没有可读说明时返回空数组。只接受已登记的版本标识，文件筛选和大小限制见[随包文本说明](package-format.md#随包文本说明)。`source` 为版本内相对路径或「版本简介」。界面按纯文本展示并复制，不解析 Markdown、打开链接或执行指令。

`variant_game_commands(slot, variantId, refresh)` 是独立的异步查询。前端打开页签时传 `false`，点击「重新扫描」时传 `true`。后端仅接受已登记的槽位和版本，在阻塞线程池核对当前载荷与补丁。返回 `{ commands: GameCommand[], partial: boolean }`，所有字段均保留。

| GameCommand 字段 | 含义 |
| --- | --- |
| `command: string`、`aliases: string[]` | 原始指令及同一动作的别名。每项可单独复制，不含说明或参数提示。 |
| `description: string` | 可确认的中文用途，空串显示「用途未确认」。 |
| `developer: boolean` | 调试、开发者条件、默认禁用或有清档风险的指令，默认折叠。 |
| `scope: string` | 只在某张地图中注册时返回关卡名，公共指令为空串。 |
| `usage: string` | 需自行填写的参数提示，无已知参数时为空串。 |

无可确认的指令时 `commands` 为空数组。超限、成员不可读或遇到无法处理的注册时 `partial` 为 `true`，已识别的结果仍然可用。版本不存在、索引异常或版本根路径不安全时返回错误。静态识别范围与缓存规则见[游戏内指令](package-format.md#游戏内指令)。

### 单个 Mod 的版本管理

- `list_variant_versions(slot, variantId)` 返回 `current` 和 `history`。当前项的 `id` 是本次操作需回传的指纹，历史项的 `id` 是本地记录标识。两者都不能作为任意路径传入。
- `preview_variant_version(slot, variantId, path, targetVersion?, password?)` 只核对选中卡片上的更新目标。完整包按注册 ID 匹配，缺 ID 时要求名称唯一且已知作者一致。增量包按名称或注册 ID 以及当前版本匹配，聚合包默认取当前基线可达的最新版本，也可以选择中间版本。重复版本、其他战役和覆盖层补丁会被拒绝。
- `manage_variant_version(slot, variantId, expected, action, path?, password?)` 在写入前再次校验。操作 `import` 传入 `preview` 和单独的包来源 `path`，`switch` 和 `delete` 传历史 `id`，`delete_current` 要指定 `replacement`，`delete_last` 必须没有历史版本。启用时，导入、切换、选择接替版本都保持启用。退出游戏后即可操作，无需先停用。安装目录中其他 Mod 的文件受到保护。`deactivate` 只停用所选 Mod，不会移除同时启用的其他自制战役。卡片原有的 `delete_variant` 直接移除整组内容和增量备份。

库索引只收录当前版本。旧目录按槽位及卡片 ID 保存在 `version-history/<slot>/<variantId>/`：每个历史版本是一个 `v-*` 目录，内含本地版本记录 `variant.json` 与差异清单 `files.json`。差异清单相对当前版本只记录两类内容：被改动或删除的旧文件（内容按 SHA-256 去重存于同级的 `blobs/` 下，未变化的文件既不保存也不复制）以及新版本新增、还原旧版本时需移除的路径。当前版本变化时其余历史条目的清单会随之重算基准；切换版本按清单从当前版本目录还原完整文件，删除历史版本或消耗记录时回收不再被引用的共享内容。旧格式的全量目录 `v-*/files` 与早期全量快照清单 `format = 1` 仍可读取。包内同名文件没有管理权限。切换沿用卡片目录、补丁绑定、面板数据及存档组。增量更新对未变化的游戏载荷优先使用硬链接，其他文件独立复制。列表显示逻辑大小。直接在库目录原位改写共享载荷会同时改变关联版本，应通过更新包替换。旧版 `version-backups` 仍从增量备份入口回退，回退前的版本会加入可切换历史。

`deployment_conflicts(slot, variantId)` 是部署前的只读快速检查，只比较部署目标路径与安装清单及磁盘上是否存在同名路径，不读取文件内容。返回项为 `{ target, kind, owner }`：`other_mod` 表示目标已被另一个已启用的 Mod 或战役占用（同一自制槽位的其他 Mod 同样计入），`unmanaged` 表示目标位置已有未托管文件。`disable_deploy_conflicts(slot, variantId)` 停用与部署目标冲突的已启用 Mod（只撤下其文件并停用，保留 Mod 内容，之后可重新启用），存在未托管文件时拒绝。`clear_maps_and_mods(mode)` 在 `mode` 为 `recycle` 或 `delete` 时清空游戏目录 `Maps` 与 `Mods` 文件夹的内容，同时移除安装清单中落在其下的记录并清除各槽位的启用标记；两个写操作均支持提权重放。界面在启用任何 Mod 前调用冲突检查，发现冲突时弹出同一份红色警告弹窗，用户可取消或清空后继续部署。

### 普通补丁

`import_patch` 传入 `path`、`slot`、`variant` 和可选的 `password`、`name`。核心层校验目标，入库和启用绑定在同一次索引写入中完成。提权助手接收相同参数，前端成功后重新读取绑定，无需依赖助手返回的 ID。无目标的桌面调用直接拒绝。核心库保留仅入库的接口，供不需要绑定的调用方使用。

`list_available_patches` 列出当前改版尚未绑定的补丁。管理页使用 `bind_patch`、`unbind_patch` 和 `configure_patch` 管理当前改版，三者均传 `slot`、`variant`、`patchId`。重命名使用 `update_patch`，补丁库和引用方共用显示名。旧 `delete_patch` 仅允许移除无绑定的记录，原件改名备份。以上写操作均支持提权重放。

包预检与补丁记录中的 `file_overlay` 为真时，表示该补丁逐文件合成到现有的展开目录。旧索引缺少该字段时按原规则处理。`preview_composition` 返回的 `overridden` 包含实际被覆盖的文件路径，对应的 `files` 项给出胜出层。安装清单和占用检查仍按整张地图或整个模组记录。目标未启用时也会在写入绑定前做兼容性检查。

### 存档隔离

桌面启动时由后端初始化，两种界面模式共用同一份偏好。`save_isolation` 返回 `enabled`、`manage_saves`、`active`、`assignments` 和 `warning`。前端读取时不调用 `set_save_isolation`。只有用户操作开关时才写入选择。启动时备份受阻的提示通过 `take_mount_warnings` 一并送达。已有分组归属或已启用其他战役时，`launch_game` 需要明确的战役槽位，避免从首页误用其他组。

### 战役快捷键

`list_campaign_units` 返回的每个命令用 `button` 标识按钮，`slot` 是首个展示位置，`positions` 保留命令出现的卡页及格位。若 `missing_default` 为真，空的 `key` 代表默认键未知。若返回 `binding_id`，读写玩家档案时使用该条目，否则使用 `按钮/单位`。

可选参数 `mode` 省略时核对战役文件清单，复用已解析的命令卡。传 `preload` 时后台生成相同的缓存，成功返回空数组。传 `refresh` 时跳过两级缓存，重新解析并返回命令卡。首次载入战役库只登记已安装版本，后续导入或覆盖的版本在页面空闲时逐个预读。

`list_hotkey_profiles()` 返回各账号和离线档案。`current` 来自游戏 `Variables.txt` 的 `hotkeyprofile`，同名时首次由玩家明确选择。保存后以 `preferred` 标记所选目录，候选目录集合变化时重新确认。`isolated` 表示该档已建立独立按键配置。

`read_hotkey_profile(path, target?)` 返回 `entries`（共用值）、`bindings`（当前版本改键）、`revision`、`applied`、`can_restore`。读取时 `target` 包含 `slot` 和 `variant_id`。省略它只读取共用值。战役页按关卡默认键、共用档、版本改键、草稿的顺序解析。空串表示显式清空，`null` 表示客户端已移除覆盖。查看其他版本不会应用它的配置。

`scope` 区分同一单位在各关卡的命令卡差异，只供界面定位。混编时还要检查子组、地图、卡页、格位、技能授予和选择传播条件。需要 Tab 切换的技能可以同键。条件或继承不明的条目放入「待核对」。同屏同键的多条命令按组展示。

智能解决只检查所选版本及其依赖和各关卡，保护全局键、快捷施法、手动改键和显式清空的条目。预览应用到草稿后，保存前复查当前版本和共用档。手动改键新增冲突时另行确认。

`update_hotkey_profile(path, changes, expected, target?)` 以共用档快照 `expected` 校验内容。战役写入附带 `target.revision` 和当前版本可识别的专有命令 `target.local_ids`。未启用版本仅保存配置，启用或从弥音启动时切换游戏档中的专有命令。省略 `target` 时编辑共用值。两种写入都返回共用档条目。

`hotkey_defaults()` 返回本机游戏的全局条目及布局变体。界面按游戏默认值、当前档案的 `Suffix` 和 `[Hotkeys]` 覆盖顺序取值，包括显式空值。快捷施法允许与技能共用同一键。

`hotkey_icons(items, slot?, variantId?)` 按请求顺序返回最多 48 个 PNG 数据 URL，缺图返回 `null`。每项含 `kind`（`unit` 或 `button`）、`id` 和可选的来源分组 `group`。省略战役参数时读取原版资源，指定已安装版本时优先查其目录和 MPQ。前端不传资源路径。离开快捷键页调用 `release_hotkey_assets()` 释放索引。

`restore_hotkey_profile(path, expected, target?)` 在战役页携带槽位、版本 ID 和 `revision`，只恢复所选版本上次保存前的专有按键，返回共用档条目。未建立独立配置的旧档仍支持省略 `target` 恢复整档。写入实际热键档前备份并核对原文件，发现过期草稿或无法确认的中断状态时停止覆盖。

## 4 事件通道

| 名字 | 负载 | 发 | 收 |
| --- | --- | --- | --- |
| `update://log` | `string` | settings.rs | `useUpdate` |
| `update://progress` | `{ done, total, percent }` | settings.rs | `useUpdate` |
| `dev://export` | `{ done, total }` | dev.rs | `useDev` |
| `companion://changed` | `CompanionRunning[]` | commands/companion.rs | `useCompanion` |
| `companion://exited` | `CompanionExit` | commands/companion.rs | `useCompanion` |
| `companion://quit-blocked` | `CompanionRunning[]` | lib.rs | `useCompanion` |

命名：`<域>://<事件>`。监听端必须能容忍负载变化（只读需要的字段）。

## 5 新增一条命令要改的地方

1. `src-tauri/src/commands/<域>.rs`：`#[tauri::command(async)]`（**同步命令会占主线程**）。
2. `src-tauri/src/lib.rs` 的 `generate_handler!` 里注册。
3. `ui/src/api/types/bridge.ts`：`LauncherApi` 加方法。
4. `ui/src/api/bridge.ts`：`desktop` 实现（`invoke<T>("命令名", { 参数 })`）。
5. `ui/src/api/demo/*.ts`：演示桩（漏了编译不过）。

改完跑 `python scripts/check-ipc.py`：命令名 / 事件名对不上会直接报错。

- 窗口 label：`main`（主界面）、`companion-<启动代次>`（控制面板）。代次单调递增，PID 只用于显示，避免进程号复用。
- `src-tauri/capabilities/*.json`：**每个窗口一条**。应用自己的命令不需要 capability；
  core / 插件命令需要。面板窗口只拿到拖窗口的权限，窗口操作走 Rust 命令。
- 控制面板外壳 `ui/panel.html` 是**本地页面**，它调的命令收在 `ui/src/api/panelBridge.ts`；
  第三方面板在 iframe 里，跨源拿不到 IPC。`import_package` 返回 `ImportedVariant { variant, warnings }`，覆盖已启用版本时会重新铺盘并返回提示。导航回调允许主窗口外壳 Origin 的精确 `/panel.html`
  与本次已校验的后端 Origin（Wry 不区分顶层与 iframe）；其它导航与新窗口一律拒绝。
  防止第三方页面导航走外壳由 iframe sandbox（不含 `allow-top-navigation`）保证；系统浏览器只通过顶栏显式按钮打开。
