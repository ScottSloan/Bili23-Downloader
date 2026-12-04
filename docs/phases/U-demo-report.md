# UX 轨道阶段报告：UI demo

| 项 | 内容 |
|---|---|
| 阶段 | UX 轨道：UI demo（覆盖 U0、U1 与 U2 的视觉部分） |
| 会话 | [UI demo：参考 2.x 与三个竞品定样式布局](claude://claude.ai/epitaxy/local_266ee6c2-64ac-4f4f-92b5-d460bb798fcd)（由规划会话发起） |
| 起止 | 2026-12-01 ～ 2026-12-04（初版 2026-12-01 完成；PR #567 开着期间按你的意见与 IvanHanloth 的打磨持续调整） |
| 执行清单 | 会话开始时给出，你回复"按建议执行"：调研方法、demo 放在 `prototypes/ui-demo/`、页面与深度（深 / 中 / 浅三档）、给 2～3 套视觉方向、产出文档、对 U0～U2 的影响、pnpm 用 corepack 启用 |
| 结论 | **UI demo 完成**。大方向已定（主题风格"晴空""放映厅"可切换、强调色可自定义、卡片样式可选），细节在 PR #567 期间打磨完（02-ui-design D6～D32）。2026-12-04 你确认定稿：**P5 的界面在 demo 的基础上实现**（D33）。U0、U1 与 U2 的视觉部分由 demo 覆盖；**U2 只剩 Tauri 技术验证** |
| 分支 | `claude/ui-demo-next`（基于 `origin/next` @ `f01ff29c`，期间合并过 `next`），全阶段一个 PR：[#567](https://github.com/ScottSloan/Bili23-Downloader/pull/567)（IvanHanloth 的打磨经 #568、#574 合入这个分支） |

## 1. 完成了什么

- **调研**：2.x（PySide6）的界面结构与代码注释里"绕了远路"的线索；三家竞品（A `lanyeeee/bilibili-video-downloader`、B BiliFlow、C `j4rviscmd/bilibili-downloader-gui`，均为 MIT 许可，只借鉴思路）在布局、解析与选集、下载列表、设置、配色、动效、媒体库、命名、登录上的对比，以及借鉴 / 避免清单。见 [docs/ux/01-research.md](../ux/01-research.md)。
- **demo**：`prototypes/ui-demo/`，Vite + React 19 + TypeScript（strict）+ Fluent UI React v9 + Motion + dnd-kit + TanStack Virtual + Zustand，pnpm 10.34.9（ADR-008）。全部是模拟数据，不接 Tauri，不请求外部资源。页面：
  - 主框架：自绘标题栏（全局链接框 Ctrl+L）、窄栏 / 展开式导航、页面过渡；
  - 多标签解析：4 个预置标签（番剧、合集、批量解析、1500 条投稿）；卡片 / 列表视图切换与共享元素过渡；分组标题吸顶；三态选择；选择表达式与快捷选择；目标条目"链接指向"；库内状态徽标；底部 Dock（Ctrl+Enter）；下载选项对话框（媒体信息可预览）；查重汇总对话框；"飞向下载"动效；空状态与骨架；
  - 下载列表：1200 条虚拟列表，按状态分区吸顶，进度与阶段，批量操作；
  - 可视化命名编辑器：规则库、目录层与文件名行、变量 / 文字 / 可选段芯片、dnd-kit 拖拽与键盘操作、格式化器链、预览与诊断、只读文本视图；
  - 媒体库：海报墙 / 列表、文件状态、离线磁盘提示、作品详情抽屉；
  - 设置：分组导航（滚动联动）、外观（主题风格、明暗、强调色、卡片样式、导航栏、减少动态效果）等；
  - 对话框：扫码登录、首次启动告知。
- **视觉方向**：初稿给出三套（晴空、樱桃汽水、放映厅），按你的反馈定为可切换的主题风格 + 可自定义强调色 + 可选卡片样式，界面偏好本地持久化。PR 开着期间按你的意见继续调整（02-ui-design 第 0 节 D6～D11）：樱桃汽水的展开式导航与染色表面并入晴空；下载页顶部改为当前速度；解析框加底色；封面占位改为 2.x 式的灰色；下载选项改回弹出式对话框（媒体信息可预览）；新增第三套主题风格"简约"（macOS 式，侧栏贯通、无底框卡片）。之后又做了：设置里的默认视图、下载页的筛选与排序（D12～D14）；直接拖动框选、命名规则改为设置的子页面（D16、D17）；收藏入口改为解析页的新标签页（D18）；下载页只显示速度值、任务卡片补齐 2.x 的信息（D19）；列表视图补回 2.x 的多列、列可自定义（D20）；拖动的读屏提示改为中文（D21）。IvanHanloth 的打磨见 D22～D32（全局搜索框、会话头、标签页、选项行、对比度、导航顺序等）。
- **设计说明**：[docs/ux/02-ui-design.md](../ux/02-ui-design.md)：设计原则、信息架构与布局、视觉系统（设计 token）、界面偏好、动效规范、给 P5 的提示、待定事项。
- **其他**：合规扫描范围加入 `prototypes/`（`xtask/compliance-rules.toml`）；`.gitignore` 加入 `node_modules/`、`*.tsbuildinfo`、`/.playwright-mcp/`；`.claude/launch.json` 提供 `ui-demo` 预览配置；STATUS、Plan 附录 B-13、CLAUDE.md 同步。

## 2. 验收

UI demo 没有 Plan 中的正式验收行；按执行清单与你的评审：

| 项 | 结果 |
|---|---|
| 竞品七个维度 + 借鉴 / 避免 | ✅ 01-research 第 2 节 |
| 页面范围与深度 | ✅ 执行清单中列出的页面全部可交互 |
| 视觉方向 | ✅ 你已选定（02-ui-design 第 0 节） |
| 明暗主题、`prefers-reduced-motion` | ✅ 两种主题风格各有明暗；减少动态效果跟随系统，也可强制开 / 关 |
| 模拟数据虚构、无外链、无凭据 | ✅ 标题与 UP 主均为编造；封面与图标为本地生成的图形；不出现 Cookie 或令牌 |
| 合规（ADR-000） | ✅ `cargo xtask check-compliance`：错误 0（扫描范围已含 `prototypes/`，并用探针文件确认 `.ts` 会被扫描）；界面上无权限条目只显示"无权限"并禁止勾选，画质只列当前账号可播放的档位 |
| 类型检查 | ✅ `pnpm --dir prototypes/ui-demo typecheck`（TypeScript 7.0，strict） |
| 浏览器控制台 | ✅ 无错误（只有 Fluent Slider 内部一条浏览器的弃用警告） |

按约定，纯前端 demo 不跑 Rust 测试。

## 3. 偏离计划的地方

| 项 | 原计划 | 实际 |
|---|---|---|
| UX 轨道的划分 | U0 → U1 → U2 各开一个会话（Plan 附录 B-13） | 一个 UI demo 会话覆盖 U0、U1 与 U2 的视觉部分；U2 只剩 Tauri 技术验证 |
| U0 的前提 | 维护者先给出"PySide6 下绕了远路的 UI 点" | 不再作为前提；线索从 2.x 代码注释中整理，维护者对照 demo 补充（01-research 第 1.2、1.3 节） |
| U1 的产出 | 线框图与流程图 | 可交互 demo + 02-ui-design 第 2 节 |
| 能力对齐清单 | U0 或 P5 开头 | 挪到 P5 开头 |
| 阶段报告文件名 | `Un-report.md` | `U-demo-report.md`（覆盖多个 U 阶段） |

## 4. 遗留问题

- W24（STATUS 第 3 节）：UX-1～UX-5，包括核心流程步数 N 的提议、"收藏夹"入口、自定义强调色的对比度兜底、设置页搜索、三平台观感。
- demo 未实现：命名编辑器跨行拖拽与拖入可选段、FirstOf 容器、文本视图编辑；短信登录；文案未抽成 i18n 资源。这些属于 P5。
- 细节打磨已在 PR #567 期间完成，2026-12-04 你确认定稿；P5 中再有调整，以 demo 和 02-ui-design 为准并补记决定。

## 5. 过程中的发现

- 本机 Node 装在 `E:\Software\Node.js`，需要管理员权限才能写入，`corepack enable` 默认失败；改为把 shim 装到用户目录 `AppData\Roaming\npm`。最新的 pnpm 12 改为原生二进制分发，本机 corepack 0.34 无法运行，因此锁定 pnpm 10.34.9。
- 后台（不可见）的 WebView 中 `requestAnimationFrame` 与动画可能完全不执行：状态切换不能依赖 rAF，动画元素要有超时兜底（已写进 02-ui-design 第 6.2 节）。Tauri 窗口最小化时同理。
- 虚拟列表中给封面常驻 `layoutId` 会让滚动触发布局动画；只在切换视图的瞬间开启。
- demo 的命名变量名已对照 `crates/naming/src/catalog.rs` 使用真实名称（`leaf_title`、`episode_number`、`uploader` 等）。

## 6. 工期

一个会话内完成（2026-12-01），竞品调研由三个子代理并行。

## 7. 给下一步的提示

- **U2 技术验证**（STATUS 第 6.3 节）：用 demo 的解析页（1500 条投稿标签、卡片 / 列表切换）作为三平台 WebView 帧率测试的基准页面；开始前定 W23。
- **P5**：先读 02-ui-design 第 6 节。【已定·2026-12-04】P5 的界面在 demo 的基础上实现：demo 的代码就是前端工程的起点，按第 6.1 节把假实现逐项换成 core 用例与事件；前端目录与 demo 目录的去留在 P5 执行清单中定。
