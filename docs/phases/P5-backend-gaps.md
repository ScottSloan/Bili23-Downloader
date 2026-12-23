# P5 界面接入：后端缺口清单

> 2026-12-15，分支 `feat/p5-gui`。本文记录 GUI（`apps/gui`）接入 core 时，因为后端还没有对应的用例、字段或能力而
> **没有接入、只做了近似实现、或者暂时去掉**的功能。每条写明界面现在的做法与缺的是什么；已经登记在
> [deferred-items.md](../deferred-items.md) 的，注明条目编号。
>
> **2026-12-23 收尾**：第 2.1 节的缺口全部接入或结案。仍是近似实现的有 G10、G13、G14、G16，都不影响使用；G19 属于 P6。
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
| G2 | 起始页"我的收藏""追番追剧"；全局搜索的"收藏"分组 | **已接入（2026-12-23）**：稍后再看、历史记录用 core 的伪链接；收藏夹与订阅用 `account.folders`，追番追剧用 `account.follows` | 全局搜索只搜已经取到的追番（不为搜索逐页去取） | P5-08（已完成） |
| G3 | 通知收件箱（sticky 通知的列表与关闭） | **已接入（2026-12-23）**：标题栏的铃铛列出没有处理的通知，可以关闭、前往对应设置；启动自检（FFmpeg、默认保存位置）；启动时检查更新并提示 | — | P5-22（已完成） |
| G4 | 设置页"导出诊断包" | **已接入（2026-12-23）**：`system.doctor_bundle` | — | P5-17（已完成） |
| G5 | 设置页"备份设置" | **已接入（2026-12-23）**：导出、导入都有，导入由 core 迁移、校验并先备份 | — | P5-23（已完成） |
| G6 | 设置页"启动时检查文件"、"全部下载完成后（关机 / 睡眠）" | 去掉，不做：2.x 也没有这两项，只在 UI demo 里出现过。文件检查属于 P6 的后台检查 | — | P6-01 |
| G7 | 设置页"界面语言"、窗口"云母"效果 | **已接入（2026-12-23）**：简体中文、繁体中文、英文，跟随系统或指定；云母效果在 Windows 11 上可以打开 | 亚克力效果不做 | 已完成 |
| G8 | 下载选项里的"字幕语言"、这一次"不合并音视频" | **已接入（2026-12-23）**：`ExtrasOverride.subtitle_languages`、`CreateOptions.merge`；`media.subtitle_options` 列出预览条目有哪些字幕。接入时发现 `postprocess.merge` 与 `keep_original_streams` 此前只有配置键、流水线没有读取，一并实现 | — | 已完成 |

### 2.2 前端做了近似实现（core 补上后应改为直接使用）

| # | 功能 | 界面现在的做法 | 缺的是什么 | 条目 |
|---|---|---|---|---|
| G9 | 解析列表上每一项的"已下载 / 排队中 / 正在下载" | **已接入（2026-12-23）**：core 随节点给出 `library_state` / `task_state`，变化时发 `parse.nodes_updated`；还没有展开的稿件按分P汇总；下载进度仍取自下载任务列表 | 选择表达式 `not-in-library` 用同一套汇总规则（2026-12-23） | P5-18 |
| G10 | 解析结果的刷新 | 收到会话的 `parse.*` 事件后，合并成一次 `parse.session_snapshot(tree)` 读整棵树，再在前端换算成视图模型 | 事件里已有增量的节点，但树投影的位置（父子、深度）需要整树才能还原；大会话（几千条）每次重读整棵树，性能待实测 | 新 |
| G10b | 平铺视图的分组标题、筛选、排序、计数 | 结案（2026-12-23）：都在前端对已加载的节点做，只影响显示；树投影已经给出分组 | — | P5-20（已完成） |
| G11 | 默认勾选 | **已接入（2026-12-23）**：`parse.default_selection`（链接指向的条目 / 全部但番剧只选正片 / 全部 / 不勾选），core 算出 `suggested`，设置页可以改 | 不按内容类型分别设置（2.x 的 `auto_select_conditions` 分三类） | P5-20 |
| G12 | 条目的"试看""充电专属"等标记 | **已接入（2026-12-23）**：`flags` 由 core 给出（预告、试看、合作、充电专属） | — | P5-20（已完成） |
| G13 | 事件载荷的类型 | `web/src/core/events.ts` 中按 core 的 `publish` 调用手写 | 各事件 `payload` 的 JSON Schema（现在是 `serde_json::Value`），以便和 DTO 一样生成 | 新 |
| G14 | 配置的读写 | 只按点分键读写（`useConfigValue("extras.cover", …)`），没有类型 | `bili23-store::Config` 不在 domain 的 DTO 里，没有生成的 TypeScript 类型；`config.schema` 是运行时的，不能用于编译期检查 | 新 |
| G15 | 查重各情形可选的动作 | **已接入（2026-12-23）**：`library.dedup_cases` 给出各情形允许的动作，前端只配文案 | — | 已完成 |
| G16 | 下载选项对话框里各档画质 / 编码 / 音质的体积 | 前端按流的 `size`，没有时按码率 × 时长估算，只用于显示 | `media.stream_options` 只给按偏好选中的那一路的 `estimated_bytes`；每一档的估计可以由 core 给出 | 新（小） |
| G16b | 条目能不能下载 | **已接入（2026-12-23）**：core 结合当前账号给出 `ItemView.access`（可以 / 可能没有权限 / 已失效），登录状态变化时发 `parse.nodes_updated`；选择表达式 `available` 用同一套判断 | 付费、充电、地区限制只看得到角标，看不出账号买没买过，由服务器取流时判定 | 已完成 |
| G17 | 全局搜索里识别粘贴的链接 | **已接入（2026-12-23）**：`parse_find_links` 由 core 识别，前端正则已删除；解析输入框与 CLI 也能直接粘贴分享文案；设置 › 解析新增"识别剪贴板中的链接"（默认关闭） | — | P5-32 |

### 2.3 数据字段不足（界面上留空或用占位）

| # | 位置 | 缺的字段 | 现在的显示 |
|---|---|---|---|
| G18 | 下载任务卡片 | **已接入（2026-12-23）**：`TaskSummary` 加了 UP 主、时长、页面地址。来源标题没有加，保存路径里能看到 | — |
| G19 | 媒体库 | L1 的条目没有封面、UP 主、作品层级（多集归到一部作品）；`LibraryListQuery` 不能按状态筛选 | 占位海报；按条目（来源键）列出；状态筛选在前端对已读出的列表做（封面与作品层级属于 P6 的 L2）。**P6 已实现**：`library.works` 等 |
| G20 | 媒体库文件夹 | **已接入（2026-12-23）**：`RootView.reachable` 给出上次检查的结果，启动后就能显示"未找到"横幅 | — |
| G21 | 设置页代理 | **已接入（2026-12-23）**：`App::set_proxy_password / proxy_password_saved`，密码只进系统凭据库；CLI 为 `config proxy-password` | — | 已完成 |

### 2.4 未实测

| # | 功能 | 说明 | 条目 |
|---|---|---|---|
| G22 | 短信登录的极验 | 前端从 `static.geetest.com` 加载 `gt.js`，CSP 已放行相关域名，没有用真实账号走过 | P5-03 |
| G23 | 真实账号下的解析、下载、查重、媒体库全流程 | 未登录时已在程序里走通：解析、下载、查重、退出与续传、媒体库标记（2026-12-23）。登录后的部分只有试用反馈，见 [P5 报告](P5-report.md)第 2 节 | P5-03 |

## 3. 其他随接入一起做的改动

- `release.yml` 的三个 GUI 构建作业加装 Node 24 与 pnpm（corepack，版本取 `apps/gui/web/package.json` 的 `packageManager`），
  因为 `tauri build` 的 `beforeBuildCommand` 现在要构建 `apps/gui/web`。`ci.yml` 不需要改：普通 `cargo clippy`
  走开发模式，不需要 `web/dist`（已在本机确认）。
- 前端不再有任何模拟数据（`src/mock/` 已删除）；命名编辑器的示例规则与本地渲染也已删除（2026-12-23），`pages/naming/rules.ts` 只做 AST 与片段的转换和文案。
