# 弥音战役包的 metadata 约定

将 UTF-8 编码的 `metadata.json` 放在包根，与 `Maps/`、`Mods/` 同级。以下是自制战役的示例。

```json
{
  "name": "我的战役",
  "author": "作者名",
  "version": "1.0.0",
  "campaign": "custom",
  "description": "导入后启用此版本，再点击「开始游戏」。",
  "miyin": {
    "format": 3,
    "id": "author.my-campaign",
    "main_map": "Maps/CustomCampaigns/我的战役/01.SC2Map",
    "doc": "docs/攻略.pdf"
  }
}
```

- `name`、`author`、`version` 分别填写显示名、作者和版本号。用同一个 `miyin.id` 标识同一战役的各个版本。
- `campaign` 指定归属。自制战役填 `custom`。官方改版可填 `WOL`（自由之翼）、`HOTS`（虫群之心）、`HOTSEVO`（进化）、`LOTV`（虚空之遗）、`LOTVPROLOGUE`（序章）或 `NCO`（诺娃隐秘行动）。
- `miyin.main_map` 指定自制战役的入口地图。`description` 写简介与简短用法。需要详细手册时，将 PDF 放入包内并在 `miyin.doc` 声明路径。没有手册可省略 `doc`。
- 入口地图和文档路径都相对导入后的版本目录，使用 `/` 分隔。绝对路径、盘符和 `..` 不受支持。带控制面板的包按提升 `content.root` 后的目录结构填写路径。
- CCM 格式仍支持 `metadata.txt`，每行填写一组键值，如 `title=我的战役`、`campaign=custom`、`desc=战役简介`、`doc=docs/攻略.pdf`。两种文件同时存在时优先读取 `metadata.json`。

补丁、封面和控制面板字段见 [包格式规范](https://github.com/SuperQuail/SC2Miyin-Launcher/blob/main/docs/package-format.md)。

## 用命令行制作增量补丁

Windows：从同版本的发行页下载并解压独立 CLI 附件 `miyin-cli-<版本>.zip`。CLI 不在启动器主包中，也不需要先安装启动器。打开 PowerShell，进入 CLI 解压目录，运行 `.\miyin-cli.exe patch --help`。从源码构建可使用 `cargo build --release -p miyin-cli`，产物为 `target/release/miyin-cli.exe`。

下面以解包后的战役目录为例。源目录中的 `Maps/` 与 `Mods/` 对应接收方版本目录中的同名目录。**先用已发布的 1.0.0 内容创建基线，再修改源文件。** 索引和输出目录均放在源目录之外；输出目录须提前创建。

```powershell
New-Item -ItemType Directory -Force 'D:/补丁输出' | Out-Null
.\miyin-cli.exe patch init --source 'D:/战役源' --index 'D:/补丁输出/baseline.json' --mod-name '我的战役' --version 1.0.0 --dir Maps --dir Mods
# 将 D:/战役源 更新至 1.1.0，然后预览和导出：
.\miyin-cli.exe patch preview --index 'D:/补丁输出/baseline.json' --to 1.1.0 --pretty
.\miyin-cli.exe patch export --index 'D:/补丁输出/baseline.json' --to 1.1.0 --output-dir 'D:/补丁输出'
```

- `init` 对所选文件计算 SHA-256，生成基线索引，不覆盖已有索引。可重复指定 `--dir` 或 `--file`，参数为相对源目录的路径，使用 `/`；两项都不指定时跟踪整个源目录。源目录根部的 `.miyinignore` 支持 Git 忽略语法；后来被忽略的文件不会因此变成删除项。
- 可重复指定 `--remap '源前缀=目标前缀'`，最长前缀优先。例如 `--remap '=Mods/我的模组.SC2Mod'` 可把源目录内容放到该 `.SC2Mod` 目录内；`--remap 'components='` 可去掉 `components/` 这一层。
- `preview` 返回新增或修改的 `writes` 和待删的 `deletes`，不写入索引。`export` 重新扫描并打包全部当前变更；没有变更时不导出。文件名形如 `patch-1.0.0-1.1.0.zip`，已存在则加 `-2` 等后缀；ZIP 写成后推进索引。保留索引以制作下一版，分发时只发送 ZIP，不发送索引。
- 默认严格校验内容。`preview` 和 `export` 可用 `--fast` 复用大小和修改时间均未变的文件哈希；若编辑工具会保留修改时间，或无法确认时间戳是否可靠，发布前应省略 `--fast`。导出仍会核对写入载荷的字节数与哈希。
- 成功时退出码为 `0`，stdout 是 JSON：`init` 返回 `index`、`version` 和文件数 `files`，`preview` 返回补丁清单，`export` 返回 ZIP 的 `path` 和 `manifest`。`--pretty` 只改变 JSON 缩进。参数或执行失败返回 `2`，原因写入 stderr。若 ZIP 已写成但索引更新失败，已写成的 ZIP 会保留，索引不会推进。

## 增量补丁 ZIP（v1）

增量补丁不是完整战役，也不是原来的覆盖层补丁。在弥音的安装页选择补丁 ZIP，然后选择已导入且已停用的战役版本。补丁的 `mod_name` 须匹配该改版的显示名或注册 ID（如完整包的 `miyin.id`），且改版当前版本须是补丁支持的起始版本。安装前可预览写入和删除。需要回退时，在安装阶段保留版本备份，之后可从该版本的详情页回退。

单个补丁在 ZIP 根目录包含 UTF-8 JSON 清单 `miyin-patch.json`：

```json
{
  "format": 1,
  "mod_name": "我的战役",
  "from_version": "1.0.0",
  "to_version": "1.1.0",
  "writes": [],
  "deletes": ["Maps/CustomCampaigns/我的战役/废弃.SC2Map"]
}
```

- `from_version` 是适用的基线版本，`to_version` 必须更高。只有删除项的补丁也有效。
- 写入项包含 `path`（相对于接收方版本目录）、`size`（字节数）和 `sha256`（64 位小写十六进制）；对应完整文件放在 ZIP 的 `payload/<path>`。补丁替换整个文件，不对单文件内部做字节差分。
- 删除项只记录路径，不携带文件。同一目标不能同时写入和删除，不接受大小写冲突、绝对路径、`..` 或反斜杠。安装时校验载荷大小与 SHA-256。
- 工作台可把多段单补丁合为聚合 ZIP。根清单 `miyin-patch-aggregate.json` 的 `patches` 列出子 ZIP 与各自的起止版本，`plans` 为每个支持的起始版本列出按顺序应用的子 ZIP，终点为清单的 `to_version`。CLI 上述三条子命令生成的是单补丁，不生成聚合包。

---

## 附录 · 快捷键资源读取组件

启动器用 [WhiteoutLib](https://github.com/FernandoS27/WhiteoutLib) 的 Rust 绑定 `whiteoutlib 0.3.0` 从本机游戏安装目录读取快捷键、命令卡和图标。

```text
BSD 3-Clause License

Copyright (c) 2026, Fernando Sahmkow

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
