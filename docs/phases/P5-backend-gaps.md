# P5 界面接入：后端缺口清单

> 2026-12-15，分支 `feat/p5-gui`。本文记录 GUI（`apps/gui`）接入 core 时，因为后端还没有对应的用例、字段或能力而
> **没有接入、只做了近似实现、或者暂时去掉**的功能。每条写明界面现在的做法与缺的是什么；已经登记在
> [deferred-items.md](../deferred-items.md) 的，注明条目编号。
>
> 【事实】均对照 `crates/app`、`crates/domain`、`crates/store` 当时的源码核实。

## 1. 已经接入的部分（概览）

| 界面 | 用到的 core 用例 / 事件 |
|---|---|
| 宿主 | `App::start`、`bootstrap`、`ensure_tasks_mode`（启动失败后可从状态横幅重试：宿主命令 `task_service_start`）、`restore_sessions`、定时 `sweep_dormant`、退出时 `shutdown`；全部事件经 `core://event` 转发 |
| 外壳 | `system.version`、登录状态、风控暂停与继续（`task.run`）、`cover://` 封面缩略图 |
| 登录 | 扫码（`login.qr_*` + `login.qr_state_changed`）、短信（`login.captcha` → 极验 → `login.sms_*`）、退出登录 |
| 设置 | `config.get / set / reset / schema / export`、`system.doctor`、`system.check_update`、`system.paths` |
| 解析 | `parse.open_session / add_sources / load_more / load_range / load_all / refresh / session_snapshot(tree) / resolve_nodes / close_session / list_sessions`、`parse.*` 与 `operation.finished` 事件、`selection.resolve`、`media.stream_options / stream_preference`、`task.create`、`library.lookup` |
| 下载 | `task.list / get / counts / pause / resume / retry / cancel / remove / resolve_conflicts`、`task.*` 事件 |
| 媒体库 | `library.list / item / roots / check / find_moved / adopt / reveal / accept_changed / remove_records / relocate_preview / relocate_commit`、`library.*` 事件 |
| 全局搜索 | `library.list(text)`；任务与解析结果用前端已加载的数据 |

## 2. 缺口

### 2.1 没有接入（界面上明确标注或去掉）

| # | 功能 | 界面现在的做法 | 缺的是什么 | 条目 |
|---|---|---|---|---|
| G1 | 命名规则编辑器、规则库、按内容类型绑定规则 | **已接入（2026-12-23）**：规则库、绑定、变量目录、校验与预览、文本视图、2.x 规则转换都用 `naming.*`；下载选项可以临时改用一条规则并预览路径 | 可视化视图还不能编辑 FirstOf 与跨行拖动（可以在文本视图里改） | P5-04、P5-22 |
| G2 | 起始页"我的收藏"中的追番；全局搜索的"收藏"分组 | 稍后再看、历史记录用 core 的伪链接；自己的收藏夹与订阅的收藏夹、合集已经接入（2026-12-16：新用例 `account.folders`，取 P11、P12，略去已失效的合集）；追番不列出；搜索没有"收藏"分组 | 追番（P13）的 app 用例；全局搜索按收藏夹名字搜索要用 `account.folders` 的结果（前端还没有接） | P5-08 |
| G3 | 通知收件箱（sticky 通知的列表与关闭） | **已接入（2026-12-23）**：标题栏的铃铛列出没有处理的通知，可以关闭、前往对应设置；新增启动自检（FFmpeg、默认保存位置） | 自动检查更新的提示（`system.update_available` 还没有发出方） | P5-22 |
| G4 | 设置页"导出诊断包" | **已接入（2026-12-23）**：`system.doctor_bundle` | — | P5-17（已完成） |
| G5 | 设置页"备份设置" | **已接入（2026-12-23）**：导出、导入都有，导入由 core 迁移、校验并先备份 | — | P5-23（已完成） |
| G6 | 设置页"启动时检查文件"、"全部下载完成后（关机 / 睡眠）" | 去掉 | 没有对应的配置项与功能 | 新 |
| G7 | 设置页"界面语言"、窗口"云母 / 亚克力"效果 | 去掉 | GUI 的多语言（core 的错误文案已按错误码在前端翻译）；云母效果需要宿主接 `window-vibrancy`，不属于 core | 新（多语言参见 P5-29 的 CLI 部分） |
| G8 | 下载选项里的"字幕语言"、这一次"不合并音视频" | 去掉 | `CreateOptions` / `ExtrasOverride` 没有字幕语言与合并开关的覆盖项（合并只有全局配置 `postprocess.merge`） | 新 |

### 2.2 前端做了近似实现（core 补上后应改为直接使用）

| # | 功能 | 界面现在的做法 | 缺的是什么 | 条目 |
|---|---|---|---|---|
| G9 | 解析列表上每一项的"已下载 / 排队中 / 正在下载" | **已接入（2026-12-23）**：core 随节点给出 `library_state` / `task_state`，变化时发 `parse.nodes_updated`；还没有展开的稿件按分P汇总；下载进度仍取自下载任务列表 | 选择表达式 `not-in-library` 用同一套汇总规则（2026-12-23） | P5-18 |
| G10 | 解析结果的刷新 | 收到会话的 `parse.*` 事件后，合并成一次 `parse.session_snapshot(tree)` 读整棵树，再在前端换算成视图模型 | 事件里已有增量的节点，但树投影的位置（父子、深度）需要整树才能还原；大会话（几千条）每次重读整棵树，性能待实测 | 新 |
| G10b | 平铺视图的分组标题、筛选、排序、计数 | 都在前端对已加载的节点做（只影响显示） | 平铺投影中的分组标题项；core 侧的筛选 / 排序 / 计数 | P5-20 |
| G11 | 默认勾选 | 用快照里每个来源的 `suggested` | 2.x `auto_select_mode` 那样的默认勾选策略（现在 core 只有"有目标取目标，否则全选"） | P5-20 |
| G12 | 条目的"试看""充电专属"等标记 | 只显示角标原文（`badge`） | 节点 / 条目 DTO 上的 `flags`（`ItemFlags` 只定义了类型） | P5-20 |
| G13 | 事件载荷的类型 | `web/src/core/events.ts` 中按 core 的 `publish` 调用手写 | 各事件 `payload` 的 JSON Schema（现在是 `serde_json::Value`），以便和 DTO 一样生成 | 新 |
| G14 | 配置的读写 | 只按点分键读写（`useConfigValue("extras.cover", …)`），没有类型 | `bili23-store::Config` 不在 domain 的 DTO 里，没有生成的 TypeScript 类型；`config.schema` 是运行时的，不能用于编译期检查 | 新 |
| G15 | 查重各情形可选的动作 | 照 `DedupCase::allowed_actions` 抄在 `web/src/model/dedup.ts`，写入时由 core 校验 | 查询各情形允许动作的用例（或把它放进 `config.schema`） | 新 |
| G16 | 下载选项对话框里各档画质 / 编码 / 音质的体积 | 前端按流的 `size`，没有时按码率 × 时长估算，只用于显示 | `media.stream_options` 只给按偏好选中的那一路的 `estimated_bytes`；每一档的估计可以由 core 给出 | 新（小） |
| G16b | 条目能不能下载 | 前端结合当前账号（是否登录、是否大会员）换算角标：大会员账号的“大会员专享”、已登录账号的“需要登录”视为可以下载；付费、充电、地区等标“可能无权限”但仍可勾选，由服务器取流时判定 | core 的 `availability` 只按角标原文推出（`crates/app/src/session.rs:59`），不看账号；应在 core 中结合账号给出，或另给“对当前账号是否可播放” | 新（2026-12-15 大会员账号番剧正片被置灰的问题由此而来） |
| G17 | 全局搜索里识别粘贴的链接 | **已接入（2026-12-23）**：`parse_find_links` 由 core 识别，前端正则已删除；解析输入框与 CLI 也能直接粘贴分享文案；设置 › 解析新增"识别剪贴板中的链接"（默认关闭） | — | P5-32 |

### 2.3 数据字段不足（界面上留空或用占位）

| # | 位置 | 缺的字段 | 现在的显示 |
|---|---|---|---|
| G18 | 下载任务卡片 | `TaskSummary` 没有 UP 主、时长、来源标题（封面已补：2026-12-15 加了 `cover`，取自任务规格中建任务时的封面快照） | 标题下只显示加入时间；标签里显示内容类型 |
| G19 | 媒体库 | L1 的条目没有封面、UP 主、作品层级（多集归到一部作品）；`LibraryListQuery` 不能按状态筛选 | 占位海报；按条目（来源键）列出；状态筛选在前端对已读出的列表做（封面与作品层级属于 P6 的 L2） |
| G20 | 媒体库文件夹 | `RootView` 没有"现在是否可达"；只有 `library.root_reachability_changed` 事件 | 只有收到事件说不可达的文件夹才显示"未找到"横幅；刚启动时不知道 | 新 |
| G21 | 设置页代理 | **已接入（2026-12-23）**：`App::set_proxy_password / proxy_password_saved`，密码只进系统凭据库；CLI 为 `config proxy-password` | — | 已完成 |

### 2.4 未实测

| # | 功能 | 说明 | 条目 |
|---|---|---|---|
| G22 | 短信登录的极验 | 前端从 `static.geetest.com` 加载 `gt.js`，CSP 已放行相关域名，没有用真实账号走过 | P5-03 |
| G23 | 真实账号下的解析、下载、查重、媒体库全流程 | 本轮只在 Windows 上编译、启动并检查了界面与 IPC，没有用真实账号做端到端走查（阶段收尾时按约定跑） | — |

## 3. 其他随接入一起做的改动

- `release.yml` 的三个 GUI 构建作业加装 Node 24 与 pnpm（corepack，版本取 `apps/gui/web/package.json` 的 `packageManager`），
  因为 `tauri build` 的 `beforeBuildCommand` 现在要构建 `apps/gui/web`。`ci.yml` 不需要改：普通 `cargo clippy`
  走开发模式，不需要 `web/dist`（已在本机确认）。
- 前端不再有任何模拟数据（`src/mock/` 已删除）；命名编辑器的示例规则与本地渲染也已删除（2026-12-23），`pages/naming/rules.ts` 只做 AST 与片段的转换和文案。
