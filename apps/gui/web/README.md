# Bili23 Downloader 3.x UI demo

纯前端的 UI demo：**全部是模拟数据，不接 Rust 后端、不接 Tauri、不请求任何外部资源**（封面与图标都是本地生成的占位图形）。目的是定下 3.x GUI 的样式、布局与配色，作为 P5 的参照。设计说明见 [docs/ux/02-ui-design.md](../../docs/ux/02-ui-design.md)。

> 【已定·2026-12-04】P5 的界面在这份 demo 的基础上实现：它的代码就是 P5 前端工程的起点。业务语义一律调用 core（ADR-008）；demo 中哪些是前端假实现、P5 要改为调用哪个用例，见设计说明第 6.1 节。前端工程放在哪个目录、这个目录届时移走还是保留，在 P5 执行清单中定。

## 运行

需要 Node 24 与 pnpm 10（`package.json` 的 `packageManager` 锁定为 pnpm 10.34.9；可用 `corepack` 启用）。

```powershell
pnpm --dir prototypes/ui-demo install
```

```powershell
pnpm --dir prototypes/ui-demo dev
```

浏览器打开 http://localhost:5823 。在 Claude Code 桌面版里也可以用 `.claude/launch.json` 的 `ui-demo` 配置预览。

类型检查：`pnpm --dir prototypes/ui-demo typecheck`。

## 怎么看

- 标题栏右侧的调色板图标打开"外观"抽屉：主题风格（晴空 / 放映厅 / 简约）、明暗、强调色、卡片样式、动态效果，与"设置 › 外观"同步。下面的"仅用于演示"一组可以切换窗口按钮（Windows / macOS）和登录状态，打开扫码登录、首次启动告知等不常见的界面。
- 链接参数可以直达某个状态（便于截图与讨论），例如：
  - `?dir=cinema&mode=dark&page=library`、`?dir=minimal&mode=light`
  - `?dir=fluent&mode=light&tab=s-batch&view=tree`
  - `?card=below&nav=expanded&accent=E08A1E`
  - `?dialog=login`、`?dialog=firstrun`、`?login=0`、`?os=mac`
- 解析页预置 4 个标签页：番剧（含"链接指向"的目标条目与库内状态）、合集（含多P 稿件）、批量解析（3 个来源，其中 1 个失败、1 个部分加载）、1500 条投稿（看虚拟列表）。试试选择表达式 `1-10 !2`，然后 Ctrl+Enter 下载。

## 目录

```
src/
  theme/       主题风格、强调色色阶、动效 token（设计 token 的单一来源）
  store/       Zustand 状态（界面偏好持久化到 localStorage）
  mock/        虚构的模拟数据
  components/  封面占位、徽标、带吸顶分组的虚拟列表、外观选择器、"飞入下载"动效
  shell/       主框架（标题栏、导航）、外观抽屉
  search/      全局搜索
  pages/       解析、下载、媒体库、命名规则、设置
  dialogs/     扫码登录、首次启动告知
```
