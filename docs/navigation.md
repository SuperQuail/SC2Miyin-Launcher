# 导航状态

> 实现在 `ui/src/react/lib/router.ts`。相关：AGENTS.md §17（界面改动先渲染）、§18（前端边界）。

## 1. 做法：URL 即状态

页面位置全部写进 URL，组件里的局部 `useState` 不再承担「我在哪」。切换页签、刷新、
深链与浏览器后退因此走同一套机制，不需要每一页各自记来路。

| 项 | 现状 |
| --- | --- |
| 存在哪 | `location.search`：`?view=campaigns&slot=wol` |
| 谁在写 | `navigate()` / `setParams()` / `back()`，以及顶栏切页 |
| 切页 / 刷新 | 都能还原；页面卸载不再丢失位置 |
| 旧入口 | `#room`、`#slot=` 这类 hash 仍在 `parseRoute` 里兼容 |

## 2. 接口

```text
parseRoute(search, hash, devMode): Route        // 纯函数，便于测试
routeSearch(route): string                      // Route -> 查询串，view 排在最前
mergeRoute(route, patch): Route                 // 合并改动；空串表示移除该字段
navigate(patch): void                           // 合并并 pushState（页面级跳转）
setParams(patch): void                          // 合并并 replaceState（页内选中，不积历史）
back(): void                                    // history.back()
useRoute(): Route                               // 订阅 popstate / hashchange，变化即重渲染
```

## 3. 约束

- **只把「位置」放进 URL**：哪一页、哪个战役、哪个版本、安装页按哪套规则预检 ——
  这些都能从库里重建。输入框草稿、滚动位置、hover、拖到一半的状态不进 URL。
- **本地路径绝不进 URL**。URL 会被分享、会留在历史里。
- 一个视图想记住位置，**加一个 URL 字段**（一行），不要再引入一套自己的持久化。
- 页面级跳转用 `navigate()`（可回退），页内选中用 `setParams()`（不积历史）。
  顶栏切页也走 `navigate()`，避免出现第二处写 URL 的代码。
- 战役页与自制战役页共用 `slot` 字段，语义都是「打开了一个东西」；
  自制战役用 `slot=custom` 加 `variant`，不拼接 `custom:` 这类复合值。
- 安装页不再持有 `installReturn`：装完或返回都调 `back()`。

## 4. 验收

1. 战役页 → 进入某个战役 → 刷新 → 仍停在该战役。
2. 战役页 → 进入某个战役 → 安装页 → 装完 / 返回 → 回到该战役，而不是列表。
3. 自制战役页装完 → 回到自制战役页（同一机制，无单独适配）。
4. 浏览器演示模式里后退 → 回到上一处。
