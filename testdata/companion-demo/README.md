# 弥音控制面板演示包

验证 companion v1 的最小包：一张占位地图（保证包有内容）+ 一个 Python 本地面板。
面板本身不读写游戏目录，停用后游戏里什么都不留。

## 用法

1. 启动器 → **自制战役** → 「从文件夹导入」，选这个目录（`testdata/companion-demo`）。
2. 启用导入的版本。启用会往游戏目录写一个占位地图：
   `Maps/CustomCampaigns/MiyinPanelDemo/demo.SC2Map`（停用即按清单还原）。
3. 卡片上点 **进入自定义启动器**：应当弹出带菜单的「战役控制面板」窗口。
4. 验证清单：
   - 窗口顶栏有 **← 返回启动器** 与 **结束控制面板**；
   - 点 × 只是收起，点卡片上的 **回到自定义启动器** 能回到同一页，计数不丢；
   - **进入浏览器控制面板** 用系统浏览器打开同一页；
   - **结束控制面板** 之后，卡片上「后端运行中」那一行消失。

## companion v1

`metadata.json` 声明 `miyin.format: 3` 与 `miyin.companion: {version: 1, manifest: "package.json"}`。
`package.json` 使用嵌套结构：`content.root` 是包根，`launcher.dir` 与 `launcher.ui` 声明面板目录，
实际启动工作目录由 `panel.cwd` 决定；本示例的 `launcher` 字段只供静态预检与诊断。

健康检查请求 `/health.json`，响应必须匹配 `expect: {"ok": true}`。
导航回调允许本地 `/panel.html` 外壳 Origin 与本次 backend Origin；Wry 不区分顶层与 iframe，因此 backend Origin 也可被顶层导航。iframe sandbox 不含 `allow-top-navigation` 以阻止逃壳；其它导航与新窗口拒绝。需要系统浏览器时，使用顶栏显式「在浏览器打开」按钮。

## 依赖

面板命令是 `python -m http.server`，需要 PATH 里有 `python`。换成 Node 也可以：
把 `panel.command` 换成 `["node", "panel/serve.js", "{port}"]` 并补一个静态服务脚本。
