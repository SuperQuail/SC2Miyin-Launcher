# 已发产物静态核验：测试启动器 0.1.0a25 与杀戮际霸战役包

> 核验日期：2026-12-05 · 只读静态分析（未改代码、未提交、未运行 GUI）
> 仓库：`D:/Code/Rust/HSCL`，当前分支 `fix/panel-window-webview2` @ `326ae70`，`main` @ `2498b0b`（0.1.0a26）

## 0. 一句话结论

**存在产物差异，但不是"构建机器不同"这类差异，而是三件事叠加**：

1. 名字里的 `0.1.0a25` 被复用过 —— git tag `v0.1.0a25` 指向 `e5a561e`（2026-12-04 12:37），那棵树里**根本没有 companion 功能**；而 `D:/Code/Rust/temp/miyin-test` 里的测试包是 `v0.1.0a25-13-gc99e385`（同日 23:22）的手工打包，**有** companion 与入口 gating。同一个版本号，两个能力完全不同的产物。
2. 测试 exe **含**入口 gating 修复（`4922d7f` / `278e90a`），**不含** `companion` 回填（`backfill_companions` 至今只在工作区未提交）。
3. 用户导入了哪个包，决定了卡片上有没有入口：内容包没有 `miyin.companion` 指针 → a25 的门控**整块不渲染**入口，与"没有入口"完全一致；开发者的 `library.json` 里恰好是带指针的一体包条目。

---

## 1. 产物清单与包元数据（`python -B` + `zipfile` 只读读取）

| 产物 | 路径 | 字节 | 条目数 |
| --- | --- | --- | --- |
| 测试启动器 | `D:/Code/Rust/temp/miyin-test/SC2Miyin-Launcher-0.1.0a25.zip` | 9,625,752 | **1** |
| 一体包 | `reference/战役与补丁/杀戮际霸/杀戮际霸汉化版/SlayTheStarCraft_v1.3.0/杀戮际霸-1.3.1.zip` | 502,818,804（479.5 MiB） | 11,037 |
| 作废分包 | 同目录 `【已作废·勿导入】杀戮际霸-启动器-1.3.1.zip` | 92,591,293 | 6,772 |
| 内容包 | 同目录 `SlayTheStarCraft-内容包.zip` | 759,007,710 | 4,265 |
| Web 启动器包（附带） | 同目录 `SlayTheStarCraft-Web启动器.zip` | 93,571,278 | 6,803 |

### 1.1 `metadata.json` / `package.json` 关键字段

**测试启动器 zip**：只有 1 个条目 `SC2Miyin-Launcher.exe`（20,019,712 B，zip 内时间 2026-12-04 23:22:42）。没有 `metadata.json` / `package.json`（它不是战役包）。与本地两份构建产物同哈希：

```
38dc4fae343b4b53d9692c9b0858062931efa627fc16534c24d9ce613fc01907  dist/SC2Miyin-Launcher.exe
38dc4fae343b4b53d9692c9b0858062931efa627fc16534c24d9ce613fc01907  target/release/miyin-launcher.exe
```

**一体包 `杀戮际霸-1.3.1.zip`** —— `metadata.json`（668 B）：

```json
{ "name": "杀戮际霸", "campaign": "custom", "version": "1.3.1", "id": "slay-the-starcraft",
  "miyin": { "format": 3,
             "companion": { "version": 1, "manifest": "package.json" },
             "doc": "docs/使用说明.pdf", "tags": ["战役", "控制面板"] } }
```

`package.json`（848 B）关键项：

```json
{ "content": { "root": "." },
  "launcher": { "dir": "launcher", "ui": "launcher/ui/dist" },
  "panel": { "command": ["Runtime/Python/python.exe","-B","launcher/server/bridge.py",
                          "--host","127.0.0.1","--port","{port}","--no-open"],
             "url": "http://127.0.0.1:{port}/", "health": { "path": "/api/health",
             "expect": { "ok": true, "service": { "ready": true } } }, "ready_timeout_ms": 60000 },
  "runtime": { "kind": "portable-python", "root": "Runtime", "required": true },
  "requirements": { "os": ["windows"], "arch": ["x64"], "sc2_min_version": "5.0.0", "network": false } }
```

顶层目录：`Maps/`、`Mods/`、`Payload/`（819 个面板图标，15.1 MB）、`Runtime/`（便携 Python，5917 个文件，162.6 MB）、`launcher/`（31 个 Python 文件）、`docs/`、`metadata.json`、`package.json`、`开始游戏.cmd`。

**作废分包**：`metadata.json` 667 B，同样有 `miyin.companion` v1（`doc` 为 `docs/使用说明.md`）；`package.json` 880 B，`content.root = "content"` 且 `content.allow_empty = true`，`requirements` 与一体包一致。

**内容包 `SlayTheStarCraft-内容包.zip`** —— `metadata.json` 只有 234 B：

```json
{ "name": "杀戮际霸", "version": "1.3.0", "campaign": "custom",
  "description": "Slay the StarCraft 游戏内容（Maps/ArchipelagoCampaign + Mods），用弥音启动器导入后由弥音装进星际争霸 II 目录。" }
```

**没有 `miyin` 字段、没有 `package.json`**，顶层只有 `Maps/` 与 `Mods/`。

**内容对比**：一体化包与内容包的 `Maps/`（83 个文件，`ArchipelagoCampaign`）与 `Mods/`（11 个 `.SC2Mod`：ArchipelagoCore / Patches / Player / PlayerHotS / PlayerLotV / PlayerLotVPrologue / PlayerNCO / PlayerSuper / PlayerWoL / TradeSystem / Triggers）**逐名一致**。一体包 = 内容包 + `launcher/ Runtime/ Payload/ docs/` + companion 指针。

> `SlayTheStarCraft-Web启动器.zip` 顶层是 `SlayTheStarCraft-Web启动器/`，其 `metadata.json` 是构建元数据 `{version, built_at, files, bytes}`，**不是**包元数据，不能当战役包导入。

---

## 2. 测试 exe 内嵌的是哪一版前端

### 2.1 为什么直接搜中文搜不到（方法上的坑）

`strings` / 字节搜索 `进入自定义启动器` 在 exe 里命中 **0** 次。原因不是没有，而是 **tauri-codegen 把 `ui/dist` 用 brotli 压缩后写进二进制**：`tauri-codegen-2.6.3/src/embedded_assets.rs:288-299`（release 用 `quality = 9`），`Cargo.lock` 里有 `brotli 8.0.4`（`src-tauri/Cargo.toml:32` 的 `tauri` 用默认 features，含 `compression`）。

资产**键**仍是明文（`tauri-utils-2.9.3/src/assets.rs:30 pub struct AssetKey(String)`），所以正确的做法是：先按明文键定位，再在键后解 brotli。

### 2.2 实际提取结果

| 资产键（exe 内偏移） | 处理 | 结果 |
| --- | --- | --- |
| `/assets/main-DUpCuTq2.js`（9,402,458） | 键后 24 字节（9,402,482）起 brotli 解压 | 1,115,730 B，sha256 `eee5d83fdf3396787c0e5a644f8b7de34c402280622f69f8a6c97f9acd138ec3` |
| `ui/dist/assets/main-DUpCuTq2.js`（本地） | — | 1,115,730 B，**同 sha256** |
| `/assets/panel-B9E_Xm1d.js`（10,838,297） | 压缩流（10,838,308）逐字节比对 | 与本地 dist 同文件完全一致 |
| `/assets/window-DhrtFeO1.js`（11,151,884） / `/assets/core-BJMC8GtX.js`（11,154,901） | 同上 | 完全一致 |
| `/assets/main-DoVOTwG3.css`（12,370,303）、`ide-D-KS6syp.js`、`pdf.worker.min-CjEcRF4W.mjs` | 键存在 | 文件名为 Vite 内容哈希，与本地 dist 同名 |

（小文件能逐字节复现、大文件因 Rust 编码器分块策略不同无法逐字节复现压缩流，因此大文件改用"**解 exe 里的流**再与本地比 sha256"的办法，见第一行。）

### 2.3 内嵌前端里有什么

对解出来的 1,115,730 B 文本检索：

| 字面量 | 次数 |
| --- | --- |
| `进入自定义启动器` | 1 |
| `回到自定义启动器` | 1 |
| `这个版本没有自带控制面板` | 1 |
| `先启用该版本，再进入控制面板` | 1 |
| `进入浏览器控制面板` | 1 |
| `控制面板不可用不会阻止战役内容导入` | 1 |

门控片段的压缩后原文（单行）：

```js
…children:S}),t&&t.companion&&(0,V.jsxs)(`div`,{className:`variant__companion`,children:[
 (0,V.jsx)(H,{variant:`tonal`,disabled:!n,title:Qc(t,n),onClick:…,
   children:u?`回到自定义启动器`:`进入自定义启动器`}),…
```

即：**`variant.companion` 为假时整块入口不渲染**，`disabled:!n` 表示"未启用该版本时按钮禁用"。对应源码 `ui/src/react/components/VariantCard.tsx:135-141`：`{variant && variant.companion && (` 由 `4922d7f` 引入，`278e90a` 把 `disabled={!active}` 定稿。

### 2.4 结论

exe 内嵌的前端 = 本地 `ui/dist`（`BUILD-INFO.txt`：`build=2026-12-04T15:19:27.813Z`，`mode=user`），即 **`278e90a`（22:14）之后、`c99e385`（23:22）之前** 的 UI 源码状态 —— 在 `278e90a..c99e385` 之间 `ui/` 只有 `8d5b5b7` 动过 `tauri.conf.json`（CSP），没有任何 `ui/src` 提交，工作区 `ui/` 也是干净的。

---

## 3. 该 exe 对应哪个提交，是否含两项修复

### 3.1 对应关系（三条独立证据一致）

| 证据 | 值 |
| --- | --- |
| PE `TimeDateStamp` | 1796397761 → **2026-12-04T15:22:41Z**（23:22:41 +08） |
| `target/release/miyin-launcher.exe` mtime / `dist/` 同名文件 mtime | 23:22:41.46 / 23:22:41.99 |
| zip 内条目时间 | 2026-12-04 23:22:42 |
| 内嵌前端构建时间 | 2026-12-04T15:19:27Z（`ui/dist/BUILD-INFO.txt`） |
| 内嵌版本串 | `0.1.0-alpha.25` ×2（偏移 9,362,125 / 12,564,104）；`0.1.0-alpha.26` **0** 次 |
| 相邻提交 | `c99e385` 2026-12-04 23:22:43（a25）；`2498b0b` 23:26:20（升 a26）；`git describe c99e385` = `v0.1.0a25-13-gc99e385` |

→ **exe = 工作区在 `c99e385` 时刻的树（0.1.0a25+13）**，比 tag `v0.1.0a25` 晚 13 个提交，比 a26 早 4 分钟。

### 3.2 两项修复在不在

| 修复 | 提交 | 在 exe 里？ | 证据 |
| --- | --- | --- | --- |
| 入口 gating（无面板不显示入口） | `4922d7f`（22:01） | **在** | §2.3 解出的 `t&&t.companion&&` |
| 入口不静默禁用 + 失败可见 | `278e90a`（22:14） | **在** | `disabled:!n`（只按 active 禁用） |
| companion 回填 `backfill_companions` | **未提交** | **不在** | 见下 |

```
$ git blame -L 160,200 crates/miyin-core/src/library/mod.rs
174) 0000000 (Not Committed Yet 2026-12-05 …)  // 旧索引里没有面板指针（老版本导入，或导入时预检没拿到）：
175) 0000000 (Not Committed Yet …)               // 按版本目录的 metadata.json 补回来，否则卡片上永远不出现「进入自定义启动器」。
178) 0000000 (Not Committed Yet …)               self.backfill_companions(&mut index);
…   0000000 (Not Committed Yet …)  fn backfill_companions(&self, index: &mut LibraryIndex) { … }

$ git show c99e385:crates/miyin-core/src/library/mod.rs | grep -c companion
1                      # 只有第 90 行一处注释，没有回填
```

`git status` 同时显示 `M crates/miyin-core/src/library/mod.rs`、`M crates/miyin-core/src/archive.rs`、`M src-tauri/src/sevenzip.rs` 等 7 个文件未提交。

**为什么这会致命**：门控读的是 `variant.companion`（`crates/miyin-core/src/library/model.rs:99-101`，`#[serde(default)]`）。旧 `library.json` 里没有这个字段 → 反序列化成 `None` → `VariantCard.tsx:136` 不渲染入口。回填是本该在"读索引"时按版本目录的 `metadata.json` 补回来的那一步；没它，老记录**永远**没有入口。

### 3.3 保留说明（推断，非事实）

`Cargo.toml [profile.release]` 有 `strip = true`，符号已剥离，无法从二进制证明最后 2 秒那个提交（`c99e385`：面板窗口继承主窗口 `additionalBrowserArgs`）的代码在不在。按时间只能推断"构建完成于提交前 2 秒，应当是先跑通再提交"。这条对"没有入口"这个症状没有影响，不影响上面的结论。

---

## 4. 导入内容包会发生什么？与"没有入口"是否一致

**一致，而且是完全一致 —— 不是灰按钮，是整块不存在。** 代码链路：

1. 内容包 `metadata.json` 没有 `miyin` 键 → `crates/miyin-core/src/campaign/metadata.rs:310-313` 的 `Metadata::companion()` 返回 `None`；
2. → `crates/miyin-core/src/campaign/package/declared.rs:174` 的 `declared_companion` 为 `None`；
3. → `crates/miyin-core/src/campaign/package/companion.rs:26` 直接返回 `{ extension: None, content_root: None, issue: None }`（**连告警都没有**）；
4. → `crates/miyin-core/src/library/store.rs:234` 把 `None` 写进版本的 `companion`；
5. → `ui/src/react/components/VariantCard.tsx:136` `variant.companion` 为假，整个 `variant__companion` 块不渲染。

对比 `4922d7f` 之前（`3f25b5c`..`8d5b5b7`）：入口**无条件渲染**，禁用并在 title 里给理由（`这个版本没有自带控制面板`，`VariantCard.tsx:31`）。所以对用户来说，升级到 a25 之后的感觉就是"入口没了、也没说为什么"——而提示文案其实还在包里，只是按钮被隐藏后 title 也无处附着。

内容包本身的定位是"只装内容"（其 description 原文：*"用弥音启动器导入后由弥音装进星际争霸 II 目录"*），它从来就没有控制面板；**它不该产生入口**。真正的问题是：这种"没有面板"的状态和"装错了包"在界面上**完全不可区分**。

---

## 5. 开发者本机为什么没事（实证）

开发机的数据根在 `D:/Game/BLZ/miyin_launcher_data`（`library.json` mtime 2026-12-05 00:00）。只读解析结果：

| 槽位 | 版本 id | 导入来源 `source` | 导入时间 | `companion` | 目录内容 |
| --- | --- | --- | --- | --- | --- |
| custom | 杀戮际霸 | `杀戮际霸-1.3.1.zip` | 2026-12-05T00:00:53 | **v1 / package.json** | `Maps Mods Payload Runtime launcher docs metadata.json package.json 开始游戏.cmd .miyin-data` |
| custom | 杀戮际霸汉化版 | `杀戮际霸汉化版.zip` | 2026-12-04T12:29:20 | `None` | 只有 `Maps Mods slaythestracraft启动器` |

也就是说：**同一个 exe、同一台机器，两张卡片分别是"有入口"和"没入口"**。开发者"没事"是因为 00:00:53 那次导入用的是带 companion 的一体包；12:29:20 那次（早于 companion 上线的 21:39）留下的是没有指针的老记录。

老记录的类型还分两种：

- **目录里有 `metadata.json`（后来才换成一体的老记录）**：回填能救（装上带 `backfill_companions` 的版本即可），这就是未提交那段改动要解决的问题；
- **目录里没有 `metadata.json`（内容包/旧汉化包）**：回填也救不了 —— `read_extension` 读不到指针，只能**重新导入带 companion 的一体包**。

---

## 6. 版本号被复用：同一个 "0.1.0a25" 两个产物

```
$ git log -1 --pretty='%H %ad %s' --date=iso v0.1.0a25
e5a561eb00e14d82557437fcf7dfc9b88e8a0fe9 2026-12-04 12:37:11 +0800 feat(ui): 导入显示安装进度条，修复大包导入卡顿 (#63)

$ git ls-tree -r --name-only v0.1.0a25 | grep -c companion
0
$ git grep -c 进入自定义启动器 v0.1.0a25 -- ui/src
（无）
```

- tag `v0.1.0a25` = `e5a561e`（12:37）：**companion 一行代码都没有**，任何战役都不会有入口；
- 测试包 exe 自报 `0.1.0-alpha.25`，内容 = `c99e385`（23:22，a25+13）：有 companion、有门控、**无回填**；
- 版本号在 `e5a561e` 之后 12 个提交里没有推进（`3c6e789` 22:14 还在"版本恢复为 0.1.0a25（git 恢复时被覆盖回 a24）"），直到 `2498b0b` 23:26 才升 a26。

**后果**：谁能拿到哪个 a25，看到的界面完全不同。"用户报的问题"和"开发者看到的现象"完全可能来自两份不同能力的 exe。

另外，**这个测试包不是 CI 产物**：`.github/workflows/release.yml` 打的是 `SC2Miyin-Launcher-<version>-win64.zip`，内含 `SC2Miyin-Launcher.exe` + `docs/使用说明.txt`；而测试包文件名没有 `-win64`、zip 里只有 1 个条目（只有 exe），是手工压的。

---

## 7. 判定树：用户"没有入口"的三种可能

| # | 用户拿到的东西 | 现象 | 是否有救 | 判定依据 |
| --- | --- | --- | --- | --- |
| A | 导入的是 **内容包**（`SlayTheStarCraft-内容包.zip`，无 `miyin`） | 卡片上**没有**`进入自定义启动器`整块 | 需重新导入一体包 | §4；开发机 `杀戮际霸汉化版` 条目同型 |
| B | 导入的是**一体包**，但库记录早于 companion 上线（12-04 21:39 前） | 同上 | 目录里有 `metadata.json` 则待回填版本可救；否则重新导入 | §3.2、§5 |
| C | 装的是 **tag v0.1.0a25**（GitHub Release）而不是这个测试包 | 任何战役都**没有** control panel 功能 | 换这个测试包/a26 | §6 |

三者都与"没有入口"一致；A 与 B 在这个测试 exe 上表现完全相同（整块不渲染），C 连代码都没有。

---

## 8. 复现命令（只读，可直接跑）

```bash
# 1) 三个 zip 的元数据
python -B - <<'PY'
import zipfile,json
for p,want in [(r"D:/Code/Rust/HSCL/reference/战役与补丁/杀戮际霸/杀戮际霸汉化版/SlayTheStarCraft_v1.3.0/杀戮际霸-1.3.1.zip","metadata.json"),
               (r"…/SlayTheStarCraft-内容包.zip","metadata.json")]:
    z=zipfile.ZipFile(p); print(p, len(z.infolist())); print(z.read(want).decode("utf-8-sig")[:600])
PY

# 2) 从 exe 里取出内嵌前端并检索（Node 自带 brotli）
node -e "const fs=require('fs'),z=require('zlib');const e=fs.readFileSync('D:/Code/Rust/temp/miyin-test/SC2Miyin-Launcher.exe');
const k=e.indexOf(Buffer.from('/assets/main-DUpCuTq2.js'));const s=z.brotliDecompressSync(e.subarray(k+24,k+24+500000));
console.log(s.length, require('crypto').createHash('sha256').update(s).digest('hex'));
const t=s.toString(); console.log(t.includes('进入自定义启动器'), t.includes('回到自定义启动器'));"

# 3) 版本对应
git -C D:/Code/Rust/HSCL describe --tags c99e385      # v0.1.0a25-13-gc99e385
git -C D:/Code/Rust/HSCL log -1 --date=iso v0.1.0a25  # e5a561e 12:37

# 4) 回填在不在
git -C D:/Code/Rust/HSCL blame -L 170,200 crates/miyin-core/src/library/mod.rs   # 0000000 Not Committed Yet
git -C D:/Code/Rust/HSCL show c99e385:crates/miyin-core/src/library/mod.rs | grep -c companion   # 1
```

---

## 9. 不确定项与边界

1. **无法静态确定用户到底导入了哪个 zip**：只能给判定树（§7）。开发机 `library.json` 只作参照，不是用户数据。
2. **`strip = true`**：不能从二进制证明 `c99e385` 的窗口参数修复在不在（§3.3）；也不影响"没有入口"的结论。
3. 只读核验，未运行 GUI，未触发导入；"重复导入是否覆盖"等运行时行为未验证。
4. 开发机数据 `D:/Game/BLZ/miyin_launcher_data/library.json` 只做了只读解析，未改动。
