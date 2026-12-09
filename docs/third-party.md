# 第三方组件与许可证

## 7-Zip 24.09（内嵌）

| 项 | 值 |
| --- | --- |
| 内嵌文件 | `7z.exe`、`7z.dll`、`License.txt`、`readme.txt` |
| 位置 | `src-tauri/assets/7zip/`（构建时 `include_bytes!` 进 exe） |
| 运行位置 | `<数据根>/tools/7zip-2409-cli/`，依次回退到 `%LOCALAPPDATA%`、`%TEMP%` 下的 `net.miyin.launcher/tools/7zip-2409-cli/` |
| 上游 | https://www.7-zip.org/ |
| 版本依据 | `7z.exe` 和 `7z.dll` 的 PE 版本资源为 24.09，`7z i` 同样报告 24.09。随附 `readme.txt` 标注为 24.08。 |
| 许可证 | LGPL-2.1+（`src-tauri/assets/7zip/License.txt` 随包附带） |

`miyin-core::archive` 通过启动流程注册的 `7z.exe` 在后台读取、解压和创建归档。
设置页「可选工具」提供 CLI 的诊断与修复。

旧版通过 `SetParent` 托管原厂 `7zFM.exe`。在该界面应用文件关联变更时，原厂代码会用自身目录
生成 `"<目录>\7zFM.exe" "%1"` 并写入 Windows 的文件关联打开命令。新版只内嵌 CLI，升级时保留
旧工具目录 `7zip-2605` 与已有文件关联。[上游关联设置](https://github.com/ip7z/7zip/blob/24.09/CPP/7zip/UI/FileManager/SystemPage.cpp#L269-L325) · [上游关联写入](https://github.com/ip7z/7zip/blob/24.09/CPP/7zip/UI/FileManager/RegistryAssociations.cpp#L105-L164)

7-Zip 以 LGPL 分发，本项目未修改其二进制；源码可从 https://www.7-zip.org/source.html 获取。

## 前端转盘

**没有第三方转盘依赖。** 轮盘是 `WheelDisc.tsx` 用 SVG 自绘的，指针是页面上的 DOM + CSS transform；
`react-custom-roulette` 与 `lucky-canvas` 都已在试玩后移除。选型过程见
`docs/design/wheel-library-report.md`。