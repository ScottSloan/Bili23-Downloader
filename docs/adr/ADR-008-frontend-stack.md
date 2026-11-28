# ADR-008 前端技术栈

| 项 | 内容 |
|---|---|
| 状态 | **部分接受**：框架和组件库（Fluent UI React v9）已定；其余库的选型为提议，在 U2 定稿 |
| 日期 | 2026-11-28 |
| 关联 | Plan 8.2（U2）、9.3；P1-8；ADR-006 |

## 背景

- 3.x 的 GUI 基于 Tauri 2，不复刻 2.x 的界面，目标是简洁、美观、带动画【已定】。
- 前端最难的几块是：
  - 封面视图与树视图之间的切换动画；
  - 拖拽式的可视化命名编辑器；
  - 1000 条以上数据的虚拟列表和树；
  - 多标签解析页。
- 开发会大量借助 AI，所以生态成熟度和资料丰富程度都是重要的考量。

## 决策

### 已定

- **React + TypeScript + Vite**，构建为纯静态的单页应用（SPA），由 Tauri 加载。
- **不用 Next.js**。原因有两个：Tauri 只加载静态资源，服务端渲染和路由约定都用不上；另外它和代号"Next"同名，交流和搜索时容易混淆。
- TypeScript 开启 `strict`。

### 提议（U2 定稿）

| 用途 | 首选 | 备选 / 说明 |
|---|---|---|
| 包管理 | pnpm | — |
| 动画 | 时长和缓动统一使用 Fluent 的 motion token；进出场动画用 Fluent 自带的 motion 组件；布局动画和共享元素过渡（封面视图与树视图切换、标签切换）用 Motion（原 Framer Motion） | 统一遵守 `prefers-reduced-motion`（系统设置"减少动态效果"时降级） |
| 拖拽 | dnd-kit | 用于命名编辑器：token 排序、嵌套可选段，支持键盘操作 |
| 虚拟列表 / 树 | TanStack Virtual；树结构优先评估 Fluent 的 `Tree` / `FlatTree` 加 TanStack Virtual 的组合，react-arborist 作备选 | 以 U2 spike 中 1000 条以上数据加动画的帧率为准；优先用 Fluent 组件，保证视觉一致 |
| 组件基础 | **【已定】Fluent UI React v9**（`@fluentui/react-components`），图标用 `@fluentui/react-icons`，样式用其自带的 Griffel（CSS-in-JS） | 不引入 Tailwind 和 shadcn，避免两套样式体系并存；设计 token 基于 Fluent 主题（品牌色色阶 + 明暗主题）扩展 |
| 客户端状态 | Zustand | 高频进度事件按 selector 订阅，避免整棵组件树重渲染 |
| 调用 core | TanStack Query 封装 Tauri command；事件用 Tauri event 订阅 | 与 ADR-006 的"快照 + 增量事件"模型对应 |
| 类型 | tauri-specta 从 Rust DTO 生成 TS 类型和调用函数 | 禁止手写 DTO 类型。【R4】tauri-specta 目前只有 RC 版，正式版要等上游发布。在那之前，先锁定 RC 版本，并准备好退路：改用 `specta` 或 `ts-rs` 只生成类型，命令调用则手写一层很薄的封装 |
| 国际化 | i18next（或 FormatJS） | 文案键与 core 的错误码对应（ADR-006）；方案随 P2-13 一起定 |
| 代码规范 | ESLint + Prettier，或 Biome | P5 开始前定 |
| 测试 | Vitest + Testing Library（组件）、Playwright（视觉回归）、tauri-driver（端到端） | 与 Plan 10.2 对应 |

### 前端职责边界（与 ADR-006 配套）

- **前端可以持有**：视图状态（视图模式、展开 / 折叠、排序方式、当前标签页）、选中状态、表单的编辑草稿、动画状态。
- **前端不可以实现**：命名渲染、筛选与去重的语义、配置校验规则、任务状态推导、错误文案以外的业务判断。这些一律调用 core。
- 表单可以做即时的格式提示，但**最终校验以 core 的返回为准**。
- **纯界面偏好**由 GUI 自己持久化，例如列宽、视图模式、隔行底色、浮动工具栏、窗口尺寸（【提议】，依据 R1）。存储位置是数据目录下 GUI 专用的文件，例如用 Tauri store 插件写入 `ui.json`，不放进 core 的配置。原因是 CLI 不需要这些设置，core 的配置 schema 只保留影响行为的项目。按 R1 的统计，2.x 的 109 个配置项中，有 23 项应当归入这一类。

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| Vue 3 | 上手快，国内贡献者多，响应式模型天然适合高频更新；但在布局动画、复杂拖拽和官方 Fluent 组件这三点上，生态比 React 弱一档。维护者已选定 React |
| Svelte / Solid | 运行时性能好，但组件生态和 AI 辅助的资料明显更少 |
| Slint / egui 等原生 Rust GUI | 只作为 Tauri spike 不通过时的备选（Plan 9.3） |

## 后果

- 贡献者需要熟悉 React 和 TypeScript。为降低门槛，CONTRIBUTING 中提供前端目录结构和组件约定。
- 高频事件必须在 core 侧节流（ADR-006），否则 React 的重渲染开销会显现出来。
- 选定 Fluent UI v9 后，界面会自然贴近 Windows 11 的视觉语言，和 2.x（PySide6-Fluent-Widgets）的风格有延续性。代价有两个：
  - macOS 和 Linux 上也会呈现 Fluent 风格，需要在 U2 中确认三个平台的观感都可以接受，比如字体回退、标题栏和窗口效果；
  - Fluent 内置组件不能满足的交互（命名编辑器的 token 块、封面卡片），要在 Fluent token 体系内自行实现。
- 窗口材质效果（Windows 上的 Mica / Acrylic，macOS 上的 vibrancy）由 Tauri 的窗口效果 API 提供，与 Fluent 的半透明表面配合使用。#508 的问题要在 U2 spike 中验证。

## 验证方式（U2 spike 的门槛）

- 三个平台的 WebView 中，1000 条以上数据的列表在滚动时，以及封面视图与树视图切换时，帧率达到 U2 设定的目标（暂定 ≥ 50 fps，低端机 ≥ 30 fps）。
- 命名编辑器原型能完成：拖拽排序、嵌套可选段、键盘操作，并实时调用 core 的预览接口。
- 生产构建的前端资源体积不超过 U2 设定的预算。
