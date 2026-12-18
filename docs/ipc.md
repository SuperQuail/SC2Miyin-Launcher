# 前后端契约（IPC）

> 前端 `ui/src/api/` ↔ 桌面壳 `src-tauri/src/commands/`。
> 本文只写**约定**；命令清单以代码为准，一致性由 `scripts/check-ipc.py` 检查。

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

### 战役快捷键

`list_campaign_units` 返回的每个命令用 `button` 标识按钮，`slot` 是首个展示位置，`positions` 保留命令出现的卡页及格位。若 `missing_default` 为真，空的 `key` 代表默认键未知。若返回 `binding_id`，读写玩家档案时使用该条目，否则使用 `按钮/单位`。

战役页用玩家档案及当前草稿覆盖默认键，检查同一单位、同一张卡不同格位的主键和备用键。共用条目或同一非空 `hotkey_set` 的按钮之间不报冲突。保存前仅确认新增的冲突，取消时保留草稿。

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
