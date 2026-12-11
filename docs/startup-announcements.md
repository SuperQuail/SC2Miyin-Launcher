# 启动公告

启动公告独立于 GitHub Release 更新提示。配置在 [`startup-announcements.json`](../ui/src/react/announcements/startup-announcements.json)，随启动器前端一起构建，不会远程下载。默认 `[]`，不弹任何公告。

## 展示规则

- `id`：稳定且唯一的小写标识（字母、数字、点、下划线、连字符，首字符须为字母或数字）。修改文案或版本范围时保留 ID；要让已经看过的人再看一次，发布一个新 ID。重复 ID 只取第一个有效条目。
- `frequency: "once"`：首次弹出就把 ID 记入当前 WebView 用户配置的 `localStorage`。后续匹配版本不再弹同一个 ID，无需额外勾选。清除 WebView 站点数据会重置这份记录。
- `frequency: "each-startup"`：每次新的启动器窗口会话显示一次。切换页签、进出开发者页、最小化后恢复都不会重新显示；浏览器验证时请新开独立会话，不要用刷新模拟重启。存储不可用时至少在当前文档内去重。
- `minVersion` / `maxVersion`：可分别省略，提供的边界均包含在内。比较启动器版本，不是游戏版本，支持 SemVer 和 `1.0.1a4` / `1.0.1b2` / `1.0.1rc1`；`1.0.1a4` 等同于 `1.0.1-alpha.4`，`a10` 晚于 `a9`，正式版晚于同核心版本的预发行版。可带 `v` 前缀，构建元数据不参与比较。无法识别或反向的范围会跳过。
- 合格公告按配置顺序逐个显示，点右上角 × 或按 Esc 继续。已有的全局弹窗优先；排队但尚未显示的公告不会提前记成已看。

## 富文本格式

每条还需要 `title` 和 `blocks`。段落 `paragraph`、小标题 `heading` 的 `spans` 是行内片段数组；列表 `list` 的 `items` 是片段数组的数组，`ordered: true` 表示有序列表。

每个片段必填 `text`，可选 `bold`、`italic`、`underline`（布尔值）、`color`（前景色）、`backgroundColor`（背景色）、`href`（绝对 HTTP/HTTPS 链接，桌面端走系统浏览器）。颜色只接受 `#RGB` 或 `#RRGGBB`。公告顶层的 `closeColor` 用相同规则控制 × 的颜色，省略或非法时使用主题绿色 `--success`。

文本始终按文字显示，不解释 HTML 或 Markdown；任意 CSS、事件属性和未知字段不传入 DOM。无效颜色或链接只移除对应样式或链接，不丢弃正文。没有有效正文的条目不会显示。

## 本地验证

[`startup-announcements.example.json`](startup-announcements.example.json) 是可运行示例，包含不同的前景、背景及关闭按钮色。临时将示例内容放入启动配置（保留原有配置以便恢复），运行 `pnpm -C ui dev` 后在新的浏览器会话打开 `http://localhost:5183/`。示例范围只匹配 `1.0.1a4`；用其他版本测试时调整或删除范围。浏览器中新开独立会话可再次看到 `each-startup`，测试 `once` 时可更换 ID 或清理站点数据。验证后恢复启动配置，不要随正式构建发布示例。
