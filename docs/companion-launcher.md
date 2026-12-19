# 战役自带控制面板（companion launcher）

> 本文定义 **companion v1** 的包契约与启动器生命周期。包格式总览见 [package-format.md](package-format.md)，打包步骤见 [package-authoring.md](package-authoring.md)。
> 当前版本：`miyin.companion.version = 1`；弥音扩展格式 `miyin.format = 3`。两者独立，companion 不提升 `miyin.format`。
>
> **平台范围（macOS port）**：面板托管（`SetParent` 收进宿主窗口、Win32 遮罩）只在 Windows 上实现。
> 在 macOS 上：
> - 带 companion 的包**可安装**，内容照常铺盘到游戏目录；
> - 便携运行时（portable-python）会被静态预检拒绝（`crates/miyin-core/src/companion/validation.rs`
>   的 `reject_runtime_on_macos`，文案「面板运行时不支持 macOS」），面板因此**不会启动**；
> - 原生启动器三个命令 `native_launcher_open` / `native_launcher_spawn` / `native_launcher_stop`
>   在 macOS 直接返回错误「控制面板窗口只支持 Windows」（`src-tauri/src/native_panel.rs`），
>   前端按 `get_platform_capabilities().native_launcher == false` 不出现这些入口。

## 1. 职责边界

| 角色 | 负责 | 不负责 |
| --- | --- | --- |
| 发行包 | 提供游戏内容、面板后端、已构建 UI、可选便携运行时 | 安装内容、同步游戏目录、执行安装脚本 |
| 弥音 | 按 `content.root` 安装内容；校验清单；启动、取消、复用和结束面板进程 | 代替面板写游戏目录；解析面板业务接口 |
| 面板 | 读取游戏状态、提供本地 HTTP 服务、按需启动游戏 | 写游戏目录、依赖弥音私有 IPC、自行安装内容 |

没有 `miyin.companion` 的普通包照常导入和激活，只是没有控制面板入口。面板不可用不应阻止内容安装；**`content.root` 是安装事实，缺失、非法或越界会阻断安装**。

## 2. 包结构

```text
<版本目录>/
├── metadata.json          # 标准元数据，含 miyin.companion 指针
├── package.json           # companion v1 清单
├── content/               # content.root 指向的游戏内容
│   ├── Maps/
│   └── Mods/
├── launcher/
│   ├── server.py          # 面板后端
│   └── ui/dist/
│       ├── index.html     # 必须是已构建产物
│       └── assets/
├── runtime/               # 可选便携运行时
│   └── python/python.exe
└── docs/                  # 说明文件，不参与安装
```

**版本目录**是 `metadata.json` 所在目录。从文件夹导入时，若选中的那层只有一个子目录，导入器剥掉该层（最多一层）。压缩包**不是无条件**剥一层：只有第一遍预检读不通（有阻断级问题）且顶层恰好只有一个目录时才兜底重读（`crates/miyin-core/src/campaign/package/mod.rs:325`），正常包不会被重新解释。清单中的所有相对路径都相对**版本目录**，不相对 `package.json` 所在子目录，也不相对 `panel.cwd`。`metadata.json` 的 `miyin.main_map`、`miyin.cover`、`miyin.doc` 也按**导入后的版本目录**写：`content.root` 提升后，其中的地图直接写 `Maps/...`，不要加 `content/` 前缀。

### 2.1 元数据指针

```json
{
  "miyin": {
    "format": 3,
    "companion": { "version": 1, "manifest": "package.json" }
  }
}
```

| 字段 | 必填 | 含义 |
| --- | --- | --- |
| `miyin.companion.version` | 是 | 只支持 `1`。缺失或其它版本使面板不可用 |
| `miyin.companion.manifest` | 否 | 清单相对版本目录的路径；缺省 `package.json` |

`CompanionExtension` 序列化时带 `error: Option<String>`：静态预检发现面板不可用原因时写入，内容安装仍可继续。启动器发现 `error` 时拒绝启动面板。

### 2.2 companion v1 清单

```json
{
  "content": { "root": "content" },
  "launcher": {
    "dir": "launcher",
    "ui": "launcher/ui/dist"
  },
  "panel": {
    "command": [
      "runtime/python/python.exe",
      "-B",
      "launcher/server.py",
      "--host", "127.0.0.1",
      "--port", "{port}"
    ],
    "cwd": ".",
    "url": "http://127.0.0.1:{port}/",
    "health": {
      "path": "/api/health",
      "expect": { "ok": true, "service": { "ready": true } }
    },
    "ready_timeout_ms": 45000
  },
  "runtime": {
    "kind": "portable-python",
    "root": "runtime",
    "required": true
  },
  "requirements": {
    "os": ["windows"],
    "arch": ["x64"],
    "sc2_min_version": "5.0.0",
    "network": false
  }
}
```

| 字段 | 类型 / 必填 | 规则 |
| --- | --- | --- |
| `content.root` | string，必填 | 游戏内容根，相对版本目录。`.` 或空串表示版本目录；不得使用 `..`、绝对路径、盘符或 UNC |
| `launcher.dir` | string，必填 | 面板代码目录，必须存在 |
| `launcher.ui` | string，必填 | 已构建 UI 目录，必须存在且包含 `index.html`；不相对 `launcher.dir` |
| `panel.command` | string[]，必填 | argv，直接创建进程，不经过 shell；不得以 shell 或 `.bat` / `.cmd` 作为入口 |
| `panel.cwd` | string，可选 | 进程工作目录，缺省版本目录 |
| `panel.url` | string，必填 | 只允许 `http://127.0.0.1:{port}/...`；不允许 userinfo、HTTPS、其它主机或未知占位符 |
| `panel.health.path` | string，必填 | 以 `/` 开头，不得含 CR/LF |
| `panel.health.expect` | object，必填 | 响应 JSON 的对象子集，递归匹配；不是文本片段 |
| `panel.ready_timeout_ms` | number，可选 | 缺省 45000；启动计划将其限制在 500–120000 毫秒 |
| `runtime` | object，可选 | `kind`、`root`、`required` 三个字段；`kind` 只接受 `portable-python`，`root` 相对版本目录，`required=true` 时目录必须存在 |
| `requirements` | object，可选 | 含 `os`、`arch` 数组；可选 `sc2_min_version` 字符串和 `network` 布尔值 |

`requirements.os` 规范值只写 `windows`，`requirements.arch` 只写 `x64` 或 `arm64`；空数组表示无限制。系统或游戏版本不满足、便携运行时缺失等情况只使面板不可用，不阻止内容安装。

### 2.3 路径与占位符

- 唯一占位符是 `{port}`；其它 `{xxx}` 一律拒绝。不要依赖旧版的根目录占位符。
- 路径项必须解析后仍在版本目录内，并且实际存在。普通 flag、数字、URL 和 PATH 中的裸程序名原样传递。
- `runtime.root` 不是启动器自动拼接的搜索路径；作者仍须在 `panel.command` 中明确写出解释器或程序路径。
- `launcher.dir` / `launcher.ui` 用于静态校验和诊断，不会替代 `panel.cwd` 或 `panel.command`。

### 2.4 面板数据目录

面板的持久数据目录固定为版本目录下的 `.miyin-data/`（`crates/miyin-core/src/library/mod.rs:91`）。规则：

1. 弥音在每次导入时创建该目录（`crates/miyin-core/src/library/store.rs:191`）。清单以 `"--data-dir", ".miyin-data"` 指定它：路径项按版本目录校验，目录已存在，静态校验通过；启动时相对路径按 `panel.cwd`（默认版本目录）解析。
2. 面板只把 `Runs/`、`Config/`、日志、缓存这类会写入的内容放在 `.miyin-data/` 下。写在版本目录其它位置的数据会在覆盖更新时随目录一起被替换——这是面板包的契约义务，不是启动器的缺陷。
3. 覆盖更新（`ImportMode::Overwrite`）整体替换版本目录（`crates/miyin-core/src/library/store.rs:162-180`），但 `.miyin-data/` 会从旧目录搬进新目录保留（`store.rs:182-188`、`keep_panel_data` `store.rs:256`）；搬不动时保留旧目录，不删除用户数据。
4. 「更新」（`replace_variant_with`）先删旧目录、再按新名导入（`store.rs:723-731`），`.miyin-data/` 由 `park_panel_data` / `unpark_panel_data`（`store.rs:268` / `store.rs:285`）跟随；搬不动时数据留在暂存处，仅记一条警告。
5. 删除版本连同 `.miyin-data/` 一起删除（`store.rs:362-366`）。
6. 包不得包含 `.miyin-data/`；导出时跳过（`crates/miyin-core/src/library/export/companion.rs:119`）。

### 2.5 exe 式自定义启动器（可选）

有些战役自带的是**原生 exe**（C++ / Direct2D 手绘界面），没有 web 面板。清单可以只声明它：

```json
{
  "content": { "root": "content" },
  "launcher": {
    "dir": "launcher",
    "exe": "launcher/尼雅德拉战役启动器.exe",
    "title": "尼雅德拉战役启动器"
  }
}
```

| 字段 | 规则 |
| --- | --- |
| `launcher.exe` | 可选。相对版本目录；静态预检要求它在包里真实存在。有它，卡片上才出现三个启动器入口 |
| `launcher.title` | 可选。托管窗口的标题，缺省用版本名 |
| `launcher.ui` | 只有 web 面板才需要 |
| `panel` | 可选。整块省略就是「纯 exe 式启动器」，此时 `launcher.exe` 必填 |

**三个入口都要有**（按钮文案即契约）：

| 按钮 | 行为 |
| --- | --- |
| 打开自定义启动器 | 新建一个我们自己的窗口：顶栏是弥音的，顶栏以下 `SetParent` 收进它原本的窗口，并用 `SetWindowRgn` 把 WebView2 裁到只剩顶栏 |
| 打开独立进程自定义启动器 | 只拉起它自己的进程，不托管、不改父窗口 |
| 结束启动器子进程 | 结束整棵进程树；托管窗口一起关 |

几条改不掉的边界：

- 托管只在 Windows 上有效，其它平台这条入口不可用。
- **它的最小尺寸是它自己的**：宿主窗口比它小就会被裁（实测尼亚德拉约 1360×970 DIP），启动器不改也不缩放它的界面。
- 它的 `MessageBox`（选目录、写配置失败）是独立顶层窗口，会出现在我们窗口外面。
- 只有**已启用**的版本才允许打开，与 web 面板同一条规矩。
- 启动器可以就摆在包根：`launcher.dir` 写 `"."` 合法（`exe` 再写相对包根的路径）。

**启动前准备**（可选，作者自己声明；启动器不该为某个包写特例代码）：

| 字段 | 作用 |
| --- | --- |
| `launcher.env` | 启动前注入给子进程的环境变量表；值里可用 `{sc2}` 表示识别到的游戏安装目录 |
| `launcher.config` | 启动前要对齐的配置文件列表：`{ "file": "launcher.ini", "set": { "GameRoot": "{sc2}" } }` |

`config` 只改声明的那几个 `key=value` 行，其余行原样保留；文件不存在就新建；
原文件不是 UTF-8（例如 UTF-16）时先备份成 `<名字>.bak` 再写。
`{sc2}` 是唯一支持的占位符；没有识别到安装目录时，带 `{sc2}` 的项整条跳过。

例（尼雅德拉之心——它的启动器把游戏目录记在自己旁边的 `launcher.ini` 里）：

```json
"launcher": {
  "dir": ".",
  "exe": "尼亚德拉战役启动器.exe",
  "env": { "SC2PATH": "{sc2}" },
  "config": [{ "file": "launcher.ini", "set": { "GameRoot": "{sc2}" } }]
}
```

**主按钮**由元数据的 `miyin.launch` 决定：

```json
"miyin": { "launch": "custom-launcher", "companion": { "version": 1, "manifest": "package.json" } }
```

写了 `launch: "custom-launcher"`，自制战役页的「启动」按钮就打开这个 exe 式启动器（托管窗口），
不再直接进主地图；不写就是老行为。只声明了 `launcher.exe` 而没写 `launch` 时，
主按钮照旧进游戏，托管入口仍在版本卡片的三个按钮上。
- 托管窗口的 WebView2 必须与主窗口用同一套 `additionalBrowserArgs`，否则窗口建不出来、而且不会报错。


## 3. 安装与静态预检

1. 弥音先读取 `metadata.json` 的指针，再读取并严格解析 companion v1 清单。
2. `content.root` 有效时，它优先于普通包的布局推断；只把该目录下的地图和模组作为内容载荷。
3. 导入先完整保留 `version_root`，再把 `content.root` 下的内容提升为版本根（`content/` 包装消失）；`launcher/`、`runtime/`、清单和元数据留在原相对位置。激活时只把提升后的地图与模组铺进游戏目录。
4. 静态预检不启动进程。面板版本、清单、UI、运行时或系统要求问题记录在 `PackageInspection.companion_issue?: HealthIssue|null`，并合并进 `issues` 作为警告；`CompanionExtension.error` 保存不可用原因。
5. **`content.root` 错误不是面板警告**：它使启动器无法确定安装边界，因此阻断安装，也不进入 `companion_issue` 警告。

面板后端是否真的能启动、健康检查是否通过，只能在用户打开面板时验证。

## 4. 启动、取消与单飞

1. 只有该版本已激活时才能打开面板；未激活时提示先启用，启动器不代替用户激活。
2. 弥音在 `127.0.0.1:0` 上取得空闲端口后释放，再把它代入 `{port}`。作者不得写死端口。
3. 同一 `campaign_id/variant_id` 的启动是**单飞**：并发的打开请求串行化，后者复用已启动的后端，不重启、不换端口。
4. 启动期间每 200 ms 请求一次健康检查：HTTP 200 且响应 JSON 满足 `expect` 的对象子集才算就绪。进程提前退出或超时则结束整棵进程树并报错，不自动重试。
5. 「结束」会同时取消正在启动或已经运行的后端。取消后启动请求返回取消错误，不把进程登记为运行中。
6. 后端与窗口解耦：关闭面板窗口只是收起视图，页面保留在后台；再次打开唤回同一窗口和同一后端。
7. 切版本、停用、删除版本、覆盖更新或退出启动器时，结束对应后端和窗口。覆盖已启用版本时，导入器会按原安装状态重新铺盘。Windows 使用 Job Object 的 `KILL_ON_JOB_CLOSE` 兜底收整棵进程树。
8. 内嵌窗口创建失败时改用系统浏览器打开同一地址；两条路都失败时，只结束本次新启动的后端，复用中的后端不动。
9. 面板进程自行退出时，关闭面板窗口、提回主界面，并提示退出码与日志路径。stdout/stderr 追加到版本目录的 `.miyin-companion.log`。
10. **启动器把已解析的游戏安装目录注入面板进程环境**：`SC2PATH`（并另置 `SLAY_SC2_ROOT`）= 本次已校验安装的根目录；其余环境变量原样继承。面板据此使用与启动器同一份安装，不必自己再探测一遍；面板仍可自行覆盖（例如用户在面板里重新选择目录）。
11. `panel.command[0]` 必须长期运行并亲自监听分配的端口；短命包装器、由子进程监听端口或主进程提前退出的启动方式不受支持。打开面板会执行包内代码，只应导入可信来源。

## 5. 后端事件

后端在运行集合变化时发送：

```text
companion://changed: CompanionRunning[]
```

载荷是当前完整运行列表，每项含 `campaign_id`、`variant_id`、`url`、`pid`、`name`。启动成功、结束和进程退出会更新列表；仅显示、隐藏或复用窗口不改变运行集合。界面以事件载荷为准，不自行拼装状态。

进程退出另发 `companion://exited`，载荷含退出码和日志路径；还有后端时退出启动器会先发 `companion://quit-blocked` 请求用户选择。

## 6. 窗口导航与 Origin 安全

- 面板窗口由 Rust 创建，顶层页面是启动器本地 `panel.html`：上方是启动器顶栏，下方 iframe 加载 `panel.url`。
- Rust 的 `on_navigation` 同时放行两类目标：①主窗口外壳 Origin（scheme、host、port 全等）且 path 精确为 `/panel.html`，允许 query/fragment；②本次已校验的 backend Origin（`http://127.0.0.1:<本次端口>`），供 iframe 加载与同源重定向。其它导航一律拒绝且不自动调用 `open_url`。
- Wry 0.55 的导航回调不区分顶层与 iframe，因此 backend Origin 放行也意味着顶层可导航到该 Origin；**防止面板逃离外壳由 iframe sandbox 保证**，不是依靠导航回调识别顶层。
- `panel.html` 的 iframe sandbox 不含 `allow-top-navigation`；包含 `allow-scripts`、`allow-same-origin`、`allow-forms`、`allow-downloads`、`allow-modals`、`allow-pointer-lock`、`allow-popups` 与 `allow-clipboard`。
- `on_new_window` 一律拒绝。系统浏览器只通过 `panel.html` 顶栏的显式「在浏览器打开」按钮触发 `open_url`；脚本导航、弹窗和普通链接不会被静默转交。
- iframe 是跨源的回环页面，不获得 Tauri IPC；也没有 `postMessage` Origin 白名单。启动器 CSP 的 `frame-src` 只放行回环 HTTP，面板自己的响应 CSP 与 `frame-ancestors` 必须允许可信外壳 Origin 嵌入。
- 面板服务器必须校验 **Host** 精确等于自身 `127.0.0.1:<本次端口>`，防止 DNS rebinding。
- 对非安全方法（POST/PUT/PATCH/DELETE 等），面板服务器必须校验 **Origin** 精确等于自身 `http://127.0.0.1:<本次端口>`；缺失、`null` 或不匹配即拒绝。健康检查 GET 必须无副作用，因此豁免 Origin 校验。
- 面板只许监听 `127.0.0.1`。命令里出现 `0.0.0.0`、`::` 或非回环 `--host` 时拒绝启动。
- argv 直接传参，永不拼 shell 字符串；路径参数必须位于版本目录内。

Origin 校验是**面板后端**的契约，弥音不会代 panel 解析或转发业务请求。外壳导航 Origin、iframe CSP、Host 与 HTTP Origin 校验是不同层防护，不能互相替代。

## 7. 导出保真

- 使用**弥音包格式**导出 companion 版本时，游戏载荷仍平铺到包根；`launcher/`、`Payload/`、`runtime/`、`docs/`、`package.json` 等非载荷资产按版本目录相对路径保留。
- 导出器把清单中的 `content.root` 重写为 `"."`，并继续写入 `variant.companion.manifest` 指向的原相对路径；根 `metadata.json` 重新生成 companion 指针。
- 明确排除载荷源文件、根 `metadata.json` / `metadata.txt`、封面与说明源文件、任意 `.miyin-companion.log`，以及面板数据目录 `.miyin-data/`（`crates/miyin-core/src/library/export/companion.rs:119`）。`Config/`、`Runs/` 和缓存不在排除之列，发行前必须清理或确认；导出器也不扫描文件内容来发现本机绝对路径。
- companion 资产与载荷、元数据或 `Miyin/` 命名空间重名，或存在文件/目录前缀冲突时，导出报错而不是覆盖或静默去重。
- **星际枢纽兼容包**不携带 companion 资产，会丢失控制面板；导出预览和报告必须列出该损失，不能静默丢弃。
- 导出后应重新导入并打开面板验证，确保清单路径、UI 的 `index.html` 和便携运行时仍能解析。

## 8. 兼容边界

- 只接受 companion v1 的严格嵌套清单；旧版扁平清单不再受支持。
- 面板契约版本高于 `1`、缺字段或字段类型错误：面板不可用并给出静态预检警告，内容仍按普通包规则处理。
- 不支持的字段不能靠“猜旧含义”降级解析；需要新语义时提升 companion 契约版本。
