# 「进入自定义启动器」入口不显示的静态归因

> 分析对象：D:/Code/Rust/HSCL（分支 `fix/panel-window-webview2`，HEAD `326ae70`）
> 参考包：`reference/战役与补丁/杀戮际霸/杀戮际霸汉化版/SlayTheStarCraft_v1.3.0/杀戮际霸-1.3.1.zip`
> 方法：只读源码、git 历史、构建产物（含 dist exe 内嵌资源名比对）。**未运行 GUI、未运行前端测试、未改动任何代码。**
> 结论口径：文档与代码冲突时以代码为准；凡推断均标注「推断」。

---

## 0. 结论摘要（根因排序）

| 序 | 根因 | 是否已用证据确认 |
| --- | --- | --- |
| 1 | 用户手上的构建早于 `63c0241`（2026-12-04 21:39）——即发布态 `v0.1.0a25` 及更早：后端不写 `companion`，前端也没有这段渲染代码。 | 已确认（标签树内无该字段、无该文案） |
| 2 | 记录是旧的（旧构建导入，或包本身无指针）。**没有任何已构建/已发布的 exe 会回填 `companion`**；回填只存在于未提交的工作区。 | 已确认（`git log --all -S backfill_companions` 为空） |
| 3 | 包的 `metadata.json` 不在压缩包**根**（重打包多套一层目录）或该 JSON 解析失败：只报**警告**，指针静默丢失，内容仍照常装成功。 | 已确认（`declared.rs:78-81`、`117-130`、`208-214`；`mod.rs:326`） |
| 次 | 两个启动器实例共用同一数据根时，早于 `63c0241` 的 exe 读入再保存索引会把 `companion` 字段**抹掉**（serde 忽略未知字段，保存时不再写回）。 | 代码确认，未实测 |

**一句话自查**：打开数据根下的 `library.json`，找到该版本那一条——**没有 `companion` 键**，说明记录由旧构建写入（换新构建后必须**重新导入**一次）；**键在但值为 `null`**，说明包内 `metadata.json` 不在压缩包根或没写 `miyin.companion`。

> 注意：装了带回填的构建之后，卡片会重新出现，但 `library.json` 里仍可能没有该字段——回填只改内存，下一次写索引才落盘（`library/mod.rs:176-178` 的 `shortcut` 注释）。所以自查要在**未装回填构建的机器**上做，或接受「键缺失」与「卡片显示」并存。

---

## 1. 包本身没有指针：是否属于预期

**属于预期，但用户无法从界面区分三种情况。**

- 代码：`crates/miyin-core/src/campaign/package/companion.rs:26-32`——元数据未声明 `miyin.companion` 时直接返回 `extension: None`。
- 文档：`docs/companion-launcher.md:14`「没有 `miyin.companion` 的普通包照常导入和激活，只是没有控制面板入口」。
- UI：`ui/src/react/components/VariantCard.tsx:136` 的整个入口块以 `variant.companion` 为唯一条件，`null` 时**整块不渲染**；本应解释这一点的 `companionHint()`（同文件 :31「这个版本没有自带控制面板」）因此**永远不会显示**（仅在该块内部被调用，是死代码）。

三种子情况分别判定：

| 子情况 | 实际结果 | 判定 |
| --- | --- | --- |
| 旧内容包（`metadata.json` 无 `miyin` 扩展） | 不显示入口 | 预期 |
| 只带面板的包（只有 `launcher/`，无 `Maps`/`Mods`） | 命中 `NO_CONTENT`（`package/mod.rs:179-184`，级别 `broken`）→ `installable=false` → 导入直接报错，**根本不会有卡片** | 预期，但不是「不显示」而是「导不进来」 |
| 改名前的旧包（`campaign=custom` 但无 `miyin.companion`） | 不显示入口 | 预期 |

开发者本机库里就有一条这样的真实样本：`<数据根>/campaigns/custom/杀戮际霸汉化版/` 目录下**没有** `metadata.json`、没有 `package.json`（只读探测输出 `dir=true, meta=false, pkg=false`），因此该记录的 `companion` 为 `null` 是正确的；同槽位另有一条 `杀戮际霸`（12-05 00:00 导入）记录带 `{"version":1,"manifest":"package.json"}`。**用户很可能看的就是同名的那条旧记录。**

---

## 2. `campaign/package/companion.rs` 全分支判定：预检失败**不会**把指针置为 `None`

先纠正任务里的一个前提：**静态预检失败时 `inspection.companion` 仍然是 `Some`**。所有不可用分支都走 `unavailable()`（`companion.rs:175-188`），它只写 `extension.error` 并把 `issue` 记入问题清单，`extension` 原样返回。因此这些分支**不会**导致「入口消失」，而是「入口在、点下去会失败」。

| # | 分支 | 行号 | `extension` | 问题级别 | 入口是否显示 |
| --- | --- | --- | --- | --- | --- |
| 1 | 元数据未声明指针（唯一返回 None 的分支） | 26-32 | **None** | — | 不显示 |
| 2 | `version != 1`（契约不支持） | 33-50 | Some+error | warning `COMPANION_VERSION_UNSUPPORTED` | 显示（带原因文案） |
| 3 | 清单路径不安全 | 52-59 | Some+error | warning `COMPANION_UNAVAILABLE` | 显示 |
| 4 | 包内找不到清单 | 64-74 | Some+error | warning | 显示 |
| 5 | 清单读不出（压缩包损坏） | 75-79 | Some+error | warning | 显示 |
| 6 | `content.root` 非法/越界 | 87-102 | Some+error | **broken** | 不显示——导入被整体拒绝 |
| 7 | 清单缺 `content.root` | 104-117 | Some+error | **broken** | 同上 |
| 8 | 清单不是合法 JSON | 119-132 | Some+error | **broken** | 同上 |
| 9 | `parse_manifest` 失败（结构不合 v1） | 135-147 | Some+error | warning | 显示 |
| 10 | `validate_manifest` 失败（UI 缺 index.html / runtime 缺失 / `requirements.os` 不符 / command[0] 不存在） | 161-166 | Some+error | warning | 显示 |
| 11 | 全部通过 | 168-172 | Some（无 error） | — | 显示 |

6–8 之所以「整包拒绝」，是因为 `something broken` 会让 `installable=false`（`package/types.rs:199-203`、`package/mod.rs:212-214`），导入命令在 `library/store.rs:77-85` 直接返回 `PackageRejected`。这与文档「`content.root` 是安装事实，缺失/非法会阻断安装」一致（`docs/companion-launcher.md:14`），属预期。

### 那么「哪些只该是警告、实际却把指针吞掉」？

真正吞掉指针的位置**不在** `companion.rs`，而在它**上游的元数据定位**：

1. `crates/miyin-core/src/campaign/package/declared.rs:78-81`——只认**压缩包根目录**下名为 `metadata.json`/`Metadata.json` 的条目；子目录里的同名文件一律不用，只报一条 `NESTED_METADATA_JSON` 警告（同文件 `117-130`），随后 `declared.companion` 保持 `None`（`declared.rs:148`、`174`、`289`）。
2. 同一个兜底只在**已经读不通**时才重读：`package/mod.rs:326` `if path.is_dir() || !inspection.has_blocking_issue() { return } `。而「多套一层目录但地图齐全」的包通常**没有**阻断级问题（只有 `CAMPAIGN_UNKNOWN` 这类警告），于是不会触发重读，指针就永久丢失，安装却成功。
3. `declared.rs:208-215`——`metadata.json` 解析失败只报 `BAD_METADATA_JSON` 警告，`declared_companion` 仍是 `None`，包照装（名称退回压缩包文件名）。
4. `package/types.rs:210-226` `unusable()` 里硬编码 `companion: None`：读不了压缩包（`NOT_AN_ARCHIVE`）与加密包首轮（`PASSWORD_REQUIRED`）走这里。加密包属正常两段式流程（填密码后二次预检会重新拿到指针），不算缺陷。

换言之：**「预检不可用」是可见的（带错误文案），「元数据没被当作元数据」才是静默的。** 后者正是根因 3 的机制。

---

## 3. 用户装的 exe 是否含回填逻辑

### 结论

**任何已构建或已发布的 exe 都不含回填。** 回填函数 `Library::backfill_companions` 只存在于当前**未提交**的工作区改动中。

### 证据与判定方法（三层，可复用）

1. **仓库历史**：`git log --all --oneline -S 'backfill_companions' -- crates/` 输出为空；`git status --porcelain` 显示 `M crates/miyin-core/src/library/mod.rs`，`git diff` 里才有该函数（工作区 `mod.rs:188-200`）。提交 `63c0241`（2026-12-04 21:39，`feat(companion): 面板进程与更新不丢档`）只加了「导入时写入」与卡片入口，没有迁移逻辑。
2. **二进制 Rust 字面量**：`dist/SC2Miyin-Launcher.exe`（20,019,712 字节）内
   - `backfill_companions` 出现 **0** 次；
   - `companion_open` 1 次、`COMPANION_UNAVAILABLE` 1 次、`COMPANION_CONTENT_ROOT` 1 次（后端确实带面板预检与命令）。
3. **内嵌前端判定（关键技巧）**：Tauri 把内嵌资源**路径名以明文**写进二进制，只有内容被压缩。因此可用「资源名比对」判断某个 exe 里到底是哪一版前端：
   - exe 内命中 `main-DUpCuTq2.js`、`main-DoVOTwG3.css`、`core-BJMC8GtX.js`、`panel-B9E_Xm1d.js`、`window-DhrtFeO1.js`、`BUILD-INFO.txt` 各 1 次；
   - `ui/dist/assets/` 下正是这些文件名（构建时间 2026-12-04 23:19，`ui/dist/BUILD-INFO.txt`：`build=2026-12-04T15:19:27.813Z`）；
   - 而 `ui/dist/assets/main-DUpCuTq2.js` 内含 `进入自定义启动器`、`variant__companion`、`这个版本没有自带控制面板` 各 1 次。
   → **本地 dist 这个 exe 的前端是含入口的**（这也解释了「开发者本机复现不出来」）。
4. **版本号不可信**：该 exe 内只有 `0.1.0-alpha.25`，但它晚于 `63c0241`——因为版本号提交 `2498b0b`（alpha.26）发生在 23:26，而 exe 构建于 23:22。**拿版本号判断「有没有面板功能」会判断错。**

### 时间线（git 输出）

| 时间（+08:00） | 事件 |
| --- | --- |
| 2026-12-04 12:37 | 标签 `v0.1.0a25` = `e5a561e`；此时 `model.rs`/`store.rs`/`types.rs` 里 **grep 不到 companion**，UI 也没有 |
| 2026-12-04 21:39 | `63c0241` 引入 `Variant.companion`（`model.rs:101`）、导入写入（`store.rs:234`）、预检、卡片入口 |
| 2026-12-04 23:19 / 23:22 | `ui/dist` 构建 / `dist/SC2Miyin-Launcher.exe` 构建（有入口、无回填，版本串仍是 alpha.25） |
| 2026-12-04 23:26 | `2498b0b` 版本号升到 `0.1.0-alpha.26`（本地**没有** `v0.1.0a26` 标签） |
| 2026-12-04 23:52 | 当前 HEAD `326ae70`，比 main 多 2 个提交（测试与 Linux 修复） |

> 佐证：`docs/release-notes/v0.1.0a26.md:10`「没有自带控制面板的版本不再显示「进入自定义启动器」入口」——说明**入口本身就是 a26 才发布的**。若用户手上是最新公开测试版 `v0.1.0a25`（12:37 的标签），则整条链路都不存在，症状必然出现，且与包无关。
> 局限：本机网络不通（`git ls-remote` 报 `Failed to connect to github.com:443 over proxy`），**无法确认 a26 是否已发布**。若已发布，则根因 1 不成立，应落到根因 2/3。

---

## 4. 序列化链路：字段名没有错位，旧索引缺失即 `None`

链路：`Variant`（`library/model.rs:19-102`）→ `SlotView { variants }`（`library/slot.rs:19-39`）→ Tauri 命令 `list_slots`（`src-tauri/src/commands/campaign.rs:58-60`，直接 `state.library.slots(...)`）→ 前端桥 `invoke<SlotView[]>("list_slots")`（`ui/src/api/bridge.ts:79`）→ `ui/src/api/types/campaign.ts:33-68`。

- **无任何 `rename_all`**：`Variant`、`SlotView`、`CompanionExtension` 都是默认的 snake_case；前端类型同样写 snake_case，且 `CompanionInfo`（`campaign.ts:63-68`）的 `version`/`manifest`/`error` 与 Rust 侧 `schema.rs:7-17` 一致。**不存在 camelCase 错位。**
- 唯一的 camelCase 包装是 `ImportedVariant`（`library/import_installed.rs:14`）——它只改自身两个字段，嵌套的 `Variant` 字段名不受影响；而且 `import_package` 的返回值前端并不拿它当卡片数据（卡片数据来自 `list_slots`）。
- `slots()` 把 `slot.variants` **原样搬进** `SlotView`（`library/mod.rs:247`），不重建、不过滤，所以「导入写进去的值」与「界面拿到的值」之间没有转换环节。
- 旧 `library.json` 载入：`companion` 带 `#[serde(default)]`（`model.rs:100`），缺失即为 `None`，不报错。**没有任何迁移**（`migrate_index` 只处理 v1→v2 的补丁绑定，`model.rs:321-324`）。
- 反向风险：`Variant` **没有** `deny_unknown_fields`，早于 `63c0241` 的 exe 能正常读入含 `companion` 的索引，但它保存时按自己的结构序列化，字段就消失了。数据根按设计是**全机共用**（AGENTS.md §14.1「绿色版可以拷好几份…共用一份战役库」），因此「新 exe 写好、旧 exe 一开一存就抹掉」是现实路径（**未实测**）。

---

## 5. UI 侧还有没有别的 gating

**只有一处**，其余推测均不成立。

| 检查项 | 结论 | 证据 |
| --- | --- | --- |
| 卡片入口条件 | 仅 `variant && variant.companion` | `ui/src/react/components/VariantCard.tsx:136` |
| 「custom 视图」与「slot-menu」两处用法 | 两处都传齐了 `onCompanion` / `onCompanionBrowser` / `onCompanionStop` | `views/custom/CustomView.tsx:209-219`、`views/campaigns/SlotMenu.tsx:254-261` |
| `SortableCard` 是否吞 props | **它没有被任何地方使用**（全仓仅自身文件命中），拖动排序目前是直接铺卡片 | `grep SortableCard ui/src` 只命中 `SortableCard.tsx` 与 `sortable.css` |
| 按钮禁用条件 | 只按 `active` 禁用，**不按预检错误禁用** | `VariantCard.tsx:140`、`:152`；`ui/Button.tsx:39` `disabled={disabled \|\| loading}` |
| 错误原因是否可见 | 可见，但只在入口块内部渲染 | `VariantCard.tsx:162` |

由此可得一个与文档/测试不一致的点：

- `ui/src/react/components/VariantCard.test.tsx:75-83` 断言「静态预检失败时两个入口都被禁用」，但实现只按 `active` 禁用（该测试挂载时 `active: true`）。**按现有实现该断言不成立**——说明这块最近改过（对应提交 `278e90a`「控制面板入口不再静默禁用，失败要能看见原因」）。未运行前端测试，此处只作代码对照。
- 实际后果：预检失败的版本（`companion.error` 有值）入口**仍可点**，点击后由 `companion::load_manifest` 拒绝：`crates/miyin-core/src/companion/manifest.rs:63-70`「面板静态预检未通过：…」。这与「入口消失」不是同一现象，排查时不要混为一谈。

---

## 6. 逐路径可行性总判定

| 路径 | 是否可能造成「卡片无入口」 | 判定 |
| --- | --- | --- |
| 包无 `miyin.companion`（旧包/改名前旧包） | 是 | 预期行为；用户无法区分，属体验缺口 |
| 只带面板的包 | 否 | 命中 `NO_CONTENT`，导入即失败，不产生卡片 |
| `metadata.json` 不在包根 | **是** | 静默：仅 `NESTED_METADATA_JSON` 警告，指针为 `None` |
| `metadata.json` 解析失败 | **是** | 静默：仅 `BAD_METADATA_JSON` 警告 |
| CCM `metadata.txt` 包 | 是 | 该格式无处声明指针（只有标准 JSON 分支赋 `declared_companion`，`declared.rs:174`） |
| `companion.version` 不支持 / 清单缺 / UI 缺 index.html / runtime 缺失 / `requirements.os` 不符 | 否 | `companion.rs` 一律 `Some+error`：入口显示并带原因（`validate_manifest` 见 `validation.rs:17-61`） |
| `content.root` 缺失/非法、清单非 JSON | 否 | `broken` → 整包拒绝导入（`store.rs:77-85`） |
| 加密包首轮预检 | 否 | `needs_password`，填密码后二次预检 |
| 导入用旧 exe（早于 `63c0241`） | **是** | 后端根本不写该字段（a25 树内无 `companion`） |
| 旧记录 + 新 exe | **是** | 无迁移；回填仅在未提交工作区 |
| 新 exe 写入后被旧 exe 存盘 | **是**（推断） | serde 忽略未知字段，保存即丢 |
| 字段名/camelCase 错位 | 否 | 全链路 snake_case，无 rename |
| `SortableCard` 吞 props | 否 | 该组件未被使用 |
| 前端旧、后端新（只更新一端） | **是** | 可用内嵌资源名比对判定（见 §3 方法 3） |

---

## 7. 建议的自查与复现步骤（不改代码）

1. **看记录**：打开 `<数据根>/library.json`（默认 `<星际争霸安装目录同级>/miyin_launcher_data/`，可在设置页确认），找到该版本，检查是否有 `"companion"` 键：
   - 无该键 → 记录早于 `63c0241`，或由旧 exe 写入 → **用含该功能的构建重新导入一次**（覆盖更新会写回指针）。
   - 键在、值为 `null` → 包内 `metadata.json` 不在压缩包**根**、或没写 `miyin.companion`。
2. **看包的形状**：用任意压缩软件打开包，确认 `metadata.json` 与 `package.json` 都在**最外层**；若外面还套了一层目录，即为根因 3。
3. **看 exe**：设置页显示的启动器版本不足以判断（本地构建会显示 `0.1.0a25` 却已含该功能）。可靠办法是按 §3 方法 3 比对：`ui/dist/assets/` 里 `main-*.js` 的文件名是否出现在 exe 中；或直接以「重新导入后是否出现入口」为准。
4. **确认新版是否真的发布**：`v0.1.0a26` 才有入口相关修复（`docs/release-notes/v0.1.0a26.md:10`）；`v0.1.0a25` 的源码树里没有这条链路。

---

## 8. 未验证与风险

- **未运行 GUI、未运行 `cargo test` / `pnpm test`**（任务约束为静态分析），因此「UI 测试与实现不一致」只作代码对照，未确认其当前是红是绿。
- **本机无外网**（代理 127.0.0.1:7897 未监听），无法确认 GitHub 上最新预发行标签与 `dist/` 是否同源；根因 1 的成立与否取决于用户实际拿到的是 `v0.1.0a25` 还是 a26 之后的构建。
- 无法访问用户机器，故「用户那条记录到底有没有 `companion` 键」只能由用户按 §7 自查；本报告的排序基于「a25 及更早的发布态缺整条链路」这一已证事实。
- 「旧 exe 保存索引会抹掉 `companion`」为代码推断（serde 默认忽略未知字段 + 按自身结构序列化），未做端到端实测。
