# 第三方素材说明

本目录下的美术素材**不属于本项目代码的授权范围**，请勿单独再许可或用于其它项目。

## 1. 战役美术（`campaigns/` 与 `backdrop.jpg`）

| 文件 | 内容 |
| --- | --- |
| `campaigns/wol.jpg` | 《星际争霸 II：自由之翼》标题图 |
| `campaigns/hots.jpg` | 《星际争霸 II：虫群之心》标题图 |
| `campaigns/lotv.jpg` | 《星际争霸 II：虚空之遗》主视觉 |
| `campaigns/lotv-prologue.jpg` | 《虚空之遗》序章美术 |
| `campaigns/nco.jpg` | 《诺娃隐秘行动》美术 |
| `backdrop.jpg` | 《星际争霸 II》主视觉（默认壁纸，同时加入随机壁纸池） |

**版权归属**：以上均为 Blizzard Entertainment, Inc. 的版权作品与商标。

**使用方式**：仅用于**标识性使用**（nominative use）—— 让用户在本启动器中一眼认出
某个自制战役归属于哪一部资料片。启动器不销售、不再分发这些素材，也不声称对其拥有权利。

### 1.1 转盘指针（`wheel/`）

| 文件 | 内容 |
| --- | --- |
| `wheel/dajiaozhu-pointer.png` | 《星际争霸 II》大主教头像，用作转盘指针 |

版权归属同样为 Blizzard Entertainment, Inc.；只用于转盘的标识性装饰，不单独再许可。

### 1.2 壁纸池（`wallpapers/`）

| 文件 | 内容 |
| --- | --- |
| `wallpapers/wallpaper-1.jpg` 至 `wallpaper-9.jpg` | 随机壁纸池图片 |

由项目维护者提供，用于启动器背景的随机展示与手动选择，版权归原提供者所有。
用户导入的自定义壁纸保存在个人数据目录的 `backgrounds/` 下，不随应用分发。

**注意**：原始下载时未记录逐条的来源 URL 与授权条款（`assets-staging/` 未入库）。
若要公开发布到 GitHub 或其它渠道，请先自行评估 Blizzard 的素材使用条款；
如无法接受该风险，建议替换为自制插画或纯色/渐变占位图
（只需替换 `ui/public/campaigns/*` 并重跑 `scripts/prepare-assets.py`）。

## 2. 弥音立绘（`miyin/`）

| 文件 | 用途 |
| --- | --- |
| `miyin/wink.png` | 封面看板娘（首页看板） |
| `miyin/chibi.png` | 品牌头像、安装对话框 |
| `miyin/portrait.png` | 「关于」立绘，同时用于生成应用图标 |
| `miyin/cry.png` | 空状态插画 |

由项目作者提供，用于「弥音启动器」自身的形象。项目正式选择许可证时，
应同时明确这组立绘的授权方式（建议在仓库根目录的 `LICENSE` 之外单独声明）。

## 3. 弥音鼠标指针（`cursors/miyin/`）

| 文件 | 内容 |
| --- | --- |
| `cursors/miyin/pointer/*.png` | 弥音 · 绯红星晶刃（Crimson Air）v0.1.0 角色版 17 项指针的 32 px 静帧 |

来自独立仓库 [HXHndj/miyin-cursor](https://github.com/HXHndj/miyin-cursor) 的 v0.1.0 发布包，
用于设置页的「启动器内使用自定义鼠标指针」：PNG 取自每个 `.ani` 首帧内嵌的 32 px 档。
系统安装用的整套 `.ani` 原件放在 `crates/miyin-core/assets/cursors/`（编译时内嵌）。

## 4. 素材的再生成

```bash
python scripts/prepare-assets.py   # 压缩为 Web 尺寸，输出到 ui/public/
python scripts/prepare-icons.py    # 由立绘生成 src-tauri/icons/
```

原始素材放在 `assets-staging/`（已加入 `.gitignore`，不入库）。
