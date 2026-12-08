# 战役包打包指南

> 给包作者的使用说明。权威契约见 [package-format.md](package-format.md)；控制面板细则见 [companion-launcher.md](companion-launcher.md)。
> 新包统一写 `miyin.format: 3`；自带面板使用 companion v1。

## 1. 最小战役包

```text
我的战役/
├── metadata.json
├── Maps/
│   └── CustomCampaigns/
│       └── 我的战役/
│           ├── 01.SC2Map
│           └── 02.SC2Map
└── Mods/
    └── 依赖模组.SC2Mod
```

将 UTF-8 编码的 `metadata.json` 放在包根，与 `Maps/`、`Mods/` 同级。

```json
{
  "name": "我的战役",
  "author": "your-name",
  "version": "1.0.0",
  "campaign": "custom",
  "description": "一部独立战役。导入后启用该版本，再点击「开始游戏」。",
  "miyin": {
    "format": 3,
    "id": "your-name.my-campaign",
    "tags": ["剧情"],
    "main_map": "Maps/CustomCampaigns/我的战役/01.SC2Map"
  }
}
```

字段含义、说明文档路径和 CCM 写法见 [metadata 编写约定](metadata.md)。

没有元数据也能导入，但启动器无法显示作者、版本等信息，归属可能要求手动指定。地图与模组保持单文件 MPQ 或展开目录树的原形态即可。

## 2. 把文件放到任意游戏目录

格式 3 的 `overrides` 适合界面 Mod、全局数据表等非地图文件：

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

- 只写 `from`：覆盖游戏目录里的同一相对路径。
- 写 `to`：源内容整体落到该目录，文件名保留。
- 第一条命中生效；具体规则放前面。
- 不能用 `..`、盘符或绝对路径。覆盖前启动器会备份并展示预演。

## 3. 自带控制面板：完整示例

### 3.1 目录

```text
我的面板战役/
├── metadata.json
├── package.json
├── content/
│   ├── Maps/CustomCampaigns/我的面板战役/…
│   └── Mods/…
├── launcher/
│   ├── server.py
│   └── ui/dist/
│       ├── index.html
│       └── assets/…
├── runtime/python/python.exe
└── docs/说明.pdf
```

`metadata.json`：

```json
{
  "name": "我的面板战役",
  "author": "your-name",
  "version": "1.0.0",
  "campaign": "custom",
  "miyin": {
    "format": 3,
    "id": "your-name.panel-campaign",
    "main_map": "Maps/CustomCampaigns/我的面板战役/01.SC2Map",
    "companion": { "version": 1, "manifest": "package.json" }
  }
}
```

`package.json`：

```json
{
  "content": { "root": "content" },
  "launcher": { "dir": "launcher", "ui": "launcher/ui/dist" },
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
    "health": { "path": "/api/health", "expect": { "ok": true } },
    "ready_timeout_ms": 45000
  },
  "runtime": { "kind": "portable-python", "root": "runtime", "required": true },
  "requirements": { "os": ["windows"], "arch": ["x64"], "network": false }
}
```

### 3.2 路径规则

- 所有相对路径都从**版本目录**开始，不是从 `package.json` 所在子目录或 `panel.cwd` 开始。
- `content.root: "."` 表示版本目录；通常建议像示例一样单独使用 `content/`，避免把面板文件混进安装边界。
- `launcher.ui` 直接写 `launcher/ui/dist`，不要写成相对 `launcher.dir` 的 `ui/dist`；该目录必须有 `index.html`。
- `runtime.root` 只用于校验和诊断，启动器不会自动改命令；解释器路径仍要写在 `panel.command`。
- 唯一占位符是 `{port}`。URL 只能是 `http://127.0.0.1:{port}/...`，不能写死端口或使用其它主机。

### 3.3 后端必须满足

- 提供 `GET /api/health`，返回 HTTP 200 和 JSON；响应须包含 `expect` 声明的对象子集。
- 只监听 `127.0.0.1`，校验 Host 匹配自身回环 origin。
- 对 POST 等非安全方法校验 Origin 精确匹配自身 origin；健康 GET 豁免。
- 不写游戏目录，不执行安装脚本，不依赖弥音私有 IPC。
- 运行数据写在版本目录内，不要把本机绝对路径写进清单。

## 4. 静态预检与安装

导入时启动器只做静态检查，不启动面板：

- 面板版本、清单、UI、运行时或系统要求有问题：给出 `companion_issue` 警告，内容仍可安装，但面板入口不可用。
- `content.root` 缺失、非法或越界：阻断安装，因为启动器无法确定哪些文件可以进入游戏目录。
- 面板能否真正启动、健康检查是否通过，要到用户打开面板时才知道。

因此不要把“导入成功”当成“面板已通过运行测试”。发布前必须在干净环境完成一次导入、激活、打开和结束面板的验证。

## 5. 用户打开面板时会发生什么

- 未激活版本不能打开面板；先启用该版本。
- 弥音分配临时端口，每 200 ms 检查健康状态；超时或进程退出会结束整棵进程树并报错，不自动重试。
- 同一版本同时只允许一个后端；重复打开会复用原进程和端口。
- 启动期间点「结束」会取消启动并收回进程，不会留下后台进程。
- 关闭窗口只是收起，后端继续运行；切版本、停用、删除或退出启动器会结束后端。
- 面板以跨源 iframe 嵌入。导航回调允许本地 `/panel.html` 外壳 Origin 与本次 backend Origin；Wry 不区分顶层和 iframe，所以 backend Origin 也可被顶层导航。iframe sandbox 不含 `allow-top-navigation`，防止面板逃离外壳；其它导航与新窗口一律拒绝。只有顶栏显式「在浏览器打开」按钮会调用系统浏览器。

## 6. 导出与发布

- 需要保留控制面板时，选择**弥音包格式**。载荷平铺到包根，非载荷资产按版本目录相对路径保留；清单的 `content.root` 会重写为 `"."`。
- 导出会排除载荷源、根元数据、封面/说明源与 `.miyin-companion.log`；`Config/`、`Runs/`、缓存不会自动排除，发布前须清理或确认。
- 星际枢纽兼容包不保留 companion；导出预览会列出这项损失。资产重名或文件/目录前缀冲突会导致导出失败。
- 导出后再导入一次，确认 `content.root`、`launcher.ui/index.html`、运行时和健康检查仍有效。

## 7. 发布前检查清单

1. `metadata.json` 与 `package.json` 都是合法 UTF-8 JSON，`miyin.format` 为 `3`。
2. companion 指针为 `{ "version": 1, "manifest": "package.json" }`。
3. `content.root` 存在且只含游戏内容；地图依赖的 `Mods/` 子目录未被拍平。
4. `launcher.dir` 存在，`launcher.ui/index.html` 与引用资源已构建并打包。
5. `runtime.required=true` 时运行时目录存在；命令中的解释器路径正确。
6. 健康检查返回 JSON 对象子集，Origin/Host 校验已实现。
7. 命令是 argv，不含 shell、`.bat` 或 `.cmd` 入口，所有路径都在版本目录内。
8. 真机验证：导入 → 激活 → 打开 → 收起 → 再次打开 → 结束，确认没有残留进程。
