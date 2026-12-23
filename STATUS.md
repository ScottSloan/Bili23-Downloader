# Bili23 Downloader 3.x（代号 Next）重构进度看板

> 这份看板是整个重构工程的**唯一进度入口**：当前在哪个阶段、哪些事项等你决定、哪些事项已推迟、下一步做什么，都以这里为准。
> 每个阶段会话**开始时先读**这份文件，**结束时必须更新**这份文件（见第 7 节的约定）。
>
> 最后更新：2026-12-23（P5 进行中：GUI 接入 core 的第 1 轮按你的要求先提 PR，P5 其余工作在后续分支上继续；后端缺口见 [P5-backend-gaps](docs/phases/P5-backend-gaps.md)）

---

## 1. 当前状态

| 项 | 内容 |
|---|---|
| 当前阶段 | **P4 CLI alpha**：✅ 已完成（报告见 [P4-report](docs/phases/P4-report.md)）；**UX 轨道**：✅ UI demo 定稿（覆盖 U0、U1 与 U2 的视觉部分，P5 的界面在它的基础上实现；PR [#567](https://github.com/ScottSloan/Bili23-Downloader/pull/567) 准备合并，报告见 [U-demo-report](docs/phases/U-demo-report.md)），之后是 **U2 技术验证** → **P5 Tauri GUI → 3.0 beta**（2026-12-01 调整，见第 6 节） |
| 最近一个阶段的会话 | [UI demo：参考 2.x 与三个竞品定样式布局](claude://claude.ai/epitaxy/local_266ee6c2-64ac-4f4f-92b5-d460bb798fcd)（UX 轨道：UI demo） |
| 下一步 | UI demo 的 PR 合并后，在新会话中开始 U2 技术验证（Tauri spike，见第 6.3 节）；开始前定 W23 |
| 是否有阻塞 | 无。U2 技术验证开始前要定 W23（没有 macOS / Linux 实机时怎么验证）。3.0 发布前要在本机跑一次 1600+ 任务长测（第 4 节） |
| 代码状态 | `next` 受保护（必须 PR，lint 与三平台 test 四项检查通过才能合并；2026-11-30 起这四项都是静态检查，CI 与发布流程都不运行测试，测试在本机运行，发布前跑 `cargo xtask pre-release`，见 ADR-009）。P1 完成了 core 的纯逻辑与基础设施，P2 完成了网络层与多会话解析。P3 加入了：`bili23-store::sqlite`（单写者、迁移、备份）；新 crate `bili23-download`（任务库、下载引擎：分片 / 续传 / 完整性校验 / CDN 回退 / 节点健康度，调度器：名额 / 自动重试 / 启动恢复 / 退出协议）与 `bili23-library`（媒体库 L1：文件状态、查重、产物组预留、幂等登记、重定位、接管已有文件）；media 的 FFmpeg 运行、ffprobe、SourceKey 标签、弹幕 ASS、NFO 与 JSON 元数据；api 的下载地址、CDN 表、附加内容获取；app 的 `task.*`、`library.*`、`media.stream_options`、正式的任务流水线；`bili23 dev download / tasks`；随包 FFmpeg 进发布流程。P4 加入了：正式的 CLI（`login / parse / download / task / config / library / doctor / version / completions`，`--json` / `--jsonl` 契约，退出码）；契约 DTO 的 JSON Schema 快照；`config.*`、`system.*`、`selection.prepare`、`task.run` 用例；数据目录的引擎持有者锁；风控作用于下载队列；查重策略的配置键与覆盖 / 替换；`tracing` 日志、脱敏与崩溃报告。P4 合并后的易用性补丁（#564）加入了：`download` 的附加内容参数（`--danmaku / --subtitles / --cover [格式]` 等）与配置键 `extras.cover_format`；开始时显示实际选中的流（`outcome.selected`）；续传复用没有结束的任务（`CreateReport.reused`）；默认输出目录退回系统"下载"目录。还没有界面：`apps/gui` 只有发布用的 Tauri 骨架与静态占位页（P5）；`prototypes/ui-demo` 是纯前端的 UI demo（模拟数据，不接 Tauri，不进 Cargo workspace，见 [docs/ux](docs/ux/README.md)） |

---

## 2. 阶段总览

> 工期都是估算，假设 1–2 名开发者（见 Plan 第 8 节）。3.0 预计需要 10–13 个月。

### 2.1 工程轨道

| 阶段 | 内容 | 状态 | 会话 | 开始 | 结束 | 阶段报告 |
|---|---|---|---|---|---|---|
| 规划 | 调研、Plan、ADR、设计草案、调研产出物 | ✅ 已完成 | [Bili23 Rust 重构调研规划](claude://claude.ai/epitaxy/local_17c6996e-f3f9-4da0-b94e-afad8597cc7f) | 2026-11-28 | 2026-11-28 | 本看板 + [Plan v0.6.1](docs/00-refactor-research-plan.md) |
| P0 | 基线与准备：建 `next` 分支、搭 workspace 与 CI 骨架、写黄金样例导出工具、做性能基线 | ✅ 已完成 | [P0：基线与准备（Bili23 3.x）](claude://claude.ai/epitaxy/local_b5fee55f-cb55-4cc8-9866-9fbf63220d43) | 2026-11-28 | 2026-11-29 | [P0-report](docs/phases/P0-report.md)（清单：[P0-checklist](docs/phases/P0-checklist.md)） |
| P1 | core 基础：domain、naming、store、platform 和 media 中的纯函数部分 | ✅ 已完成 | [P1：core 基础（Bili23 3.x）](claude://claude.ai/epitaxy/local_19a0c215-544d-4f18-a832-0843fb11ee36) | 2026-11-29 | 2026-11-29 | [P1-report](docs/phases/P1-report.md)（清单：[P1-checklist](docs/phases/P1-checklist.md)） |
| P2 | 网络与多会话解析 | ✅ 已完成 | [P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0) | 2026-11-29 | 2026-11-30 | [P2-report](docs/phases/P2-report.md)（清单：[P2-checklist](docs/phases/P2-checklist.md)） |
| P3 | 下载、后处理与媒体库 L1 | ✅ 已完成 | [P3：下载、后处理与媒体库 L1（Bili23 3.x）](claude://claude.ai/epitaxy/local_69d4b679-2fe8-4644-b469-686f6d256672) | 2026-11-30 | 2026-11-30 | [P3-report](docs/phases/P3-report.md)（清单：[P3-checklist](docs/phases/P3-checklist.md)） |
| P4 | CLI alpha | ✅ 已完成 | [P4：CLI alpha（Bili23 3.x）](claude://claude.ai/epitaxy/local_750ee273-a0b0-485a-9e9a-ca6518635bfc) | 2026-12-01 | 2026-12-01 | [P4-report](docs/phases/P4-report.md)（清单：[P4-checklist](docs/phases/P4-checklist.md)） |
| P5 | Tauri GUI，产出 3.0 beta | 🚧 进行中（2026-12-15 起。第 1 轮：UI demo 迁到 `apps/gui/web`，Tauri 宿主 68 个命令与事件桥，外壳、登录、设置、解析、下载、媒体库、全局搜索接入 core，Windows 上编译运行通过；2026-12-16 按试用反馈修正下载选项、分页与收藏夹列表；2026-12-23 先提 PR；第 2 轮接入命名规则库。后端缺口见 [P5-backend-gaps](docs/phases/P5-backend-gaps.md)） | — | — | — | — |
| P6 | 媒体库 L2，产出 **3.0 正式版** | 未开始 | — | — | — | — |
| 3.1 | TMDB 刮削（L3）和第一批 backlog | 3.0 之后 | — | — | — | — |
| P7 | daemon、Docker、MCP、订阅 | 3.0 之后 | — | — | — | — |
| 后续 | 直播录制及其余 backlog | 3.0 之后 | — | — | — | — |

### 2.2 UX 轨道（先于 P5 进行）

> 【已定·2026-12-01】Plan 8.2 原定 U0～U2 与 P0～P2 同步、两条轨道并行，实际都没有开始。先改为 U0 → U1 → U2 各开一个会话（Plan 附录 B-13）；同日再调整：**GUI 是重中之重，先做一个轻量的纯前端 UI demo**，参考 2.x、对比三家竞品，定下样式、布局与配色。这个 demo 覆盖 U0、U1 与 U2 的视觉部分；U2 只剩 Tauri 技术验证，交付后开始 P5；U3 仍在 P5 期间（见第 6 节）。

| 阶段 | 内容 | 状态 | 前置条件 |
|---|---|---|---|
| U0 | 2.x 痛点清单、竞品参考、设计原则；能力对齐清单（也可放在 P5 开头） | ✅ 并入 UI demo（[01-research](docs/ux/01-research.md)、[02-ui-design](docs/ux/02-ui-design.md) 第 1 节）；能力对齐清单挪到 P5 开头 | 【已定·2026-12-01】不再等"PySide6 下绕了远路的 UI 点"清单，你对照 demo 补充到 01-research 第 1.3 节 |
| U1 | 信息架构与关键流程线框图 | ✅ 并入 UI demo：以可交互 demo 代替线框图（02-ui-design 第 2 节）；核心流程步数 N 为提议（W24） | — |
| U2 | 高保真原型、设计系统（Fluent UI）、Tauri 技术验证 | 🔄 视觉风格、设计 token、动效规范、可交互原型已在 UI demo 完成（02-ui-design 第 3～5 节）；**Tauri 技术验证 ⏳ 下一步** | UI demo 的 PR 合并；macOS / Linux 怎么验证见 W23 |
| U3 | 可用性验证 | 未开始 | P5 期间；5～8 名用户要提前招募（第 6.2 节） |
| UI demo | 调研 2.x 与三家竞品，做纯前端 UI demo（`prototypes/ui-demo`），定样式、布局、配色 | ✅ 本地完成（[UI demo：参考 2.x 与三个竞品定样式布局](claude://claude.ai/epitaxy/local_266ee6c2-64ac-4f4f-92b5-d460bb798fcd)，2026-12-01；PR #567 期间按你的意见与 IvanHanloth 的打磨持续调整到 2026-12-04；报告 [U-demo-report](docs/phases/U-demo-report.md)）。2026-12-04 你确认定稿，P5 的界面在它的基础上实现 | — |

状态图例：✅ 已完成 · 🔄 进行中 · ⏳ 下一步 · ⏸ 暂停 · ❌ 已取消

---

## 3. 等待决定的事项

> 下表在"截止"一栏所列的时间点之前决定即可。决定之后，从这里移走，写进对应的文档，并在第 8 节的变更记录中记一笔。

| # | 事项 | 出处 | 建议 | 截止 |
|---|---|---|---|---|
| W10 | 进度事件的默认推送频率（暂定每个任务 4 Hz）；`config.schema` 驱动设置页生成的程度 | ADR-006 | P5 实测后定 | P5 |
| W11 | 前端代码规范工具（ESLint + Prettier，或 Biome）；i18n 方案（i18next 或 FormatJS）；方案要同时覆盖 CLI（English / 简中 / 繁中，P5-29） | ADR-008、Plan P2-13 | 在 P5 执行清单中定（2026-12-01） | P5 执行清单 |
| W12 | 对社区的回复：#462 以合规理由关闭；#471 在 2.x 中不合并；PR #492 关闭，需求转入 3.x 媒体库；#266 的承诺已逾期，需要重新说明 | Plan P2-14、6.2 | 按建议处理 | 由你安排 |
| W14 | TMDB 的接入方式（内置 API Key 还是由用户填写）与署名要求 | Plan P1-10 | 由用户自行填写 | 3.1 前 |
| W17 | issue 标签 `next`、`v2`，里程碑 `3.0`、`3.1`（ADR-007 第 5 条）；issue 模板的"版本"下拉框（在 `main` 上，属于 2.x 内容） | ADR-007、P0 清单 X6 | 标签和里程碑随时可建；issue 模板留到 3.0 切换默认分支时 | 由你安排 |
| W19 | CI 三平台作业是否改名（例如 `check (…)`）；改名要同步修改 `next` 分支保护的必需检查 | ADR-009"待定事项" | 不改也可以；要改时由你操作或授权 | 由你安排 |
| W20 | 3.0 发布后，v2.22.0（2.x 的最后一个版本，2026-12-04 发布）继续提供下载多少个月 | Plan 8.2"回滚策略"、附录 B-14 | 3.0 正式版发布前定 | P6 |
| W24 | UX 待定事项 UX-1、UX-3～UX-5（UX-2"收藏夹入口"已于 2026-12-02 定为解析页新标签页中的"我的收藏"）：核心流程步数 N（U1 的验收标准）、自定义强调色的对比度兜底、设置页是否加搜索、三平台观感。其中 UX-3、UX-4 在 demo 中已有做法（2026-12-04：文字颜色按对比度自动选，见 D31；全局搜索能搜到并定位设置项，见 D22），P5 确认是否沿用 | [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) 第 6.3 节 | 按该节建议：N 为"解析 → 下载 ≤ 3 步、其他核心流程 ≤ 5 步"；UX-5 随 U2 技术验证 | U2 技术验证 / P5 执行清单 |
| W23 | 没有 macOS / Linux 实机时，以下几项怎么验证：U2 的 Tauri 技术验证（WebKit / WebKitGTK 上的虚拟列表与动画、macOS 标题栏与全屏、Wayland / X11）；P5 的并存安装验收（P5-10）；"检测到 2.x 时提示可以卸载" | Plan 8.1 P5 行、8.2 U2 行；ADR-009（CI 不运行测试） | 候选：借用或租用实机、本机虚拟机（macOS 受许可限制）、只在 Windows 验证并在发布清单注明；U2 开始前定 | U2 开始前 |

---

## 4. 已推迟或明确不做的事项

> 详细内容（逐条的状态、出处、已结案的条目、同步修改过的文档）见 [docs/deferred-items.md](docs/deferred-items.md)，本节只列摘要。新增或关闭推迟项时，先改那份总表，再同步本节。
> 2026-12-01 整理：仍需跟踪 70 条（其中 15 条来自同日的文档核对），已完成或已结案 17 条移出。P4 收尾（v1.2）：P4 组关闭（15 条完成移出，P4-06 转 MAN-05），新增 P5-22、P5-23、MAN-06；仍需跟踪 58 条，已结案 32 条。U 轨道前的文档整理（v1.3）：L31-04 结案（#564 之后 3.x 不再把 avif 封面嵌入 MP4），新增 P5-24～P5-26；仍需跟踪 60 条，已结案 33 条。CLI 易用性第 2 轮（v1.4）：新增 P5-27、P5-28、POST-05、MAN-07、NO-09，P5-28 同轮修复结案（DONE-34）；之后登记 P5-29（CLI 多语言）；仍需跟踪 65 条，已结案 34 条。对齐 2.x 冻结点之后的提交（v1.5，2026-12-04）：新增 P5-30（GUI 未登录下载确认，2.x #544）、P5-31（退出时交出剪贴板，2.x #563）；仍需跟踪 67 条，已结案 34 条。对照基准切换到 v2.22.0（v1.6，同日）：新增 P5-32（剪贴板与分享文案中提取链接，2.x #525）、P5-33（GUI 产物启动自检，2.x #571）、P5-34（不支持系统主题通知时降级）；仍需跟踪 70 条，已结案 34 条。

| 去向 | 条数 | 事项（编号见总表） |
|---|---:|---|
| **P5** | 33 | NSIS 卸载程序签名；Tauri 路径一致性断言；短信与扫码登录的真实流程；命名规则库与 `naming.import_v2` 入口；GUI 侧性能（列表渲染、冷启动、加 WebView 后的内存）；macOS / Linux 性能基线（有实机才测）；会话按内存预算休眠；账号侧列表用例；`cache.db`；ADR-002 的并存安装验收；macOS entitlements；`.gitignore` 补前端 `dist/`；#508 / #471 / macOS 全屏走查；ledger 第 2、4、12 行的界面收尾；首个 `v3.*` tag 前验证 #555 并完整运行 `pre-release`（P4 不发 tag）；前端测试在本机运行；`doctor --bundle`（日志脱敏已在 P4 完成）；解析列表的库内 / 任务状态（P5-18）；`task.queue_drained` 的事件类别（P5-19）；解析会话中未实现的设计（自动勾选、分组标题项、后台展开、`SourceStateChanged` 子状态、节点的 `flags`，休眠与恢复由宿主调用，P5-20）；GUI 显示名与 Linux 包名（P5-21）；`naming.*` 用例与通知收件箱（P5-22）；`config import`（P5-23）；日志 span 与事件覆盖面（P5-24）；查重策略 `find_first` 没有实现（P5-25）；`config set` 对未设置的可选数组键不按逗号拆分（P5-26）；单页帮助与命名变量全表（P5-27）；CLI 多语言（English / 简中 / 繁中，随 W11 的 i18n 方案，P5-29）；GUI 未登录下载确认（2.x #544，P5-30）；退出时交出剪贴板（2.x #563，P5-31）；从剪贴板与分享文案中提取链接（2.x #525，P5-32）；GUI 产物启动自检（2.x #571，P5-33）；不支持系统主题通知时降级（P5-34） |
| **P6（3.0 正式版前）** | 7 | 媒体库 L2（文件监听、后台检查、盘符提示、ffprobe 媒体信息、一键刷新元数据）；SourceKey 标签的播放器与 Jellyfin / Kodi 兼容性核对；`must_use_candidate` 复审；过程文档停止跟踪；ledger 第 19 行在 3.0 前关闭（跑一次长测）；parser 重复代码的小重构（可选）；媒体库 L1 未完成的细节（只登记番剧季的组、课堂 `tvshow.nfo`、放弃合并的入口，P6-07） |
| **3.1 及以后** | 3 | TMDB 刮削（L3）；动态 / 专栏 / 文集（#266 / #300）、收藏夹展开合集（#501）、多音轨（#419）；列表筛选与排序参数及 `parse.replace_source` |
| **3.0 之后** | 5 | 直播录制（含 HLS-TS 组件）；P7：daemon、Docker（#487）、MCP、订阅（#495）；多账号切换；Web 端 Cookie 自动刷新；CLI 交互式选流（POST-05） |
| **等素材再补录** | 6 | 课堂取流成功样例；会员购课程的解析与取流（顺带核实 P06 / S05）；系列 / 收藏夹第 2 页与大歌单；附加内容标签接口 D05（需你同意联网）；S02 `fnval` 抓包核实（可选）；#486 的真实回放（等 E4）。补录只能在主检出目录进行（ADR-009） |
| **需要你在本机操作** | 7 | Linux Secret Service 往返测试；macOS / Linux 系统代理实测；3.x 的 1600+ 任务经代理 2 小时长测与峰值内存（**3.0 发布前跑一次**，P3 时你决定不跑）；macOS / Linux 的真实文件系统、回收站与移动盘核对（ADR-009 之后只覆盖本机平台）；macOS / Linux 的干净环境全流程（MAN-05，原 P4-06）；Unix 上 0600 / 0700 的真机核对（MAN-06）；中断后 0 字节 `.part` 的复现（MAN-07，等评测者的现场信息） |
| **永久不做** | 9 | TV 端接口 / TV 源（#462，合规红线 R1）；SOCKS5；PAC 脚本；自动更新；CI 定时任务与 `main` 上的转发工作流；Win7、Windows arm64、Flatpak；迁移 2.x 数据（改为接管已有文件）；改写 Git 历史；MP4Box 等第二种混流工具 |

---

## 5. 外部待办（不属于 3.x 本身的工作，但会影响 3.x）

| # | 事项 | 由谁处理 | 影响 |
|---|---|---|---|
| E1 | ✅ 2026-12-04 完成：v2.22.0 已发布（轻量 tag，指向 `bef5a5ec`，即合并 PR #571 的提交；Release 于 2026-12-04 发布，CHANGELOG 日期同为 12-04）。对照基准已从 `492b87eb` 切换为该 tag；`492b87eb..v2.22.0` 的 17 个提交登记为 ledger 第 22～29 行（第 23～25 行的哈希按 tag 更正，发版前开发分支被改写过）；黄金样例按 tag 重新导出（`url/`、`cdn/` 有变化）。v2.22.0 是 2.x 的最后一个版本 | 你 | ADR-001 文末注记、porting-ledger |
| E2 | ✅ 2026-12-04 核对：PR #503 已合并，正文与 CHANGELOG、Release 说明逐条一致，日期统一为 12-04。剩两处小出入，2.x 不再发版，只记录不处理：tag 上 `pyproject.toml` 的 version 仍是 `2.20.0`（程序显示的版本号取自 `config.py` 的 `app_version = "2.22.0"`）；CHANGELOG 没有写 `51bd0389`（darkdetect 不支持的系统上主题监听崩溃） | 你 | — |
| E3 | ✅ 2026-12-04 核对：#494、#507、#509（以及 #488、#490、#493、#497、#498、#499）都随 PR #503 合入 main 自动关闭（COMPLETED）；#507、#509 的时间线是随提交关闭，不是手动关闭（R6 文末"v2.22.0 发布后的核对"） | 你 | R6 第 3.4 节 |
| E4 | #486：向报告者要一个 BV 号和对应的日志 | 你 | P3 的 CDN 回退设计 |

---

## 6. 下一步：UI demo → U2 技术验证 → P5

### 6.1 顺序（【已定·2026-12-01】）

- 先做 UX 轨道，**U2 交付后再开始 P5**；U3（可用性验证）仍在 P5 期间。这改变了 Plan 8.1、8.2 中"两条轨道并行"的安排，见 Plan 附录 B-13。每个 U 阶段各开一个新会话，会话开始时先给出执行清单、你确认后再动手。
- 【已定·2026-12-01，同日调整】GUI 是重中之重，3.x 不照搬 2.x 界面。先做一个**轻量的纯前端 UI demo**（`prototypes/ui-demo`），参考 2.x、对比三家竞品、博采众长，定下样式、布局与配色，作为 P5 的参照。这个 demo 覆盖 U0（调研、设计原则）、U1（信息架构与关键流程，用可交互 demo 代替线框图）和 U2 的视觉部分（视觉风格、设计 token、动效规范、可交互原型）。**U2 只剩 Tauri 技术验证**，另开一个会话。
- 【已定·2026-12-04】P5 的界面**在 UI demo 的基础上实现**：以 `prototypes/ui-demo` 的代码为前端工程的起点（样式、布局、配色、交互与组件都沿用），把其中的前端假实现按 [02-ui-design](docs/ux/02-ui-design.md) 第 6.1 节逐项换成 core 用例与事件，文案按 W11 的 i18n 方案抽取；前端工程放在哪个目录、demo 目录届时移走还是保留，在 P5 执行清单中定。
- "PySide6 下绕了远路的 UI 点"清单不再是前提：UI demo 会话从 2.x 代码注释中整理了线索（[01-research](docs/ux/01-research.md) 第 1.2 节），你对照 demo 补充到第 1.3 节。
- 你对 demo 的决定：主题风格保留"晴空"与"放映厅"两套、可在设置中切换；强调色可自定义；卡片样式（标题叠在封面上 / 在封面下方）可选，默认叠加；大方向按 demo 定，细节后续打磨（[02-ui-design](docs/ux/02-ui-design.md) 第 0 节）。
- 范围与验收以 Plan 8.2 各行为准：U1 的 N 见 W24 的提议；U2 的帧率目标与 Tauri 技术验证的通过标准在 U2 技术验证中定，不通过时启用 Plan 9.3 的备选方案。

### 6.2 U 轨道与 P5 之前要准备的事项

| # | 事项 | 现状【事实】 | 什么时候做 |
|---|---|---|---|
| 1 | **能力对齐清单**：P5 验收的第一条（"能力对齐清单逐项打勾，不要求 UI 与 2.x 一致"） | 目前没有单独的文件；UI demo 没有做 | P5 开头从 2.22 盘点出来，作为 P5 验收的输入 |
| 2 | **前端工具链**：ADR-008 定的包管理器是 pnpm | 2026-12-01 UI demo 会话经你同意用 corepack 启用了 pnpm 10.34.9（Node 装在需要管理员权限的 `E:\Software\Node.js`，shim 改装到用户目录 `AppData\Roaming\npm`；最新的 pnpm 12 与本机 corepack 0.34 不兼容），`prototypes/ui-demo` 的 `packageManager` 锁定这个版本；`apps/gui` 只有发布用的 Tauri 骨架（`src-tauri/`，不依赖任何内部 crate，没有 `#[tauri::command]`）与静态占位页 `shell-web/index.html`，没有 `package.json`、Vite、React 工程 | U2 做 Tauri 技术验证之前装好；正式前端工程在 P5 建（目录名届时定，`.gitignore` 补 `dist/` 见 P5-12） |
| 3 | **W11**：前端代码规范工具与 i18n 方案 | 待定（第 3 节） | 在 P5 执行清单中定 |
| 4 | **没有 macOS / Linux 实机时的验证**：U2 的 Tauri 技术验证、P5 的并存安装验收（P5-10）、"检测到 2.x 时提示可以卸载" | 待定（第 3 节 W23）；CI 不运行测试（ADR-009），只能在实机或虚拟机上验证 | U2 开始前定 |
| 5 | **U3 的用户招募**：5～8 名用户，新手与 2.x 老用户各半（Plan 8.2 U3 行） | 还没有开始 | 提前招募，P5 有可用的构建时进行 |

### 6.3 U2 技术验证草案（在 U2 会话开始时细化为执行清单）

0. **开始前**：读 Plan 8.2 的 U2 行与 9.3、ADR-008（"验证方式"一节）、[docs/ux/02-ui-design.md](docs/ux/02-ui-design.md)（尤其第 6 节"给 P5 的提示"）、`prototypes/ui-demo`；W23 已定。
1. **Tauri spike**：直接用 `prototypes/ui-demo` 作为 spike 的前端（P5 会在它的基础上实现，第 6.1 节），测三平台 WebView（WebView2 / WKWebView / WebKitGTK）上 1000 条以上虚拟列表 + 吸顶分组 + 卡片 / 列表共享元素过渡的帧率（暂定 ≥ 50 fps，低端机 ≥ 30 fps）；极验（geetest）在 WebView 中完成；窗口效果（Mica / vibrancy，#508）；自绘标题栏、macOS 标题栏与全屏；Linux Wayland / X11；字体回退；包体积预算。
2. **库选型定稿**：ADR-008 中"提议"的各项（Motion、dnd-kit、TanStack Virtual、Zustand、TanStack Query、tauri-specta 或退路），以 demo 与 spike 的结果为依据，写进 ADR-008 文末的追加节。
3. **结束时**：写阶段报告 `docs/phases/U2-report.md`，更新本看板。

### 6.4 P5 草案（U2 交付后，在 P5 会话开始时细化为执行清单）

范围与验收标准以 Plan 8.1 的 P5 行为准（见附录 B-12：随包 FFmpeg 已在 P3 完成）：

0. **开始前**：
   - 通读 P4 报告第 7 节"给 P5 的提示"；U0～U2 的产出物；[推迟事项总表](docs/deferred-items.md)第 3.2 节的 P5 组（P5-01～P5-34）；
   - W10（进度事件频率、`config.schema` 驱动设置页的程度）在 P5 实测后定，W11（前端代码规范工具与 i18n 方案）在 P5 执行清单中定；
   - 第 6.2 节的准备事项都已就绪。
1. **Tauri 宿主**：Rust 侧持有 `App`，每个用例一个 `#[tauri::command]` 薄封装，事件经 `emit` 转发；tauri-specta 生成 TS 类型，以 domain 的 `dto_schemas` 快照为对照（ADR-006 §7、ADR-008）；启动时 `ensure_tasks_mode(Run)` 取引擎持有者锁，CLI 同时运行时按 `engine_holder()` 提示；宿主负责会话的定时休眠清扫与启动恢复（P5-20）；日志 `logging::init`（前缀 `bili23-gui`）与 panic hook。
2. **界面**（以 UI demo 的代码为起点，按 [02-ui-design](docs/ux/02-ui-design.md) 第 6 节把假实现换成 core 调用）：多标签解析页（封面视图与树视图）、下载列表（1000 条以上虚拟列表）、可视化命名编辑器与规则库（P5-04、P5-22 的 `naming.*`）、设置页（`config.schema`）、登录（扫码、WebView 中完成极验的短信登录，P5-03）、媒体清单界面（L1 的查询、检查、重定位）、查重对话框（`awaiting_decision` 按情形分组）、通知收件箱（P5-22）、i18n。
3. **推迟到 P5 的其余事项**（完整列表见总表 P5-01～P5-34），例如：解析列表的库内 / 任务状态（P5-18）、`task.queue_drained` 的事件类别（P5-19）、`cache.db`（P5-09）、`doctor --bundle`（P5-17）、`config import`（P5-23）、GUI 名称与 Linux 包名（P5-21）、前端测试在本机运行并纳入 `pre-release`（P5-16）、NSIS 卸载程序签名（P5-01）、Tauri 路径一致性断言（P5-02）、日志 span（P5-24）、`find_first`（P5-25）、`config set` 的数组键（P5-26）。
4. **验收**（Plan 8.1 P5 行）：能力对齐清单逐项打勾（不要求 UI 与 2.x 一致）；U3 可用性测试关键任务成功率达标；CLI 与 GUI 契约一致（DONE-19 中留给 P5 的 Tauri 一路）；冷启动快于 2.22；1000 集以上的列表滚动与动画流畅；与 2.x 并存安装互不影响（P5-10）；检测到 2.x 时提示可以卸载。首个 `v3.*` tag 前验证 #555 并完整运行 `pre-release`（P5-15）。
5. **结束时**：写阶段报告 `docs/phases/P5-report.md`，更新本看板与推迟事项总表。

## 7. 阶段会话约定

1. **每个 P 阶段在一个新会话中进行**。U 阶段同样各开一个会话。阶段内的子任务可以使用子代理，但阶段本身不跨会话。
2. **会话开始时**：
   - 先读 `CLAUDE.md`、本看板、Plan 中对应阶段的那一行，以及相关的 ADR 和设计草案；
   - 给出本阶段的执行清单，你确认后才动手；
   - 在第 2 节中把该阶段改为"🔄 进行中"，填上会话链接和开始日期。
3. **会话进行中**：
   - 出现新的待定事项，记到第 3 节；
   - 决定推迟某件事，记到 [docs/deferred-items.md](docs/deferred-items.md)，并同步第 4 节的摘要；
   - 2.x 有了新的修复，登记到 `docs/porting-ledger.md`。
4. **会话结束前**：
   - 写阶段报告 `docs/phases/Pn-report.md`，内容包括：完成了什么、验收结果、偏离计划的地方、遗留问题；
   - 更新第 1、2、3、4、6 节；
   - 在第 8 节追加一条变更记录。
5. **测试、PR 与 CI 的频率**（2026-11-30 起）：
   - 阶段中途只做编译检查（`cargo check`、`cargo clippy`），必要时只跑与改动直接相关的单元测试；冒烟测试和端到端测试只在阶段收尾时运行；
   - 每个阶段只提交一个 PR：中途的改动只在本地分支提交，收尾验收时整体推送，CI 跑完再合并；
   - 长任务可以分几轮进行，每轮结束时把进度记进本看板；
   - CI 只做静态检查（ADR-009）：lint 与三平台 test（`next` 的必需检查就是这四项，三平台作业只做 clippy、文档、musl 编译检查）；`release.yml` 构建之前不再跑测试。`ci.yml` 不再响应 push 到 `next`（合并前已在 PR 上跑过）。
   - 测试都在本机运行：阶段收尾跑全量测试，在主检出目录运行 `cargo xtask pre-release --skip-realfs`（它下载并核对随包 FFmpeg，设置 `BILI23_FFMPEG_DIR`、`BILI23_REQUIRE_FFMPEG=1`、`BILI23_REQUIRE_FIXTURES=1` 后跑全量测试与覆盖率门槛；只设 `BILI23_REQUIRE_FIXTURES=1` 不够，FFmpeg 产物比对与任务流水线端到端缺 FFmpeg 时仍会跳过）；打 `v3.*` tag 之前运行 `cargo xtask pre-release`，全部通过才推送 tag。它只覆盖本机平台。
6. **阶段验收**以 Plan 第 8 节中该阶段的"验收标准"为准。没有通过的项目，要么在本阶段内补上，要么经你同意后写进推迟事项总表与第 4 节。

---

## 8. 变更记录

| 日期 | 会话 | 变更 |
|---|---|---|
| 2026-11-28 | 规划 | 新建本看板。规划阶段产出：Plan v0.6、ADR-000～008、设计草案 01～03（v0.2）、调研文档 R1～R6、porting-ledger。决定：每个 P 阶段使用新会话；不做 CI 夜间冒烟 |
| 2026-11-28 | P0 | P0 开始，执行清单经确认（Q4、Q6 按回复修改，其余按建议）。W1 已定：团队两人，ScottSloan 负责后端验收，IvanHanloth 负责前端 UI 验收，UI 由 Claude 主导设计，3.0 不设硬性目标时间。W9 已定：Linux 构建用 `ubuntu-22.04` / `ubuntu-22.04-arm`（glibc 2.35），支持 Ubuntu 22.04+、Debian 12+、Fedora 39+、Linux Mint 21+、openSUSE Leap 15.6+，待回填 ADR-005。接口录制使用两个测试账号（大会员 / 普通），凭据只存本机凭据库 |
| 2026-11-29 | P0 | P0 完成，报告见 [P0-report](docs/phases/P0-report.md)。`next` 分支、workspace 骨架、三平台 CI 与发布工作流（PR #510）；测试 tag `v3.0.0-alpha.0` 实测不触发 2.x 的 publish.yml，12 类产物签名、公证通过，tag 已删除；`next` 设置了分支保护；黄金样例导出工具与 237 个样例（13 类链接中 12 类、取流 3 种有成功样例）；2.22 性能基线 R7；CONTRIBUTING。新增待决定事项 W15（ADR 评审，P1 前）、W16（A2 摘要表）、W17（标签与里程碑）。新增推迟事项：课堂与会员购课程的样例（P2）、DV 样例（P3）、1600 任务长测与下载吞吐（P3 前）、GUI 渲染与 macOS / Linux 基线（P5）、NSIS 卸载程序签名（P5）、随包 FFmpeg（P3 前） |
| 2026-11-29 | P0 | 维护者评审通过 ADR-003、004、005、006，状态改为"已接受"，ADR-000～007 已全部接受（W15 关闭）。W2 已定：时间库用 `jiff`，写入 ADR-003 |
| 2026-11-29 | P1 | P1 开始，执行清单 [P1-checklist](docs/phases/P1-checklist.md) 经确认（Q1～Q12 全部按建议）。W3 已定：时间变量默认用系统本地时区；W4 已定：附加文件限定词首次运行时按界面语言写入配置（中文 `弹幕` / `info`，其他语言 `danmaku` / `info`，字幕默认不加限定词）；W5 已定："兼容 260 路径"默认开启，三平台一致。`bili23-api` 提前到 P1 建立，只含 URL 识别与 wbi 两个纯函数模块（Q1） |
| 2026-11-29 | P1 | P1 完成，报告见 [P1-report](docs/phases/P1-report.md)。PR #513～#517：testkit 与覆盖率门禁（`coverage` 加入 `next` 的必需检查）、domain、naming（草案 02 升 v0.3）、api（URL 识别、wbi）与 media 纯函数、store 配置 v1 与迁移框架、platform 路径与凭据。必须等价的黄金样例全部通过（FFmpeg 产物在本机比对）；有意差异 D6～D9 经你确认。新增待决定事项 W18（远端功能分支清理）。新增推迟事项：风控纯函数（P2）、弹幕 ASS（P3）、Tauri 路径一致性断言（P5）、Linux Secret Service 本机测试、FFmpeg 产物比对进入 CI（E5 之后）、`must_use_candidate`（3.0 前复审） |
| 2026-11-29 | P1 | W18 已处理：按你的决定删除了远端与本地全部已合并的功能分支（P1 的 6 个；P0 的分支此前已不在远端），删除前逐个核对过分支内容与 `next` 中的合并提交一致；仓库已开启"合并后自动删除分支"与"允许自动合并"。W18 移出第 3 节 |
| 2026-11-29 | P1 | W16 已处理（PR #520）：`xtask/compliance-rules.toml` 的 `[a2] digests` 填入 54 条 SHA-256 摘要（appkey 27、appsec 27），来源为 bilibili-API-collect `docs/misc/sign/APPKey.md`（@ `cfc5fdd`，CC BY-NC 4.0）中全部非 Web 端条目，只存摘要、不存原值。A2 的候选串改为 16 / 32 位字母数字串（部分 App 端密钥不是十六进制），转小写后计算摘要；命中时输出只保留前 4 位与长度，原值不进 CI 日志。W16 移出第 3 节 |
| 2026-11-30 | P2 | P2 完成，报告见 [P2-report](docs/phases/P2-report.md)。PR #522～#524、#526～#530：api 网络层与接口目录（`check-endpoints` 进 CI）、风控与登录状态机、录制回放与规范化树、13 类 parser 与 5 种取流、`bili23-app` 多解析会话、`bili23 dev` 与差分工具、补录与冒烟的修正。验收：回放全绿（parse 34、parse_batch 1、streams 13、risk 14）；真实冒烟与 2.22 一致 92/92（HTTP/1.1 首轮 84/92，8 条风控中止经重跑一致；HTTP/2 一次 92/92），API 客户端默认保持 HTTP/1.1（HTTP/2 只快约 5%）；多会话测试全绿；#509 本机 2 小时压测通过。W6、W7 已定（不恢复会话、可选开启、不设上限；目标所在页顺序加载、上限 20 页；`order` 来源内全局连续；会员购 SourceKey 不加 `lesson_id`；后台不自动展开），写入草案 01 v0.3；`parse.add_sources` 定名与 `NET_*` 细分写入 ADR-006 新增的"P2 落地的细节"一节。有意差异新增 D10～D13。新增推迟事项：互动视频探查与 `media.stream_options`（P3）、`parse.replace_source`（随筛选 backlog）、系列 / 收藏夹第 2 页与大歌单的补录、macOS / Linux 代理实测、短信真实流程（P5）、2.x 缺陷 10 条（P3 定）、多账号切换与 Cookie 自动刷新（backlog）；课堂与会员购课程的成功样例继续推迟 |
| 2026-11-30 | 规划（E5 跟进） | E5 完成：ffmpeg-build 通过 [ffmpeg-build#2](https://github.com/ScottSloan/ffmpeg-build/pull/2) 改造为五平台 CI 构建与 Release 发布，首个 Release 为 `v9.0.1-1`，包含 ffprobe、源码校验和 GPL 许可。W13 定为 GPL-2.0-or-later。新增锁定文件 `tools/ffmpeg.lock.toml`，并同步更新 ADR-005 第 3 节 |
| 2026-11-30 | P2 | 补测 R7 §4 中验收阶段为 P2 的"core 解析 1282 集"（收尾时漏掉）：同一份录制、同样方法，3.x app 会话路径之后 5 次的中位数 0.039 s（2.22 为 0.049 s），进程峰值工作集 37.8 MB（2.22 为 98.4 MB），达成。结果写入 R7 第 5.1 节与 P2 报告第 2.5 节；新增本机手动运行的 `crates/app/tests/perf.rs`，`bili23 dev parse` 的输出增加 `elapsed_ms` |
| 2026-11-30 | P2 | 2.22 的 1600 任务长测部分完成（R7 第 2.5 节）：维护者经代理下载 1640 个任务，并发 3，约 78 分钟全部完成，2 个任务读超时，没有停摆，界面与操作响应正常；进程峰值工作集 457.6 MB。不满 2 小时，运行期间的资源曲线因 `monitor` 跟踪了 venv 启动器而没有采到（#535 已修复）。第 4 节的性能基线推迟项改为只剩下载吞吐 |
| 2026-11-30 | P2 | 2.22 的下载吞吐已测（R7 第 2.6 节）：`BV1R1e4zKEh1`（4K HDR 60fps，3.07 GB），有线直连，单任务，下载 3 次，吞吐 8.00 / 8.92 / 13.49 MB/s，中位数 8.92 MB/s；2.22 进程 CPU 平均 11%～19%，吞吐主要受网络影响。2.22 的性能基线中需要你手动测的两项都已做过（1600 任务长测不满 2 小时，你决定不重跑，P3 以 R7 第 2.5 节的数据为对照），第 4 节的推迟项移除；R7 第 4 节补上 P3 的两项对照目标 |
| 2026-11-30 | P3 | P3 开始，执行清单 [P3-checklist](docs/phases/P3-checklist.md) 经确认（Q1～Q19、W8、2.x 缺陷 10 条全部按建议；本阶段代码与文档 PR 的推送、建 PR、CI 绿后合并已授权，联网与测试 tag 逐项询问）。W8 按清单 3.1 节定（`BILI23_SOURCE_KEY`、`trash` crate、迁移前备份 + 每周滚动 4 份），待 P3 实现后写入草案 03 并移出第 3 节 |
| 2026-11-30 | P3 | P3 完成，报告见 [P3-report](docs/phases/P3-report.md)。PR #539～#543、#545～#557：SQLite 基础设施与任务库、随包 FFmpeg 的运行与产物比对进 CI、下载地址 / CDN 表 / 选流 / `media.stream_options` / 互动视频探查、下载引擎（续传、完整性、CDN 回退）、调度器与 `task.*`、后处理与附加内容（SourceKey 标签、弹幕 ASS、NFO、JSON）、媒体库 L1（三平台真实文件系统 CI）、正式的任务流水线与 `bili23 dev download`、发布流程随包 FFmpeg（两次测试 tag，修了两类核对问题）。验收：产物流信息（19/19，随包 9.0.1）、去重与文件状态（三平台）、6.1 回归项（#509 长测除外）通过；3.x 的 1600+ 任务 2 小时长测与该场景的峰值内存、#555 的测试 tag 你决定不做，记入第 4 节。W8 已定（`BILI23_SOURCE_KEY`、`trash` crate、迁移前备份 + 每周滚动 4 份），写入草案 03 v0.3，移出第 3 节。有意差异新增 D14～D22。ADR-005、ADR-006 追加"P3 落地的细节"。吞吐（R7 §5.2）：3.x 中位数 19.06 MB/s、CPU 平均 11～16%、峰值工作集约 36 MB（2.22 为 8.92 MB/s、11～19%、268.6 MB；没有交替测量） |
| 2026-11-30 | P3 | 按你的要求调整工作方式（写入 CLAUDE.md 与第 7 节）：阶段中途只做 check / clippy，测试只在收尾时跑；每个阶段只提交一个 PR；长任务可以分轮。CI：`coverage`、`ffmpeg-products`、`library-realfs` 移到 `release.yml` 构建之前（失败不发布），`ci.yml` 只在 PR 上触发，`next` 的必需检查改为 lint 与三平台 test 四项 |
| 2026-11-30 | 半期审计 | 开发半期仓库审计，报告见 [2026-11-30-midterm-repo-audit](docs/audits/2026-11-30-midterm-repo-audit.md)：已跟踪 243,644 行，其中 fixtures 占 68.5%，有效手写生产代码约 2.6 万行；没有误跟踪的构建产物、依赖或凭据。按你的决定：补全 `.gitignore`；黄金样例（`golden/ffmpeg/` 除外）、接口录制、`tools/golden-export/`、`tools/perf-baseline/` 改为只留在本地（410 个文件停止跟踪），读它们的测试用 `require_fixtures!` 缺数据即跳过，`BILI23_REQUIRE_FIXTURES=1` 时不允许跳过（约定写入 CLAUDE.md 与 `fixtures/README.md`）；过程文档在 3.0 发布前停止跟踪（第 4 节）；本机 `target/` 清理，释放 89.4 GiB。新增 [ADR-009](docs/adr/ADR-009-local-tests-and-fixtures.md)（取代 ADR-005 §3 第 5 条）：CI 只做静态检查，`ci.yml` 三平台作业去掉测试（作业名不变，仍是必需检查），`release.yml` 去掉构建前的 coverage、ffmpeg-products、library-realfs；测试都在本机运行，发布前跑新增的 `cargo xtask pre-release` |
| 2026-12-01 | 推迟事项整理 | 新增 [docs/deferred-items.md](docs/deferred-items.md)：汇总 STATUS、P0～P3 报告与清单、半期审计、ADR、ledger、Plan、设计草案中的全部推迟项，逐条核对。仍需跟踪 55 条（P4 6、P5 17、P6 6、3.1 及以后 4、3.0 之后 4、等素材 6、本机操作 4、永久不做 8），其中 23 条原先未登记；已完成或已结案 17 条移出。第 4 节改为按去向分组的摘要。你按建议拍板 10 条：配置文件 0600 与导出不含凭据改到 P4（原定 P1）；`completions`、panic hook 进 P4，`doctor --bundle` 到 P5；字幕 ASS 换行缺陷在 P4 修正（D23，原定 P3 讨论）；命名规则库统一为 P5；macOS / Linux 性能基线改为有实机才测；P4 不推 tag，#555 验证留在 P5；SourceKey 标签兼容性核对并入 P6 验收（原定 P3）；3.x 的 1600+ 任务长测改为 3.0 发布前跑一次；Web 端 Cookie 自动刷新定为 3.0 之后；macOS / Linux 真实文件系统登记为本机操作。第 3 节新增 W19（CI 作业改名）、W20（2.22.x 继续提供下载的期限）。第 6 节 P4 草案并入 P4 组。按 ADR-009 同步修改过时说法：R7 §3、草案 01、草案 03 §13、ledger 第 1、16、17、19 行；ADR-002、ADR-006、Plan 10.3 / 10.4 只追加注记 |
| 2026-12-01 | 文档核对 | 按你的要求对照 P3 结束时的源码，逐条核对 ADR、设计草案、Plan、porting-ledger 与约定文档（三组只读核对，约 80 条发现，逐条复核）。已接受的 ADR-001～007 文末追加"文档核对注记"，ADR README 补上"部分取代 / 追加注记"的规则；草案 01、03 在正文标注与实现不一致的段落，文末新增"与 P3 实现的差异"一节；草案 02 就地更正（`tz` 默认值、FirstOf、240 个 UTF-16 单元、冲突改名不看 SourceKey、`??` 可连写、`naming.bindings` 不生效）；Plan 新增附录 B（12 条）并在正文标注；ledger 第 8、17 行更正；CLAUDE.md、STATUS 第 7 节、`fixtures/README.md`、CONTRIBUTING、PR 模板、`docs/ffmpeg-components.md`、调研 README 中的测试做法与 CI 检查项对齐实际（阶段收尾用 `cargo xtask pre-release --skip-realfs`，只设 `BILI23_REQUIRE_FIXTURES=1` 不够）。推迟事项总表升 v1.1，新增 15 条（P4-07～P4-16、P5-18～P5-21、P6-07），更正 P4-01、P4-03；第 3 节新增 W21（P4 契约的前置决定）；第 6 节 P4 草案相应调整。代码没有改动 |
| 2026-12-01 | 文档核对 | W21 已定（你按建议拍板）：a. 只有 `LIB_DUPLICATE` 映射为 9，其余 `LIB_*` 为 1，6 与 9 由 CLI 按任务汇总状态得出，130 由 CLI 捕获中断，非交互时查重询问按跳过处理，4 只用于登录类交互；b. `schema_version` 只放在事件封套与 CLI 顶层输出，`schemars` 加入 D1 白名单，媒体库行 ID 保持 `i64` 作为例外，`CoreError` 的 JSON 以代码为准；c. `task.create` 只接受已展开的 NodeId，由调用方编排展开，会话内重复按 SourceKey 去重。结论写入 ADR-006 文末"W21 的结论"，W21 移出第 3 节；推迟事项 P4-07、P4-09、P4-10 改为"已定，P4 实现"；第 6 节 P4 草案、Plan 附录 B 同步 |
| 2026-12-01 | P4 | P4 开始，执行清单 [P4-checklist](docs/phases/P4-checklist.md) 经确认（Q1～Q15 全部按建议）：引擎持有者锁 `engine.lock` + `IO_ENGINE_BUSY`；CLI 前台运行任务（新增 `task run`）；412 停止派发新取流、`-509` 60 秒降速窗口；日志 `AppPaths::logs` 按天滚动保留 14 天；`[library.dedup]` 配置键与 `--on-exists`；短信登录、`naming.*` / `notice.*`、`config import` 移到 P5。本地分支 `feat/p4-cli-alpha` |
| 2026-12-01 | P4 | 第 1 轮（core 前置）完成，本地提交 `de379ba1`、`6fddd0eb`：契约类型移到 domain 并派生 `JsonSchema`（`schemars` 加入 D1 白名单）；退出码按 W21-a（只有 `LIB_DUPLICATE` 为 9）；`task_create` 同批按 SourceKey 去重，返回 `CreateReport`；配置 `[library.dedup]`、`CreateOptions.dedup / non_interactive`，覆盖 / 替换经回收站退役旧变体（失败只警告）；引擎持有者锁 `engine.lock` 与新错误码 `IO_ENGINE_BUSY`，任务服务分"只管理 / 运行"，查询不取锁；412 停止派发新取流，`-509` 60 秒降速窗口；`config.*`、`system.version / doctor / check_update`（verhub，独立客户端不带 Cookie）；非 Windows 平台权限 0600 / 0700；导出配置不含凭据，代理地址不允许内嵌用户名密码。中途只跑了 check / clippy 与直接相关的单元测试 |
| 2026-12-01 | P4 | 第 2、3 轮完成，本地提交 `1d5b88c6`、`39210db7`：`bili23-cli` 拆为库 + 可执行文件；正式命令 `login / logout / parse / download / task / config / library / doctor / version / completions`，全局 `--data-dir / --json / --jsonl / --non-interactive / -v / -q / --no-color / --proxy`，`--json` 顶层带 `schema_version`；`selection.prepare` 用例（求值 → 加载剩余页 → 展开）；`task run` 前台运行；交互终端中查重问题按情形分组询问；`tracing` 日志（`AppPaths::logs`，按天滚动保留 14 天，写出前脱敏）与崩溃报告（保留 10 份）；Ctrl-C 一次落盘退出 130、两次立即退出；`dev download` 改为调用正式编排；字幕 ASS 换行写成 `\N`（D23，ledger 登记）；后缀预留接上 `longest_suffix`；`pre-release` 跑 CLI 测试时开 `dev` 并设严格变量；`TaskSummary` 增加 `final_path`、`outcome` |
| 2026-12-01 | P4 | P4 完成，报告见 [P4-report](docs/phases/P4-report.md)。一个 PR（本地分支 `feat/p4-cli-alpha`）：契约类型移到 domain 并有 JSON Schema 快照；正式 CLI 与 `--json` / `--jsonl` 契约、退出码；`config.*`、`system.*`、`selection.prepare`、`task.run`；引擎持有者锁 `IO_ENGINE_BUSY`；风控作用于下载队列（412 停止派发、`-509` 降速）；查重配置键、`--on-exists` 与覆盖 / 替换；`tracing` 日志、脱敏、崩溃报告；非 Windows 平台 0600；字幕 ASS 换行 `\N`（D23）。验收：CLI 端到端与退出码 0～9、130 全部有自动化用例；本机 Windows 干净环境完成"扫码登录 → 解析 → 下载 → 合并 → 入库"（测试账号）与重复下载退出 9；契约快照稳定；`cargo xtask pre-release --skip-realfs` 全部通过。验收中发现并修正 P3 遗留缺陷：番剧 / 课堂 / 课程的 `episode_title` 没有派生，番剧默认文件名错误。推迟事项总表 v1.2：P4 组关闭，新增 P5-22、P5-23、MAN-05（原 P4-06）、MAN-06。第 3 节新增 W22（批量退出码的细化）。第 6 节改写为 P5 的下一步 |
| 2026-12-01 | P4 | 你自己验收 CLI，期间的改动（同一个 PR）：新增 [docs/cli.md](docs/cli.md) 使用说明；CLI 用户可见文案按 P0/P1/P2 审查修改（参数错误说清对象与取值，扫码登录区分过期 / 失败 / 非交互，"完成（有警告）"逐条列出警告，统一用"版本"，帮助文本去掉反引号）；修正 `exit_codes` 偶发失败（调度器加屏障 `Engine::sync`，风控暂停时先过屏障再判断，F6）；release 改为 `opt-level = "s"`，哈希 / TLS / SQLite 保留 3，CLI 18.3 → 14.2 MiB（F7）。与同类 Rust 项目比较体积后你决定不再继续压缩（差距主要在随包 FFmpeg 与 TLS 实现），以比 2.x 小、快为准。`pre-release --skip-realfs` 重跑全部通过 |
| 2026-12-01 | P4 | P4 的 PR [#562](https://github.com/ScottSloan/Bili23-Downloader/pull/562) 已合并到 `next`。W22 已定（你确认按实现）：批量下载有失败的任务为 6，但全部任务都失败、且各自错误的退出码相同时用那个退出码（例如唯一的任务合并失败为 7）。写入 ADR-006"P4 落地的细节"，W22 移出第 3 节；P4 报告第 3 节第 1 条、第 7 节与 `docs/cli.md` 第 5 节同步 |
| 2026-12-01 | P4 | 以 2.x 老用户的视角复查 CLI 后补上易用性（子代理调查，你确认"现在修复"）：`parse` 列出来源内的序号（修正与 `--select` 不一致）、时长、日期、UP 主、章节分组、中文类别，`--streams` 改为每档画质一行的表格；`download` 每个任务开始时打印实际选中的画质 / 编码 / 分辨率 / 音质与预计大小，降级、音质不存在、只能试看时提示，结束后列出文件大小与带扩展名的路径；进度条显示百分比、剩余时间与当前任务；默认输出目录退回系统"下载"目录，并在联网之前检查；`--danmaku [格式] / --subtitles [格式] / --cover [格式] / --nfo / --metadata / --chapters`（不写格式时按配置；新配置键 `extras.cover_format`；配合 `--streams none` 可以只下载弹幕等附加内容）；`config set` 的数组键接受逗号分隔；中断后提示续传，重新运行同一条命令复用没有结束的任务。core 的契约变化见 ADR-006"P4 合并后的补丁" |
| 2026-12-01 | U 轨道前的文档整理 | 你决定**先做 UX 轨道 U0 → U1 → U2（各开一个会话），U2 交付后再开 P5**，取代 Plan 8.1、8.2"两条轨道并行"的安排（U0～U2 原定与 P0～P2 同步，实际都没有开始）：Plan 新增附录 B-13，第 1、2.2、6 节改写，下一步是 U0（仍要你先给出"PySide6 下绕了远路的 UI 点"清单）。第 6.2 节记下 U 轨道与 P5 前的准备事项：能力对齐清单在 U0 或 P5 开头从 2.22 盘点；本机还没有 pnpm，`apps/gui` 只有发布用的 Tauri 骨架与静态占位页；W11 在 P5 执行清单中定；U3 提前招募 5～8 名用户。第 3 节新增 W23（没有 macOS / Linux 实机时 U2 技术验证、并存安装验收、2.x 卸载提示怎么验证）。对照 P4（#562）与 #564 之后的源码核对全部文档（四组只读核对，约 75 条发现，逐条复核后经你确认全部按建议）：已接受的 ADR-000、002、003、004、005、006、007、009 文末追加"文档核对注记（P4 之后）"，ADR README 补上追加节的类型；草案 01、03 的差异一节补 P4 与 #564 的变化（复用未结束任务、`find_first`、来源类型与 `flags`）并更正章节号与行号，草案 02 就地更正后缀预留、覆盖 / 替换、封面与字幕文件名，设计 README 的版本号改为 v0.3；Plan 附录 B 补记 P4 的落地情况；`docs/cli.md` 更正 Ctrl-C、进度条、`--streams` 默认值、数组键；ledger 第 17 行、`docs/ffmpeg-components.md`、R1 / R4 / R5 / R7 与调研 README 更正过时说法；CONTRIBUTING、PR 模板、`fixtures/README.md` 的本地检查与测试对齐 CI 与 `pre-release`，功能分支命名按实际的 `<类型>/<描述>`（你确认）；根 README 补链接；`.gitignore`、`tools/ffmpeg.lock.toml` 只改过时注释。推迟事项总表 v1.3：L31-04 结案（DONE-33，#564 之后 3.x 不再把 avif 嵌入 MP4），新增 P5-24（日志 span 与覆盖面）、P5-25（`find_first` 没有实现）、P5-26（`config set` 的可选数组键）；仍需跟踪 60 条，已结案 33 条；第 4 节同步。代码没有改动 |
| 2026-12-01 | CLI 易用性第 2 轮 | 你让 AI 模拟真实用户、对照 BBDown 实测 CLI，问题清单 B1～B24 的执行清单全部按建议确认（本地分支 `fix/cli-ux-round2`，已随 PR #566 合并）。修：重新运行同一条命令时只有选项相同才复用未结束的任务，选项不同则删除旧任务、按新选项重建（`CreateReport.replaced`，B1）；建任务前预检输出目录与 FFmpeg（B4、B5）；失败的原因、任务 ID 与出路（`task retry / remove <ID>`、改选项重跑）在汇总中写全（B2、B3）；`doctor` 的 FFmpeg 组件核对误报（parser 只认 `--enable-parser=`，常规完整构建全被报缺；P4 报告第 4 节第 8 条更正）与提示文案（B6）；文案（B7）；覆盖时的最终路径（B8）；没有字幕 / 章节时提示（`detail.notes`，B9）；BV 号本地校验（B10）；`--help` 末尾的退出码表（B11）；不带参数退出 2（B12）；跳过时写出已有文件的位置（B13，全局查重保持）；全局选项归到"全局选项"标题、`-h` 不显示（B15）；`--danmaku <链接>` 把链接挪回链接列表（B16）；`--on-exists skip / keep_both / replace`（旧写法仍接受，B17）；`task list`、`library list` 加日期、进度 / 大小、版本数（B18）；`-j/--jobs`（默认仍为 1，B19）；帮助首行改为"预览版"（B21）。另修 #564 遗留：`--streams none` 时附加内容一项都不写。不修：B14（便携模式已有，补文档）、B22（POST-05）、B23（NO-09）、B24（P5-27）；B20 等现场信息（MAN-07）；新登记 P5-28（`--proxy` 与 `config set` 同一次运行会写进配置），你决定一起修，已结案（DONE-34：`config.*` 以去掉临时覆盖的配置为准）。core 契约的改动记入 ADR-006 文末"CLI 易用性补丁第 2 轮"；推迟事项总表 v1.4；`docs/cli.md` 同步。主检出目录 `cargo xtask pre-release --skip-realfs` 全部通过（459 + CLI 16 个测试，没有因缺数据或缺 FFmpeg 跳过） |
| 2026-12-01 | CLI 易用性第 2 轮（复测） | 你复测后提出 5 个小问题（同一分支，已随 PR #566 合并）：跳过的条目只在汇总中列一次（此前过程中、汇总中各一行）；进程被强行结束后，残留的"下载中"等状态在没有进程持有引擎锁时查询为 `queued`、`outcome.interrupted`（`task list` 显示"queued（中断）"，ADR-006 补丁第 9 条）；建任务后的提示先说删除旧任务、再说新建，汇总的结局与计数都写标准输出、按顺序出现；输出目录不可用时退出码 2（第 10 条）。`-j` 默认值：你决定保持 1（DONE-15 的结论不变；批量时用 `-j` 或 `config set download.max_concurrent_tasks`）。 |
| 2026-12-01 | CLI 易用性第 2 轮 | 你提出 CLI 应与 2.x 一样支持 English、简体中文、繁体中文。技术上可行，但译文与方案要与 GUI 共用，登记为 P5-29，随 W11 的 i18n 方案在 P5 一起做（W11 的说明补上"同时覆盖 CLI"）；现状是 CLI 文案全部写死为简体中文（P4 清单 Q9），`--json` 不受影响。只改文档 |
| 2026-12-01 | UI demo | 你调整 UX 轨道：GUI 是重中之重，3.x 不照搬 2.x 界面，先做轻量的纯前端 UI demo 定样式、布局、配色。执行清单全部按建议确认。调研 2.x（PySide6）与三家竞品（A `lanyeeee/bilibili-video-downloader`、B BiliFlow、C `j4rviscmd/bilibili-downloader-gui`，均为 MIT，只借鉴思路），写成 [docs/ux/01-research.md](docs/ux/01-research.md)；新建 `prototypes/ui-demo`（Vite + React + TS + Fluent UI v9 + Motion + dnd-kit + TanStack Virtual + Zustand；pnpm 10.34.9 经你同意用 corepack 启用），包括主框架与导航、多标签解析（卡片 / 列表切换与共享元素过渡、分组吸顶、选择表达式、下载选项面板、查重对话框）、下载列表（1200 条虚拟列表）、可视化命名编辑器、媒体库、设置、扫码登录、首次启动告知。初稿给出三套视觉方向，你选定：保留"晴空""放映厅"两套主题风格、可在设置中切换；强调色可自定义；卡片样式可选、默认标题叠在封面上；大方向按 demo 定，细节后续打磨。设计说明写成 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md)（设计原则、信息架构、设计 token、动效规范、给 P5 的提示）。demo 覆盖 U0、U1 与 U2 的视觉部分，U2 只剩 Tauri 技术验证（第 2.2、6 节；Plan 附录 B-13 追加注记）；"PySide6 下绕了远路的 UI 点"不再是前提。新增 W24（UX 待定事项）。合规扫描范围加入 `prototypes/`（`xtask/compliance-rules.toml`）。修正第 8 节两条"CLI 易用性第 2 轮"的"未推送"（已随 PR #566 合并）。报告见 [U-demo-report](docs/phases/U-demo-report.md) |
| 2026-12-01 | UI demo（PR #567 期间的细节调整） | 你决定 PR 开一阵子、期间做大量细节调整。已做：樱桃汽水的展开式导航、随强调色染色的表面并入晴空，拉开与放映厅的差异（导航栏、卡片样式都加"跟随主题风格"）；下载页顶部改为紧凑的当前速度（速度折线、剩余时间）；标题栏解析框加深一层底色；封面占位改为 2.x 式的灰色；下载选项从侧边面板**改回 2.x 的弹出式对话框**（媒体 / 附加内容 / 保存，媒体信息可预览）；新增第三套主题风格**简约**（参考 macOS 的简洁窗口：侧栏贯通到顶部、白色内容区、无底框卡片）。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) 第 0 节 D6～D11 |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 设置加"解析"分组：默认视图（卡片 / 列表即经典树形）、默认勾选、下载前弹出下载选项；解析页工具条的选择表达式与筛选改为默认收起、点开展开，位置分开；下载页补上 2.x 的筛选（内容类型、画质）与排序（加入时间 / 标题 / 文件大小 / 下载进度）；2.x 的"收藏"入口由 AI 决定为导航栏弹出面板（列出稍后再看、历史记录、各收藏夹、订阅合集，点一项在新标签解析，可多选一起解析），W24 的 UX-2 已定。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) 第 0 节 D12～D15 |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 同步 IvanHanloth 在 PR 分支上的 8 个提交（全局搜索、多选与框选、标签栏、下载状态同步、命名编辑器缩进等）；修正叠加卡片上看不清的画质徽标。解析列表改为直接拖动框选（Ctrl / Shift 拖动追加，此前须按住 Ctrl）；命名规则移出导航栏，改为"设置 → 命名 → 命名规则"的二级页面。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D16、D17 |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 你认为导航栏上只有"收藏"是弹出面板、与其他页面入口不协调；按你选定的方案，收藏入口改为解析页的新标签页（起始页：链接框 + 我的收藏 + 最近解析），导航栏移除"收藏"，全局搜索加"打开 我的收藏"。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D18（取代 D15） |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 下载页：速度只显示一个速度值（去掉折线与卡片）；任务卡片补齐 2.x 的信息（封面上的类型与时长、UP 主与加入时间、画质 / 编码 / 音质 / 格式与附加内容标签、"已下载 / 总大小 · 速度 · 剩余时间"、完成时间、失败原因）。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D19（取代 D7） |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 解析页列表视图补回 2.x 的多列：序号、标题、备注、下载状态、时长、时间（投稿 / 收藏 / 观看 / 添加时间，随来源变化），可选 UP 主；点表头排序，拖动表头调整顺序，"列"按钮与"设置 → 解析 → 列表视图的列"可勾选显示与排序。卡片视图不变。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D20 |
| 2026-12-02 | UI demo（PR #567 期间的细节调整） | 标签栏、命名规则编辑器的拖动读屏说明与播报改为中文（与列表视图的列共用 `components/dndA11y.ts`）；标签栏新增键盘调整顺序 Ctrl+Shift+左右方向键。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D21 |
| 2026-12-04 | UI demo（PR #567 期间的细节调整） | IvanHanloth 的一轮整体打磨：各页统一页面标题、选项行、视图切换、空状态的样式与叫法，工具按钮只留图标，删掉多余的说明与统计数字；强调色太亮时主按钮自动用深色字，品牌色文字按对比度选档；导航顺序改为解析、媒体库、下载；命名规则可以新建和删除，有规则的类型各有一条默认规则，下载时自动取用；补上列表、命名片段、媒体库列表的键盘操作，"减少动态效果"覆盖到对话框与抽屉；修正这期间发现的交互问题。设计说明第 2～6 节按 demo 现状重新核对，并补记 PR #568 以来的决定。见 [docs/ux/02-ui-design.md](docs/ux/02-ui-design.md) D22～D32 |
| 2026-12-04 | 2.x 对齐（#569 等） | 2.x 开发分支在冻结点 `492b87eb` 之后有 4 个提交（`7637ac8e` #569 CDN 探测重构、`be242c38` #563 退出前刷新剪贴板、`6efedafc` #544 未登录下载确认、`51b4dd46` CHANGELOG），登记为 ledger 第 22～25 行；冻结点不变（等 v2.22.0 tag，E1）。3.x 的探测原先也是先 HEAD、5xx 按节点级失败，有与 #561 相同的问题。执行清单 Q1～Q4 你按建议确认，本地分支 `fix/cdn-probe-align`：探测只发一次 `Range: bytes=0-0` 的 GET；原始层全部失败后才探测镜像层（窗口不跨层）；一次探测内同节点同层只请求一次、节点不通时两层都跳过；镜像地址的错误状态码按对象级，不计入健康度（探测与分片下载都如此）；取消地区：`download.cdn_area`、`cdn_mirrors_cn / _ov` 合并为 `download.cdn_mirrors`（10 个镜像，国内在前），`Tier` / `FallbackStage` 改为原始 / 镜像两层；不提供"镜像优先"开关（D24）；CLI `download` 在未登录时提示一行（#544），GUI 的确认对话框与 #563 登记为 P5-30、P5-31。黄金样例 `cdn/` 不重导，按行把地区映射到合并表的对应一段，`cdn_golden` 逐条一致。ledger 修订 D22，新增 D24、D25；ADR-003、ADR-006、R5、R6 追加注记；`docs/cli.md`、推迟事项总表 v1.5 同步。主检出目录 `cargo xtask pre-release --skip-realfs` 全部通过（464 + CLI 16 个测试，覆盖率门槛通过，跳过的 7 个都是 `#[ignore]` 的长测，没有因缺数据或缺 FFmpeg 跳过） |
| 2026-12-04 | 对照基准切换到 v2.22.0 | v2.22.0 已于 2026-12-04 发布（`bef5a5ec`），是 2.x 的最后一个版本。执行清单 Q1～Q4 你按建议确认，本地分支 `docs/v2.22.0-baseline`。**对照基准**由 `492b87eb` 切换为 v2.22.0：CLAUDE.md 硬约束、ADR-001（文末追加"v2.22.0 发布后的注记"）、Plan（附录 B-14）、porting-ledger、推迟事项总表、R1 / R2 / R5 / R6 / R7 与调研 README、`fixtures/README.md` 同步；ledger 的登记规则改为"2.x 不再发版，万一再出补丁仍照本表登记、基准顺延"。**补登记**：`492b87eb..v2.22.0` 共 17 个提交，此前登记的第 22～25 行中 3 个哈希因发版前改写历史不在 tag 上（补丁内容相同），已更正；新增第 26 行（#525：网页版稍后再看链接、裸 ID 的边界、剪贴板提取链接）、第 27 行（#571：打包产物自检、静态运行时 v0.2.2）、第 28 行（darkdetect 降级）、第 29 行（CHANGELOG 与运行时版本）。**3.x 对齐**：`crates/api/src/url.rs` 识别 `bilibili.com/list/watchlater`，链接带 `bvid=` 时以它为定位目标（`TargetKey::Bvid`）；裸 ID 的边界与 v2.22.0 一致（原先用 `\b`，`看看BV1…吧` 识别不出），ID 取命中裸 ID 规则的那一段；有意差异 D9 修订为只剩 ID 提取的残差。剪贴板提取、GUI 产物自检、主题降级登记为 P5-32～P5-34（推迟事项总表 v1.6）。**黄金样例**按 tag 在本地重导（导出器默认基准改为 `v2.22.0`，CDN 导出去掉地区，新增 url 样例 8 个）：只有 `url/`、`cdn/` 有变化，其余类别（含入库的 `ffmpeg/`）逐字节不变；`cdn_golden` 改为直接与合并后的镜像表比对，删去 `CDN_MIRRORS_CN_LEN`；`golden-diffs.toml` 删去过期的 `e_word_with_av`、新增 D9 残差 2 条。接口录制不需要重录。**外部待办**：E1 完成；E2、E3 用 `gh` 只读核对，结果写入第 5 节与 R6 文末（没有在 GitHub 上评论或关闭 issue）。主检出目录 `cargo xtask pre-release --skip-realfs` 全部通过（466 + CLI 16 个测试，覆盖率门槛通过，跳过的 7 个都是 `#[ignore]` 的长测，没有因缺数据或缺 FFmpeg 跳过）；`check-deps`、`check-compliance`、`check-endpoints` 通过 |
| 2026-12-04 | UI demo 定稿 | 你确认 UI demo 改好了，**P5 的界面在 demo 的基础上实现**（以 demo 的代码为前端工程的起点，假实现按 02-ui-design 第 6.1 节换成 core 调用；前端目录与 demo 目录的去留在 P5 执行清单中定），取代此前"demo 不是 P5 前端工程的起点"的说法：CLAUDE.md、02-ui-design（D33、第 6 节）、demo README、U-demo-report、Plan 附录 B-13 注记、第 1、2.2、6 节同步。合并 `next`（对照基准切换到 v2.22.0、CDN 探测对齐），解决本看板与 Plan 附录 B 的冲突。PR #567 准备合并 |
| 2026-12-15 | P5 | P5 第 1 轮：`prototypes/ui-demo` 迁到 `apps/gui/web` 作为正式前端工程（删除 `shell-web`），Tauri 宿主接入 `bili23-app`（用例命令、`core://event` 事件桥、`cover://` 封面协议、界面偏好 `ui.json`、启动取引擎锁与失败后重试），前端生成 DTO 类型并去掉全部模拟数据：外壳、登录、设置、解析、下载、媒体库、全局搜索接入 core；命名规则库仍是本地实现。`release.yml` 的 GUI 作业加装 Node 与 pnpm。因后端未完成而没有接入或近似实现的功能整理为 [P5-backend-gaps](docs/phases/P5-backend-gaps.md)（G1～G23） |
| 2026-12-23 | P5 | 登记 2.x 在 v2.22.0 之后的 7 个提交（ledger 第 30～34 行）：收藏时间 / 观看时间在二次解析后丢失（#582）3.x 也有，已在后续分支修正；剪贴板识别规则收紧（#584）并入 P5-32；其余不适用。试用反馈修正：历史记录、收藏夹条目先二次解析再取流，分页来源改用页码条，起始页列出自己的收藏夹与订阅的合集（`account.folders`，P5-08 只剩追番）；另补大会员账号的可用性判断、任务封面、Windows 上打开所在文件夹。第 1 轮按你的要求先提 PR，不等阶段收尾；P5 还没有完成，阶段报告与全量测试留到收尾 |
| 2026-12-23 | P5 | 第 2 轮（本地分支 `feat/p5-gui-2`，从第 1 轮的 PR 分支开出）：命名规则库与 `naming.*` 用例（P5-04 完成，P5-22 只剩通知收件箱）。自定义规则存在 `naming-rules.json`，按 `naming.bindings` 取用，下载选项可以临时改用一条；重复建任务时规则内容不同也算选项不同。命名编辑器去掉本地渲染，改用 core 的校验与预览，新增文本视图编辑与 2.x 规则转换。在 Windows 上用真实视频验证：预览与落盘路径一致。本机缺少 `fixtures/api` 录制数据，`crates/app/tests/pipeline.rs` 中新加的断言还没有执行过，阶段收尾时要在有数据的机器上运行 |
| 2026-12-23 | P5 | 第 2 轮：识别分享链接（P5-32 完成，ledger 第 26、34 行）。提取规则放在 core：主动输入（解析输入框、全局搜索、CLI）从分享文案中取出链接，剪贴板自动识别按 2.x #584 只认强信号。GUI 新增"识别剪贴板中的链接"，默认关闭，窗口获得焦点时由宿主读一次，内容不交给前端。新增依赖 `arboard`（只读文本） |
| 2026-12-23 | P5 | 第 2 轮：通知收件箱（P5-22 完成，ADR-006 文末追加"P5 落地的细节"）。`notice.pending / dismiss` 用例与 `notice.dismissed` 事件；同类通知合并计数，风控暂停解除时撤回；启动时检查 FFmpeg 与默认保存位置（R2 §2.1.2 登记的两条 2.x 提示），改好设置后自动撤回。界面在标题栏加铃铛 |
| 2026-12-23 | P5 | 第 2 轮：解析列表的下载状态改由 core 给出（P5-18 完成）。会话快照的条目带 `library_state` / `task_state`，任务或媒体库变化时发 `parse.nodes_updated`；还没有展开的稿件（收藏夹、空间等列表）按分P汇总，此前一律显示为未下载；移除记录、文件丢失后标记随之更新，此前不变 |
| 2026-12-23 | P5 | 第 2 轮：补齐一批后端缺口。修正查重 `find_first`（P5-25）、`config set` 的可选数组键（P5-26）、`not-in-library` 对未展开稿件的判断、单个来源解析失败时页面空白；新增未登录下载确认（P5-30）、`config import` 与代理密码（P5-23、G21）、脱敏诊断包（P5-17，新增依赖 `zip`）、追番追剧列表与收藏搜索（P5-08）、默认勾选策略（P5-20 的一部分）、媒体库文件夹可达性（G20）。跑了直接相关的测试，并在测试数据目录上实测了界面；追番接口、代理密码没有用真实账号和代理试过，全量测试留到阶段收尾 |
| 2026-12-23 | P5 | 第 2 轮：按账号判断条目能否下载（G16b）；下载选项的字幕语言与不合并（G8）。核对配置键时发现 `postprocess.merge`、`keep_original_streams`、`parse.background_resolve` 三项只有开关、没有生效，均已实现（草案 01、03 的差异表已更新）；修正只开"嵌入字幕"时不下载字幕、标签页标题停在链接上、只查询任务时退出不关任务库。新增单实例与启动自检（P5-33），`release.yml` 在三个平台的产物上运行自检，**流水线步骤还没有实际跑过**，要等下一个测试 tag。实测了界面、一次不合并的真实下载、自检与单实例（Windows）；字幕语言没有用带字幕的视频在界面上试过，全量测试留到阶段收尾 |
