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

## 7-Zip 24.09（macOS 内嵌）

| 项 | 值 |
| --- | --- |
| 内嵌文件 | `7zz`（universal：x86_64 + arm64 单体控制台）、`License.txt`、`readme.txt` |
| 位置 | `src-tauri/assets/7zip-mac/`（构建时 `include_bytes!` 进二进制，写出时带执行位） |
| 运行位置 | `<数据根>/tools/7zip-2409-mac/`，依次回退到系统临时目录（macOS 为 `$TMPDIR`）下的 `net.miyin.launcher/tools/7zip-2409-mac/`；再退到本机的 Homebrew / PATH 中的 `7zz` 或 `7z` |
| 上游 | https://www.7-zip.org/（macOS 版来自 ip7z 官方发行包 `7z2409-mac.tar.xz`） |
| 版本依据 | `7zz i` 报告 24.09；tarball 下载自 https://www.7-zip.org/a/7z2409-mac.tar.xz |
| sha256 | `7z2409-mac.tar.xz` 解包后内嵌的 `7zz`：`bd5765978a541323758d82ad1d30df76a2e3c86341f12d6b0524d837411e9b4a`（本机核验：Mach-O universal x86_64 + arm64） |
| 许可证 | LGPL-2.1+（`src-tauri/assets/7zip-mac/License.txt` 随包附带） |

`7zz` 是单文件可执行（无 7z.dll），`miyin-core::archive` 用它与 Windows 侧同样的注册流程。
macOS 没有内嵌图形「7-Zip 解压工具」（7zFM 只有 Windows 版），诊断命令的 `file_manager`
字段为 `false`；`file_manager` 字段已加入设置页的诊断载荷，界面不展示无入口的提示。

**应用内更新不用 7zz**：`.app` 里的符号链接、可执行位与扩展属性是签名与启动的一部分，
7zz 解出来会丢，所以 `update::apply` 在 macOS 上用系统自带的 `/usr/bin/ditto -x -k` 解 zip
（`xattr` / `open` 同理，都是系统自带，不引入第三方依赖）。

## 前端转盘

**没有第三方转盘依赖。** 轮盘由 `WheelDisc.tsx` 用 SVG 自绘，指针是页面上的 DOM + CSS transform。

## WhiteoutLib 0.3.0

快捷键页通过 [whiteoutlib](https://crates.io/crates/whiteoutlib/0.3.0) 的 CASC 接口只读访问本地游戏资源。Windows 绿色版随包的 [metadata.md](metadata.md#附录--快捷键资源读取组件) 附有完整的 BSD 3-Clause 许可声明。
