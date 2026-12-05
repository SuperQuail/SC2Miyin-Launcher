# 内置 7-Zip 回归分析：`extract_into` 丢失建父目录

> 分析方式：只读代码、git 历史与发布说明；未修改任何源码、未提交、未运行 GUI。
> 行号分两种：**HEAD 行号**指提交 `67dd511`（主线，v0.1.0a22–a25 同源）中的位置；
> **工作区行号**指未提交的修复所在的 `src-tauri/src/sevenzip.rs`（702 行）。
> 基线：分支 `fix/panel-window-webview2`，HEAD `326ae70`，工作区 7 个文件有未提交改动。

---

## 0. 结论摘要

| 问题 | 结论 | 证据 |
| --- | --- | --- |
| 谁删掉了建父目录 | `8d3bdef`「refactor(core): 统一数据落盘，临时文件只进 temp」，经 PR #57 squash 成 `67dd511` | `git log --all -S 'create_dir_all(parent)'` |
| 从哪个版本开始坏 | 首个带缺陷的**发布版**是 `v0.1.0a22`（`05dc843`）；`v0.1.0a15`–`v0.1.0a19` 正常；a20/a21 无 tag | 逐 tag `grep create_dir_all` |
| 为什么还有用户正常 | 老版本在 `%LOCALAPPDATA%\net.miyin.launcher\tools\7zip-2605` 留下的**完整副本 + .ready** 让 `extract_into` 一个字节都不写 | HEAD `sevenzip.rs:136-144` |
| 修复够不够 | 根因已堵；另加「重解一次」「7z i 自检」「提权助手重新准备」；仍留四处风险（§5.3） | 工作区 `sevenzip.rs:195-267` |

故障链：内嵌资产第 7 项是 `Lang/zh-cn.txt`（HEAD `sevenzip.rs:76-79`，全表最后一项）→
`std::fs::write` 不会替调用方建目录 → `Lang` 子目录不存在 → 写入返回 NotFound →
`extract_into` 整体失败 → 两个候选目录全失败 → `MIYIN_7Z` 从未设置 →
`archive::program()` 只认 `MIYIN_7Z`（`crates/miyin-core/src/archive.rs:42-50`）→
报「没有拿到内置 7-Zip 的路径」。用户口中的「内置 7-Zip 不可用」出自
`v0.1.0a22` 发行说明「移除」一节（`docs/release-notes/v0.1.0a22.md`）。

---

## 1. 具体提交与 diff（问题 1）

### 1.1 定位命令与输出

~~~text
$ git log --oneline -S 'create_dir_all(parent)' -- src-tauri/src/sevenzip.rs
67dd511 chore(release): 版本升到 0.1.0a21 (#57)
fdcf43a feat(launcher): 内嵌 7-Zip、按需提权与启动防护 (#39)

$ git log --all --oneline -S 'create_dir_all' -- src-tauri/src/sevenzip.rs
67dd511 chore(release): 版本升到 0.1.0a21 (#57)
8d3bdef refactor(core): 统一数据落盘，临时文件只进 temp
fdcf43a feat(launcher): 内嵌 7-Zip、按需提权与启动防护 (#39)
~~~

两条命令之差正好说明提交形态：#39（`fdcf43a`）引入该文件时**有**建父目录；
#57 在 `main` 上只有一个 squash 提交 `67dd511`，其原始工作提交 `8d3bdef`
仍被远端分支 `refs/remotes/origin/chore/release-0.1.0a21` 引用
（`git for-each-ref --contains 8d3bdef` 的输出），故 `--all` 才能看到两条。

### 1.2 引入时的代码（`fdcf43a`，即 #39）

~~~rust
let marker = dir.join(".ready");
let missing = !marker.is_file();
std::fs::create_dir_all(&dir).map_err(|e| format!("建 7-Zip 目录失败：{e}"))?;

for asset in ASSETS {
    let path = dir.join(asset.name);
    if path.is_file() && !missing {
        continue;
    }
    if let Some(parent) = path.parent() {                       // ← 这一行
        std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败：{e}"))?;
    }
    std::fs::write(&path, asset.bytes).map_err(|e| format!("写 {} 失败：{e}", asset.name))?;
}
~~~

### 1.3 删除它的提交：`8d3bdef`（`git show 8d3bdef -- src-tauri/src/sevenzip.rs`）

~~~diff
 fn prepare() -> Result<SevenZip, String> {
-    let base = std::env::var_os("LOCALAPPDATA")
-        .map(PathBuf::from)
-        .ok_or_else(|| "未找到 %LOCALAPPDATA%".to_string())?;
-    let dir = base.join("net.miyin.launcher").join("tools").join(format!("7zip-{VERSION}"));
+    let suffix = format!("7zip-{VERSION}");
+    let mut candidates = Vec::new();
+    if let Some(paths) = PATHS.get() {
+        candidates.push(paths.tools.join(&suffix));
+    }
+    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
+        candidates.push(PathBuf::from(base).join("net.miyin.launcher").join("tools").join(&suffix));
+    }
+    ...
+/// 把内嵌的 7-Zip 解到 dir；写不进去（只读 / 权限不足）时返回原因，由调用方换下一个候选。
+fn extract_into(dir: &Path) -> Result<PathBuf, String> {
+    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
     let marker = dir.join(".ready");
     let missing = !marker.is_file();
-    std::fs::create_dir_all(&dir).map_err(|e| format!("建 7-Zip 目录失败：{e}"))?;
 
     for asset in ASSETS {
         let path = dir.join(asset.name);
         if path.is_file() && !missing {
             continue;
         }
-        if let Some(parent) = path.parent() {
-            std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败：{e}"))?;
-        }
         std::fs::write(&path, asset.bytes).map_err(|e| format!("写 {} 失败：{e}", asset.name))?;
     }
~~~

被删掉的正是**唯一一处为 `Lang/zh-cn.txt` 准备 `Lang/` 目录的代码**。
这次改动本身把「单目录 + 内联解压」改写成「多候选 + 独立 extract_into」，
函数体整段重写时漏了这一行；且该文件在此之前**没有** `#[cfg(test)]` 模块，
没有任何测试兜底。

### 1.4 main 上实际得到的是 squash 提交

~~~text
$ git show --stat --oneline 67dd511 | head -5
67dd511 chore(release): 版本升到 0.1.0a21 (#57)
...
    * refactor(core): 统一数据落盘，临时文件只进 temp      ← 提交信息正文里带着这条
~~~

所以「哪个提交删的」有两个正确答案：**工作提交** `8d3bdef`（作者 tangtian，2026-11-24 17:28）；
**进入主线的提交** `67dd511`（squash，2026-11-24 19:53，同一 PR）。

### 1.5 时间线：「老版本没问题」成立

| tag | 提交 | 含 #57 | extract_into 里有建父目录 | 7-Zip 可用 |
| --- | --- | --- | --- | --- |
| v0.1.0a15 | `c4a1a34` | 否 | 是（sevenzip.rs:104） | 可用 |
| … | … | 否 | 是 | 可用 |
| v0.1.0a19 | `a56eef9` | 否 | 是（sevenzip.rs:104） | 可用 |
| （a20 / a21） | `2a13c8e` / `67dd511` | a21 含 | 否 | 无 tag，未发布 |
| **v0.1.0a22** | `05dc843` | **是** | **否**（只有 sevenzip.rs:134 建自己） | **不可用** |
| v0.1.0a25 | `e5a561e` | 是 | 否 | 不可用 |

逐 tag 验证（可原样复跑）：

~~~text
$ for t in v0.1.0a15 v0.1.0a19 v0.1.0a22; do echo "== $t"; git show $t:src-tauri/src/sevenzip.rs | grep -n create_dir_all; done
== v0.1.0a15
25:        let _ = std::fs::create_dir_all(parent);
96:    std::fs::create_dir_all(&dir).map_err(|e| format!("建 7-Zip 目录失败：{e}"))?;
104:            std::fs::create_dir_all(parent).map_err(|e| format!("建目录失败：{e}"))?;
== v0.1.0a19
（同上）
== v0.1.0a22
34:        let _ = std::fs::create_dir_all(parent);      ← 这是 log_line 里的，不是 extract_into
134:    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
~~~

两点补充：

* `git tag` 的完整列表里没有 `v0.1.0a20`、`v0.1.0a21`（尽管存在
  `docs/release-notes/v0.1.0a20.md`、`v0.1.0a21.md`）。因此**首个带缺陷的发布版是 v0.1.0a22**。
  该结论建立在本地 tag 上；本机无法连 GitHub（`git ls-remote` 报代理连不上），
  若远端曾推过 a20/a21 的 tag，首个坏版本要前移一版，但缺陷来源同为 `8d3bdef`。
* 内嵌资产自 #39 起**一个字节都没变**（`git log --oneline -- src-tauri/assets/7zip` 只有 `fdcf43a`），
  `VERSION` 一直是 `2605`。这一点对 §5.3(e) 很关键。

### 1.6 加剧因素：#58 在同一版取消了 PATH 回退

`v0.1.0a22` 同时包含 `0935c3c`「fix(core): 压缩包读写全部交给内置 7-Zip (#58)」，
该提交新建 `crates/miyin-core/src/archive.rs`，把「拿不到 MIYIN_7Z 就退 PATH 里的 7z」彻底删掉。
发行说明写得很直白（`docs/release-notes/v0.1.0a22.md`「移除」）：

> **不再回退 PATH 里的 7z**：拿不到内置 7-Zip 就直接报「内置 7-Zip 不可用」，
> 那是程序自身故障，不该让用户以为自己没装 7-Zip。

于是 a22 是两件事叠加的版本：**唯一来源**机制上线，而**这个来源本身已经写不出来**。
若只有 #57，装了 7-Zip 的用户还有机会被 PATH 兜住；两者同日发布，兜底为零。

---

## 2. 「已就绪」在代码里有几处判定（问题 2 前半）

HEAD（`67dd511`）中判断「这份副本能不能用」只有一处半，且都不检查能不能跑：

| # | 位置 | 判定 | 后果 |
| --- | --- | --- | --- |
| 1 | `sevenzip.rs:136` `let missing = !marker.is_file();` | .ready 在不在 | 决定「跳过已有文件」还是「全部重写」 |
| 2 | `sevenzip.rs:140-142` `if path.is_file() && !missing { continue; }` | 单个文件在不在 | 逐项跳过 |
| 3 | `sevenzip.rs:147-150` | 收尾查 7z.exe、7zFM.exe 在不在 | 只查两个文件，不查 7z.dll，也不执行 |
| 4 | `sevenzip.rs:89-92` `ensure()` | 结果缓存进 OnceLock | **失败也缓存**，本次进程内不再重试 |
| 5 | `archive.rs:52-65` `checked()` | MIYIN_7Z 指的路径 is_file() | 只是「在不在」，不是「能不能跑」 |

HEAD **没有任何写失败重试**：`prepare()`（`sevenzip.rs:110-124`）对每个候选只调一次
`extract_into`，失败就换下一个候选，原因拼成字符串返回。
「重解一次」与「7z i 自检」都是工作区修复新增的，不在已发布版本里。

把「就绪」拆开看，HEAD 的语义实际是：**.ready 存在 且 7 个资产都 is_file() 且 7z.exe / 7zFM.exe 在**
→ 零写入 → 成功。这个语义恰好就是老副本兜住新版的机制。

---

## 3. 为什么有些用户没问题（问题 2 后半）

### 3.1 兜底机制：老副本让 extract_into 一行都不写

`v0.1.0a15`–`v0.1.0a19` 的 `prepare()` 只解到一个固定位置（`fdcf43a` 版）：

~~~rust
let base = std::env::var_os("LOCALAPPDATA")...;
let dir = base.join("net.miyin.launcher").join("tools").join(format!("7zip-{VERSION}"));
~~~

即 `%LOCALAPPDATA%\net.miyin.launcher\tools\7zip-2605\`，7 个资产加 .ready 都在。

a22 起候选顺序是（HEAD `sevenzip.rs:96-107`）：

1. `<数据根>/tools/7zip-2605`
2. `%LOCALAPPDATA%\net.miyin.launcher\tools\7zip-2605`  ← 老副本，仍是第二候选

对老副本执行 `extract_into` 时：

* `create_dir_all(dir)` → 目录已在，返回 Ok（不写盘）；
* `missing = !.ready.is_file()` → false；
* 7 个资产逐个 `path.is_file() && !missing` → 全部 continue，**循环体一次都没进**；
* 重写同一内容的 .ready；
* 收尾检查通过 → Ok(console)。

所以从 a15–a19 一路升上来的机器，第一候选失败（写出 6 个文件后卡在 Lang），
第二候选直接命中，`MIYIN_7Z` 指向 `%LOCALAPPDATA%` 那份，一切看起来正常。
开发机属于这一类，用户里「一切正常」的那部分也属于这一类。

### 3.2 老副本能兜住的条件（缺一不可）

| 条件 | 说明 |
| --- | --- |
| 该机器跑过 a15–a19 中任一版 | 只有那一批版本往这个目录写过；a22+ 只会把它写成 6 个文件无 .ready |
| 目录仍在 | 用户没删、清理工具没扫、卸载器没清 %LOCALAPPDATA%\net.miyin.launcher |
| .ready 在，**且** Lang/zh-cn.txt 在 | 只要 .ready 在，缺的根目录文件会被补写（父目录已存在）；但 Lang/ 是子目录，父目录不在就写不进去 |
| 该目录可写 | 循环里若有文件要补写，需要写权限 |

### 3.3 老副本兜不住的场景（逐条对应代码）

| 场景 | 代码路径 | 结果 |
| --- | --- | --- |
| 全新机器直接装 a22+：两个候选都不存在 | create_dir_all(dir) 成功 → missing=true → 写 6 个 → 第 7 个 Lang/zh-cn.txt 因父目录缺失失败 | 两候选全失败，报错 |
| 用户清过 %LOCALAPPDATA%\net.miyin.launcher\tools | 同上 | 同上 |
| 老副本 .ready 在但 Lang/zh-cn.txt 被删 / 被隔离 | missing=false，前 6 项跳过，第 7 项写入失败 | **毒副本**：永远自愈不了，因为 .ready 只在循环成功后重写（sevenzip.rs:145） |
| 老副本 .ready 在但整个 Lang/ 目录没了 | 同上 | 同上 |
| 老副本 .ready 丢了但 7 个文件都在 | missing=true 全量重写；Lang/ 已存在，写入成功 | 仍可用（这条能自愈） |
| 数据根不可写（游戏装在 Program Files） | 第一候选 create_dir_all 失败，第二候选照旧 | 仍可用（正是设计想要的分支） |
| 只跑过 a20/a21，或直接从 a22 起 | 没有老副本 | 报错 |
| 老副本在，但 a22 起用户换了数据根 | 不影响：老副本仍是第二候选 | 仍可用 |

**候选顺序在 HEAD 的副作用**：第一候选每次启动都会重建 6 个文件（a22+ 上永远失败），
即每台受害机器上都积下 `<数据根>/tools/7zip-2605/` 这个**无 .ready、缺 Lang/ 的残缺目录**。
它不会自动消失，也不会被 `remove_legacy_dirs()` 清掉（该函数只删 `<数据根>/updates`、
`<数据根>/webview2`，见 `crates/miyin-core/src/library/data_root.rs:116-124`）。

### 3.4 还有一类「没问题」：根本不 import

`archive::program()` 只在导入 / 导出压缩包时调用（`crates/miyin-core/src/archive.rs:42`）。
启动失败只写 `eprintln!`（`sevenzip.rs:160`）；release 版 `windows_subsystem="windows"`
没有控制台，用户看不见。因此不导入战役包的用户不会察觉异常；
只有点「导入战役包」或「解压工具（7-Zip）」（`open_sevenzip` → `ensure()`，`sevenzip.rs:171-174`）时才撞上。

---

## 4. 同一次重写（`8d3bdef`）还改了什么（问题 3）

`8d3bdef` 触达 16 个文件（`git show --stat 8d3bdef`）。逐项核对：除建父目录外，
还有两处让故障更难发现；另有三处是设计变更，需要留意但不属于缺陷。

### 4.1 风险点：日志兜底实际失效

HEAD `sevenzip.rs:24-44`：

~~~rust
let fallback = std::env::var_os("LOCALAPPDATA").map(|base| ...join("sevenzip-tool.log"));
let Some(path) = LOG.get().cloned().or(fallback) else { return; };
~~~

`prepare_for_startup`（`sevenzip.rs:155-157`）**总是**先 `LOG.set(paths.logs.join("sevenzip.log"))`，
因此 `LOG.get()` 恒为 Some，`fallback` 永远轮不到。改之前是「固定写
`%LOCALAPPDATA%\net.miyin.launcher\sevenzip-tool.log`」，改之后是「只写数据根 logs/」。后果：

* 数据根不可写时（正是这次重写要照顾的场景），**失败原因一条也留不下**；
* 而失败原因（「已尝试的目录：…」）恰恰是排查本 bug 唯一需要的证据。

工作区修复用 `append_line` 补成了真正的主备链（`sevenzip.rs:32-60`）。

### 4.2 风险点：提权助手拿不到 MIYIN_7Z

`MIYIN_7Z` 是**进程环境变量**，而提权助手是用 `ShellExecuteW("runas")` 重新拉起的同一个 exe
（`src-tauri/src/worker/win.rs:460-470`），**不继承父进程环境**。
`8d3bdef` 在 `worker/ops.rs` 补了 `MIYIN_TEMP`，却没补 `MIYIN_7Z`。
该缺口可上溯到 #39（`fdcf43a` 时的 `campaign/contents.rs` 也只读 `MIYIN_7Z`），
不是 #57 引入；但 #57 正是「把两个环境变量并排处理」的那次改动，只做了一半，把缺口固定了下来。

静默失效的功能：任何**需要提权**的导入路径（数据根或游戏目录被拒、错误文本带 `[PERMISSION]` 时
UI 改走助手）。这些操作会在「读包清单」第一步就报「没有拿到内置 7-Zip 的路径」，
与 §0 的用户报告是同一句话，但原因完全不同，排查时极易混淆。
工作区修复在 `worker/ops.rs:342-344` 补上了 `prepare_for_startup`，这条已覆盖。

### 4.3 注意点：更新暂存不再按版本建目录（有意变更）

`update/apply.rs`：`<data>/updates/<版本>/` → `<data>/temp/updates/staging/`，
并加 `StagingGuard` 在失败时删半成品；启动时 `sweep_temp` 清空 `temp/`。
发行说明已写明代价（a21：「下载完更新但没安装就重启，需要重新下载」）。
这不是缺陷，但意味着 **temp/ 里的一切都不能跨进程、跨启动依赖** ——
这也是工作区修复把第三候选放在 `%TEMP%` 而不是 `<数据根>/temp` 的原因（放错就会被启动时清掉）。

### 4.4 注意点：.ready 只存版本号，不存内容指纹

`sevenzip.rs:145`：`std::fs::write(&marker, VERSION.as_bytes())`。

只要 `VERSION` 常量（"2605"）不变，任何旧副本都被视为「就绪」，即使里面是另一个 7-Zip 构建。
今天不构成问题（资产自 #39 未变），但这是「两份副本能否一致」的唯一保障点，见 §5.3(e)。

### 4.5 注意点：错误文案与新数据根模型不符

HEAD 没有 `failure_message`；工作区新增的文案（`sevenzip.rs:179-189`）建议
「把启动器放到普通文件夹（桌面等用户目录）运行」。但数据根已固定为**游戏安装目录同级**的
`miyin_launcher_data`（`data_root.rs:18-23`），把 exe 挪走不会改变数据根，这条建议对用户无效。
应改为「检查 miyin_launcher_data 的写权限与杀软白名单」。

### 4.6 明确没被删的两项（解除怀疑）

* **崩溃日志**：`platform.rs` 在 `8d3bdef` 里从「exe 同级」改成「数据根 logs/ 优先，不可写退 exe 同级」，
  是**加强**（`crash_log_paths()` 遍历写入），没有退化。
* **WebView2 安装包**：`webview2_install.rs` 保留「先 temp/，写不进去退 exe 旁边」的分支，只把 `temp_root` 参数化。

---

## 5. 对工作区未提交修复的静态评审（问题 4）

### 5.1 修复清单（`git diff -- src-tauri/src/sevenzip.rs`）

| 变更 | 位置（工作区） | 覆盖的问题 |
| --- | --- | --- |
| 恢复 create_dir_all(parent) | sevenzip.rs:253-257 | §1 根因 |
| 新增 probe()：7z.dll 在 + 7z i 能退出（5 s 超时） | sevenzip.rs:207-240 | 「文件在 ≠ 能用」、杀软隔离 |
| 新增 attempt_into()：同目录失败即 remove_dir_all 后重解一次 | sevenzip.rs:191-205 | §3.3 的毒副本 |
| 候选目录抽成 candidates()，**增加第三候选** %TEMP%\net.miyin.launcher\tools\7zip-2605 | sevenzip.rs:114-132 | 数据根与 %LOCALAPPDATA% 都不可用时仍有落点 |
| log_line 改为主备链 append_line | sevenzip.rs:32-60 | §4.1 |
| failure_message：列出每个候选与日志路径 | sevenzip.rs:179-189 | 可诊断性（文案待改，见 §5.3(f)） |
| 提权助手进程内重新准备 | worker/ops.rs:342-344 | §4.2 |
| archive::checked()：报错带上具体路径 | archive.rs:52-65 | 用户能看到是哪个路径没了 |
| 新增 4 个测试（含「Lang 子目录必须建出来」） | sevenzip.rs:646-702 | 防再退化 |

`Cargo.toml` 增加 `[dev-dependencies] tempfile`，`Cargo.lock` 相应更新；`lib.rs`、`platform.rs` 未改。
编译面检查：`miyin_core::platform::hide_console` 是全平台可用的空操作
（`crates/miyin-core/src/platform.rs:20-36`）；CI 在 `windows-latest` 上跑
`cargo test --workspace`（`.github/workflows/ci.yml:76,103`），新增的 `#[cfg(windows)]` 测试能在 CI 跑到。
以上为静态推断，**未执行** `cargo`。

### 5.2 覆盖度：§1–§4 的漏洞是否都被堵上

| 漏洞 | 是否覆盖 | 说明 |
| --- | --- | --- |
| 根因：不建父目录 | 是 | 恢复 + 回归测试 |
| 毒副本（.ready 在、Lang 缺） | 是 | attempt_into 的 remove_dir_all + 重解；即使不删，新的 create_dir_all(parent) 也能补写 |
| 文件在但跑不起来（杀软） | 是 | probe |
| 日志兜底失效 | 是 | append_line |
| 提权助手缺 MIYIN_7Z | 是 | worker/ops.rs |
| 报错不带路径 | 是 | archive::checked |
| .ready 只存版本号 | **否** | 见 5.3(e) |
| ensure() 失败结果被永久缓存 | **否** | 见 5.3(a) |
| 「老副本可用」这条兜底 | **部分** | 第二候选原样保留，但 attempt_into 会在 probe 失败时删掉它，见 5.3(b) |

结论：**§1–§3 的故障链已被完整覆盖**；§4 的次要缺口覆盖了日志与提权两处，剩 .ready 语义一处。

### 5.3 修复引入 / 遗留的风险

**(a) 失败被 OnceLock 永久缓存（遗留，未修）**
`ensure()`（`sevenzip.rs:105-108`）缓存的是 `Result`，`prepare_for_startup` 在启动早期只调一次。
若那一瞬间失败（杀软正在扫描 exe、磁盘瞬时占用），本次进程内所有导入都会失败，用户必须重启。
修复把失败概率降到很低，但没有给「重试」留入口。

**(b) attempt_into 会把「老副本」当可疑物删掉**
`sevenzip.rs:195-205`：只要 `extract_into + probe` 的组合失败，**无条件** `remove_dir_all(dir)`。
若 probe 是误判（5 s 超时；首次执行未签名 exe 时的扫描耗时、机械盘冷缓存都可能超过），
用户那份完好、可用的 %LOCALAPPDATA% 老副本会被删除并重写一遍。
内容可由内嵌资产 100% 复原，**不会造成数据损坏**；代价是每次启动重新写约 4.2 MB、
最多 6 次进程创建（3 候选 × 2 次尝试），以及最坏情况下 `MIYIN_7Z` 落到 `%TEMP%` ——
那里可能被系统清理工具随时清空，表现为「运行时导入失败、重启又恢复」。

**(c) 启动路径上同步执行外部进程**
`prepare_for_startup` 在 `lib.rs:429`，位于建窗、起 Tauri 之前的启动线程里。
修复让这条路径最坏多出 6 次 `7z.exe` 启动 × 5 s = 30 s（没有总预算）。
在有 EDR 拦截 CreateProcess 的机器上，表现会是「启动器一片空白、卡住」，比现在报错更难看。
建议给整套探测一个总超时（例如 8 s），或把 probe 限制在「.ready 与内容指纹不匹配时」才跑。

**(d) 新增了一条并发写入路径**
`worker/ops.rs:342-344` 让提权助手也调 `prepare_for_startup`。
`extract_into` 是直接 `fs::write` 覆盖，无锁文件、无「临时文件 + rename」。
UI 进程与助手进程若同时准备同一个候选目录（概率低：助手由 UAC 触发，通常在启动之后），
可能出现一方正在 probe、另一方正在覆写 7z.dll 的窗口。
已发布版本本来就有「多实例同时启动」的同类问题，修复只是多了一个入口；未加剧到需要立刻处理，但值得记一笔。

**(e) 两份副本，且没有任何机制保证一致**
候选顺序仍是「数据根优先」（`sevenzip.rs:116`）。修复之后，
老机器上 %LOCALAPPDATA% 的那份**永远不会再被刷新，也不会被删除**（没有任何清理代码指向它）。
今天两份字节相同（资产自 `fdcf43a` 未变、`VERSION` 仍为 `2605`），但：
一旦升级 `src-tauri/assets/7zip/` 而忘记改 `VERSION`，或改了 `VERSION` 后老目录留在原地，
就会出现「按候选顺序取一份、另一份永远陈旧」，且 probe 检测不出来（旧版本一样跑得起来）。
建议二选一：把 .ready 的内容从 `VERSION` 改成「`VERSION` + 资产字节数 / 哈希」，
或在成功落到数据根之后删除 %LOCALAPPDATA% 的旧副本。

**(f) 失败文案与数据根模型不符**
见 §4.5：`failure_message` 建议用户挪动 exe，对当前模型无效。属文案缺陷，不影响功能。

**(g) 测试没有覆盖真正出问题的两种状态**
新增测试只覆盖「全新目录」与「pick 的注入逻辑」（`sevenzip.rs:650-701`）。真正出问题的状态是：
目录里有 6 个文件、没有 .ready（a22+ 每台受害机器的实际形态）；
以及 .ready 在、Lang/zh-cn.txt 缺（§3.3 的毒副本）。
这两条都值得各补一个断言，因为它们是「升级上来的机器」的默认状态，而不是干净目录。

### 5.4 对「候选顺序是否会造成两份不一致」的直接回答

* **今天不会**：可能同时存在的只有「数据根」与「%LOCALAPPDATA%」两份，内容由同一段编译期常量生成，字节相同。
* **结构上会**：.ready 只记录版本号，不记录内容；没有任何代码在成功之后清理旧位置。
  只要内嵌资产发生变更而 `VERSION` 未同步，就会出现「新版用数据根那份、老机器上还留着旧的那份」，
  并且在数据根失效时会**静默地**切到旧那份。
* 修复本身**没有**破坏「老副本可用」这条兜底（第二候选原样保留），唯一的减损是 §5.3(b) 的「探测误判会删掉它」。

---

## 6. 未能静态验证的部分（如实标注）

1. `std::fs::write` 在父目录缺失时的具体错误码（Windows 上是 os error 3 / NotFound）属标准库行为推断，未在本机运行验证。
2. `v0.1.0a20` / `v0.1.0a21` 是否曾在 GitHub 发布过 tag：本地无该 tag，且本机无法访问 GitHub
   （`git ls-remote` 失败于代理）。不影响结论（缺陷提交相同），只影响「首个坏版本」的编号。
3. 本文未执行任何 `cargo` 命令，修复的「能编译、测试能过」属于阅读推断，需由实际构建确认。
4. `reference/战役与补丁/杀戮际霸/…/SlayTheStarCraft_v1.3.0` 是战役包与 Web 启动器，
   与本仓库内置 7-Zip 的释放链路没有代码交集，本次未从中取证。

---

## 7. 证据索引（可直接复跑）

~~~bash
git log --oneline -S 'create_dir_all(parent)' -- src-tauri/src/sevenzip.rs
git log --all --oneline -S 'create_dir_all' -- src-tauri/src/sevenzip.rs
git show 8d3bdef -- src-tauri/src/sevenzip.rs
git show --stat 8d3bdef
git for-each-ref --contains 8d3bdef --format='%(refname)'
for t in v0.1.0a15 v0.1.0a19 v0.1.0a22 v0.1.0a25; do
  echo "== $t"; git show $t:src-tauri/src/sevenzip.rs | grep -n create_dir_all; done
git show 67dd511:src-tauri/src/sevenzip.rs | nl -ba | sed -n '94,162p'
git show 0935c3c --stat --oneline
git log --oneline -- src-tauri/assets/7zip
~~~

代码位置（HEAD = `67dd511`）：

* `src-tauri/src/sevenzip.rs:51-80` 资产表（Lang/zh-cn.txt 为第 7 项）
* `src-tauri/src/sevenzip.rs:94-130` prepare()，候选顺序
* `src-tauri/src/sevenzip.rs:133-152` extract_into() —— 缺陷所在
* `src-tauri/src/sevenzip.rs:24-44` log_line() —— 日志兜底失效
* `src-tauri/src/sevenzip.rs:155-162` prepare_for_startup()
* `src-tauri/src/lib.rs:429` 启动时调用点
* `crates/miyin-core/src/archive.rs:42-65` program() / checked()，只认 MIYIN_7Z
* `crates/miyin-core/src/library/data_root.rs:18-23,116-124` 数据根与旧目录清理
* `src-tauri/src/worker/ops.rs:337-344` MIYIN_TEMP（HEAD）与修复后的 MIYIN_7Z
