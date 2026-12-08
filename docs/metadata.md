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
