# 推迟事项总表

> 状态：**v1.1（2026-12-01）**。v1.1 加入文档核对新增的 15 条（第 1 节）。维护者确认第 2 节的 10 条全部按建议处理；STATUS 第 4 节已改为按去向分组的精简版，第 5 节的过时说法已同步修改。
> 维护：新增或关闭推迟项时，先改本文对应分组，再同步 STATUS 第 4 节的计数与一句话摘要；每个阶段收尾时核对一遍本组。
> 用途：把散落在 STATUS 第 4 节、P0～P3 的报告与清单、半期审计、ADR、porting-ledger、Plan、设计草案中的"推迟 / 延后 / 暂不 / 留到某阶段 / 待补录"条目汇总到一处，逐条核对现状，并按去向重新分组。STATUS 第 4 节只保留按去向分组的摘要，详细内容以本文为准。

## 0. 读法

| 记号 | 含义 |
|---|---|
| **仍有效** | 目标阶段还没到，条目本身成立 |
| **已过期** | 写明的目标阶段已经结束，却没有处理，需要重新排期 |
| **前提被取代** | 条目所依赖的前提被后来的决定推翻（主要是 ADR-009：CI 不再运行测试、黄金样例与接口录制只留在本地），需要改写或撤销 |
| **可合并** | 与另一条重复或高度重叠 |
| ☆ | **没有登记在 STATUS 第 4 节**，只散落在报告、清单、ADR 或其他文档中 |
| 【事实】【推断】【提议】 | 同 CLAUDE.md 的约定 |

出处写法：`STATUS §4` 指 STATUS.md 第 4 节；`P3 报告 §4` 指 `docs/phases/P3-report.md` 第 4 节；`P3 清单 Q14` 指 `docs/phases/P3-checklist.md` 的 Q14；`审计` 指 `docs/audits/2026-11-30-midterm-repo-audit.md`；`ledger 第 n 行` 指 `docs/porting-ledger.md` 对照表的第 n 行。

## 1. 汇总

| 去向 | 条数 | 其中 ☆ 原先未登记 | 其中经拍板 |
|---|---:|---:|---:|
| P4（CLI alpha） | 16 | 15 | 3 |
| P5（GUI，3.0 beta） | 21 | 14 | 3 |
| P6（3.0 正式版之前） | 7 | 3 | 2 |
| 3.1 及以后 | 4 | 1 | 0 |
| 3.0 之后（P7、直播、其他 backlog） | 4 | 0 | 1 |
| 等素材再补录 | 6 | 2 | 0 |
| 需要你在本机手动操作 | 4 | 1 | 1 |
| 永久不做 | 8 | 2 | 0 |
| **合计（仍需跟踪）** | **70** | **38** | **10** |
| 已完成或已结案（第 4 节，移出跟踪） | 17 | — | — |

另有第 5 节列出的 **13 处过时说法**，已按确认结果处理（11 处修改，2 处按建议不改）。P5 的第 17 条（P5-17）由拍板 #2 从 P4-04 中拆出。

**2026-12-01 文档核对**（对照源码逐条核实 ADR、设计草案、Plan、约定文档）新增 15 条：P4-07～P4-16、P5-18～P5-21、P6-07，并更正 P4-01、P4-03 的描述；其中 P4-07、P4-09、P4-10 需要在 P4 开工前定，汇总为 STATUS 第 3 节的 W21，维护者已按建议拍板（结论见 ADR-006 文末"W21 的结论"）。核对中修改的文档见第 5.1 节。

【事实】整理前 STATUS 第 4 节有 30 行，核对后**没有一行已经完成**；以往已完成的推迟项都已在各阶段收尾时移出。原表格在第 96 行有一个空行，之后的 7 行渲染时已不属于表格，重写时一并修正。

## 2. 经维护者拍板的条目（2026-12-01，全部按建议）

| # | 条目 | 问题 | 结论 |
|---|---|---|---|
| 1 | **P4-03** 配置文件权限 0600、导出配置不含凭据（ledger 第 17 行） | 原定 P1，P1 只做了凭据库部分；0600 与"导出不含凭据"没有实现，ledger 仍写"待实现" | 改到 **P4**，随 `config` 命令一起做（导出就在这里）；ledger 第 17 行拆成"凭据（已覆盖，P1）"与"权限、导出（P4）" |
| 2 | **P4-04** Plan 9.3 / 10.3 中的 `completions`、`doctor --bundle`、panic hook | Plan 写在 P4 的 CLI 范围里，STATUS 第 6 节的 P4 草案没有列 | 写进 P4 清单草案：`completions` 与 panic hook 做；`doctor --bundle`（脱敏诊断包）**推迟到 P5**，和日志脱敏测试一起做 |
| 3 | **P4-05** 2.x 字幕 ASS 中的换行缺陷 | P1 报告 §5 写"是否修正留待 P3 讨论"，P3 没有讨论；`crates/media/src/subtitle.rs:185` 仍按 2.x 原样输出换行，ASS 解析器会把第二行当成新的一行 | **修正**，登记为有意差异 D23（换行写成 `\N`），在 P4 顺手做；黄金样例只登记受影响的那几个 |
| 4 | **P5-04** 命名规则库的存储与 `naming.import_v2` 的入口 | P3 报告 §7 写"P4 / P5"，STATUS 写 P5，口径不一 | 统一为 **P5**（规则库与编辑器一起做）；P4 的 `config` 命令不涉及规则库 |
| 5 | **P5-06** macOS / Linux 的性能基线 | R7 §3 写"P5 时在 CI runner 上补测"，ADR-009 之后 CI 不运行测试，前提不成立 | 改为"有实机时在本机测；没有就不做，3.0 发布清单中注明只有 Windows 的基线" |
| 6 | **P5-15** 首个 `v3.*` tag 前的验证（#555 修复、`cargo xtask pre-release` 首次完整运行） | STATUS 写"下一次推 tag（P5 或第一个 alpha）"；P4 是否发布 CLI alpha tag 没有定 | 在 P4 清单中定：**P4 不发 tag**（CLI alpha 只给内部试用），这一条留在 P5；如果 P4 要发，就挪到 P4 收尾 |
| 7 | **P6-02** SourceKey 标签的播放器与媒体服务器兼容性核对 | P3 清单 W8-1 承诺"本机用 mpv、VLC、PotPlayer 打开不报错，Jellyfin / Kodi 刮削不受影响"，P3 报告与草案 03 都没有记录结果 | 并入 P6 的验收（Plan 8.1 P6 本来就要求 Jellyfin / Kodi 能识别 NFO），播放器部分在 P5 有了 GUI 后顺手做 |
| 8 | **P6-05** ledger 第 19 行（#509 的 1600 任务长测）仍为"待实现" | ledger 规则 4：3.0 发布前不允许有"待实现"的行；而你已决定不跑长测（MAN-03） | 二选一：A. 3.0 发布前跑一次（`tools/perf-baseline/README.md`"3.x 一侧"）；B. 状态改为"部分覆盖（维护者决定不跑长测）"，规则 4 对它例外。**已选 A**，因为 P5 加了 WebView 后本来就要重测内存 |
| 9 | **POST-04** Web 端 Cookie 自动刷新 | STATUS 只写"backlog"，没有去向 | 明确为 **3.0 之后**；P5 实测时如果登录态过期很频繁，再提前 |
| 10 | **MAN-04** macOS / Linux 的真实文件系统与回收站测试 | ADR-009 把 `library-realfs` 从 CI 移到本机 `pre-release`，没有对应机器的平台不再覆盖；STATUS 没有登记这个缺口 | 登记为"需要你本机操作"；发布清单中注明"macOS / Linux 的卷离线、回收站只在有实机时验证" |

另有两项原先**没有登记在 STATUS 第 3 节的待定事项**（不是推迟项，不计入上表），已按建议记入 STATUS 第 3 节（W19、W20）：

| 事项 | 出处 | 结论 |
|---|---|---|
| CI 三平台作业是否改名（如 `check (…)`），需同步改分支保护 | ADR-009"待定事项" | 记入 STATUS 第 3 节，"由你安排"；不改也无妨 |
| 3.0 发布后 2.22.x 继续提供下载 N 个月（N 待定） | Plan 8.2"回滚策略" | 记入 STATUS 第 3 节，截止 3.0 正式版 |

## 3. 按去向分组

### 3.1 P4（CLI alpha）

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| P4-01 | 契约类型移到 domain：`RemoveReport`、`RevealOutcome` 与 `library_reveal` 的**参数** `RevealTarget`（apps 只能依赖 app 与 domain，D4）；`library_adopt` 返回的是 `OperationId`，`AdoptReport` 是 `operation.finished` 的载荷，是否纳入契约随 W21-b 定；App 公开签名中其余实现层类型（`BootstrapReport`、`bili23_store::Config`、`AppPaths`、`TaskPipeline` / `NewTask`、登录的 `AuthStatus` / `QrStart` / `SmsSent`、`TaskRejection`、`CreateOptions`，以及 `lib.rs` 重新导出的 api / platform 类型）逐个决定迁移或包装 | 仍有效；**描述已更正**（2026-12-01 文档核对） | STATUS §4；P3 报告 §4、§7；ADR-006"P3 落地的细节"；`crates/app/src/library_ops.rs:19,326,331`；`crates/app/src/lib.rs:50-55,236-252` | 原描述只列了三个返回类型 |
| P4-02 ☆ | 契约测试：同一用例在 App 与 CLI 两条路径上跑（Tauri 一路在 P5） | 仍有效 | ADR-006"验证方式"（P4/P5）；Plan 10.2"契约测试" | 写进 P4 清单的"JSON 契约"一项 |
| P4-03 ☆ | 非 Windows 平台上配置文件与数据文件（`config.toml`、`tasks.db`、`library.db` 等）权限收紧为 0600，由 `bili23-platform` 提供实现（平台相关的 `cfg` 只能在 platform，D6）；导出的配置不含任何凭据字段 | 已过期 → **改到 P4**（拍板 #1） | ledger 第 17 行 | 随 `config` 命令一起做；ledger 第 17 行已拆出这部分。【事实】`crates/platform`、`crates/store` 中没有设置文件权限的代码，也没有配置导出 |
| P4-04 ☆ | `bili23 completions`；panic hook 写本地崩溃报告 | 仍有效（拍板 #2） | Plan 9.3（子命令表）、10.3"可观测性" | 已写进 STATUS 第 6 节；`doctor --bundle` 拆到 P5-17 |
| P4-05 ☆ | 2.x 字幕 ASS 把含换行的内容原样写进 `Dialogue` 行 | 已过期 → **P4 修正**（拍板 #3） | P1 报告 §5；`crates/media/src/subtitle.rs:185` | 换行写成 `\N`，登记为有意差异 D23，黄金样例只登记受影响的条目 |
| P4-06 ☆ | P4 验收"三平台干净环境完成全流程"：ADR-009 之后测试只在本机运行，没有实机的平台验不了 | 仍有效（预登记） | Plan 8.1 P4 行；STATUS 第 6 节第 5 项；ADR-009"后果" | P4 收尾时按实际情况转入 MAN 组 |
| P4-07 ☆ | 退出码与非交互：`ErrorCategory::Lib` 整类映射为 9（`LIB_NOT_FOUND`、`LIB_ROOT_UNREACHABLE` 也返回"已存在"）；代码中没有任何地方产生 `LIB_DUPLICATE`、`DL_PARTIAL_FAILURE`（查重命中只让任务进入 `skipped`）；130 没有错误码来源；Plan 9.3 写"`--non-interactive` 时需要交互的地方都返回 4"，草案 03 §6.2 写"询问按跳过处理并退出 9" | **已定**（W21-a，2026-12-01），P4 实现 | `crates/domain/src/error.rs:190-209`；ADR-006 §6；Plan 9.3；草案 03 §6.2 | 2026-12-01 文档核对新增 |
| P4-08 ☆ | App 层缺少 ADR-006 §2 列出的用例：`config.get/set/reset/schema`、`system.doctor/version/check_update`（`doctor` 的组件核对要经 app 包装 `bili23_media::components`，CLI 不能直接依赖 media，D4）、`naming.variables/preview/validate`、`notice.pending/dismiss`（通知收件箱不存在，`lib.rs:225` 的注释却说可以取回） | 仍有效 | ADR-006 §2；`crates/app/src/`；`xtask/deps-rules.toml` D4 | 收件箱可以留到 P5，其余是 P4 命令的前提 |
| P4-09 ☆ | 契约格式：`schema_version` 现在只在事件封套上，ADR-006 写"每个 DTO 都带"；用 `schemars` 导出 DTO 的 JSON Schema 需要把它加入 domain 的 D1 白名单（`pure_data` 里没有）；媒体库的 `file_id` / `root_id` / `variant_id` 是裸 `i64`，与"对外 ID 都是带前缀的字符串"不符；`CoreError` 序列化为 `code, category, retryable, context, dev_message`，没有 Plan 9.3 写的 `message` 与原因链 | **已定**（W21-b，2026-12-01），P4 实现 | ADR-006 §1、§3、§6；`crates/domain/src/event.rs:143`、`library.rs:217-309`、`error.rs:213-226`；`xtask/deps-rules.toml:10` | |
| P4-10 ☆ | `task.create` 只接受**已展开**的 NodeId（未展开的报 `ARG_INVALID`），不接受选择表达式，也不会替调用方加载剩余页或展开；会话内重复的条目建任务时不去重，第二个会被另存为 `(1)` | **已定**（W21-c，2026-12-01），P4 实现 | 草案 01 §4.1、§6、§10；`crates/app/src/pipeline.rs:1201-1235` | `download --select` 直接受影响 |
| P4-11 ☆ | 查重策略只有枚举与判定函数：没有 `library.*` 配置键，`DedupPolicy::default()` 与 `interactive = true` 写死；`CreateOptions` 没有策略与非交互开关；`Overwrite` / `Replace` / `NewVariant` / `DownloadAnyway` 一律继续下载并由预留改名为 `(1)`，从不调用回收站，"覆盖 / 替换"的语义没有落地；草案的 `--on-exists skip\|redownload\|new-variant\|replace` 与 `DedupAction` 的代码对不上 | 仍有效 | 草案 03 §6.2、§11；`crates/app/src/pipeline.rs:580-606`；`crates/domain/src/library.rs:446-463` | P4 的 `download` 必须先补 |
| P4-12 ☆ | 日志栈没有落地：workspace 中没有 `tracing` 依赖，ADR-002 的日志目录没有写入方；CLI 约定"日志写 stderr"、日志脱敏（SESSDATA 等）的守护测试都要依赖它 | 仍有效 | ADR-003 §4；Plan 9.3、10.3 | 与 P4-04 的 panic hook 一起做；诊断包仍在 P5-17 |
| P4-13 ☆ | 数据目录没有跨进程锁：Plan 9.2 写"默认用数据目录锁确定唯一的引擎持有者"，代码里只有进程内的单写者；两个 CLI 进程同时运行（例如 `download` 与 `task list`）时，是否会各自启动调度器、各自做启动恢复，要在 P4 定 | 待确认 | Plan 9.2；`crates/store/src/sqlite.rs:3` | |
| P4-14 ☆ | 风控对下载队列的作用：HTTP 412 后的全局暂停（`risk_paused`）只拦解析的自动翻页，取流与下载不看它；`-509` 的 `RiskSignal::Throttled` 在 app 中被丢弃，没有降速；ADR-003 写"暂停该会话或队列"，ADR-006 写"所有会话" | 仍有效 | ADR-003 §3；ADR-006"P2 落地的细节"；`crates/app/src/lib.rs:220-230`；`crates/api/src/net/client.rs:373` | 批量下载时会碰到 |
| P4-15 ☆ | `cargo xtask pre-release` 跑 `bili23-cli` 的测试时不开 `--features dev`、不设严格变量，`apps/cli/src/dev.rs` 中的测试在任何地方都不会运行；P4 的 CLI 端到端如果放在 `bili23-cli`，缺数据时会被静默跳过；Plan 10.2 写的 `assert_cmd` 不在依赖中 | 仍有效 | `xtask/src/pre_release.rs:63-93`；Plan 10.2 | |
| P4-16 ☆ | 小修：文件基名的后缀预留写死为 `.danmaku.json`，没有接上 `bili23_naming::group::longest_suffix`（自定义长限定词与 ` (n)` 不在预算内）；误导的代码注释与用法说明——`crates/app/src/lib.rs:12-14`（"方法都是 async"）、`lib.rs:225`（通知收件箱）、`library_ops.rs:9`（"在第 B9 批接上"）、`crates/domain/src/event.rs:144`（seq"每个订阅内"，实际按流）、`xtask/src/main.rs` 的用法说明（漏了 `ffmpeg stage/notices/verify`、`artifacts-manifest --require`） | 仍有效 | 草案 02 §6；`crates/app/src/pipeline.rs:195`；各文件 | 本次只改文档，不改代码 |

### 3.2 P5（Tauri GUI，3.0 beta）

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| P5-01 | NSIS 卸载程序签名（`bundle.windows.signCommand`） | 仍有效 | STATUS §4；ADR-005"P0 实测与回填"；P0 报告 §4 | |
| P5-02 | "数据根目录与 Tauri path API 一致"的断言 | 仍有效 | STATUS §4；P1 清单第 8 项；P1 报告 §4 | |
| P5-03 | 登录的真实流程：短信（WebView 中完成极验）；扫码真实走查；扫码与短信接口字段的人工核对 | 仍有效；**可合并** | STATUS §4（短信）；P2 清单 Q12、第 4 项"风险"；P2 报告 §4（扫码 U5 ☆） | 短信已登记，扫码与字段核对未登记，合成一条 |
| P5-04 | 自定义命名规则的存储（`naming.bindings` 指向的规则库）与 `naming.import_v2` 的入口 | 仍有效；统一为 P5（拍板 #4） | STATUS §4；P3 报告 §3、§7 | 规则库与编辑器一起做；P4 的 `config` 命令不涉及规则库 |
| P5-05 | GUI 侧性能：解析列表渲染、冷启动、常驻内存，加上 WebView 后重测峰值内存 | 仍有效；**可合并** | STATUS §4（GUI 渲染）；R7 §3、§4；R7 §5.2；P3 清单 Q16③ ☆ | |
| P5-06 | macOS / Linux 的性能基线 | 前提被取代 → **已改写**（拍板 #5） | STATUS §4；R7 §3 | 有实机时在本机测；没有就不做，3.0 发布清单注明只有 Windows 的基线 |
| P5-07 ☆ | 解析会话按总内存预算触发休眠 | 仍有效 | 草案 01 §9；P2 清单 W6 | 与 STATUS 第 3 节 W10 一起在 P5 实测后定 |
| P5-08 ☆ | 账号侧列表 P11～P13（本人的收藏夹、订阅合集、追番）的 app 用例与命名 | 仍有效 | P2 清单第 6 项；R5 §9 第 2 项 | api 层已实现 |
| P5-09 ☆ | `cache.db`：有缩略图索引或界面状态缓存的需求时再建 | 仍有效 | P3 清单 Q14 | |
| P5-10 ☆ | ADR-002 的 P5 验收：Tauri 平台配置项、WebView2 `EBWebView` 的实际位置、与 2.22 并存安装、"检测到已安装的 2.22"的提示 | 仍有效；**前提部分被取代** | ADR-002"验证方式（P5 验收）"、第 3 节 | 原文写"只能在干净的虚拟机或 CI runner 上验证"，CI 不再跑测试，只剩本机虚拟机 |
| P5-11 ☆ | macOS entitlements 最小化（原则上不再需要 `allow-unsigned-executable-memory`、`disable-library-validation`）实测 | 仍有效 | ADR-005 §2 签名表 | |
| P5-12 ☆ | `.gitignore` 补 `apps/gui/**/dist/` | 仍有效 | 审计 D.4 | 前端构建产物 |
| P5-13 ☆ | Plan 6.2 排在 P5 的验证：#508 Win11 云母效果、#471 VoiceOver 冒烟、macOS 全屏标题栏 | 仍有效 | Plan 6.2；ledger 第 3 行 | 进 U2 spike 与发布前人工走查清单 |
| P5-14 ☆ | ledger 中留给 P5 的收尾：第 4 行界面性能预算复测、第 12 行"并行合并"的设置页说明、第 2 行 2.22 译文用语表作为 i18n 参考词表 | 仍有效 | ledger 第 2、4、12 行 | |
| P5-15 | 首个 `v3.*` tag 前：验证 #555 的修复（macOS 两种架构、Linux AppImage 的 FFmpeg 核对）；`cargo xtask pre-release` 第一次完整运行 | 仍有效 | STATUS §4（#555）；P3 报告 §2.5、§4；审计 F 节"验证"☆ | 拍板 #6：P4 不发 tag，留在 P5；推 tag 前先在本机跑 `pre-release` |
| P5-16 ☆ | 前端测试（Vitest、Playwright 视觉回归、tauri-driver）原计划在 CI 中运行，前端 lint 与类型检查"每次提交跑" | **前提被取代** | Plan 10.2、10.4；R4 第 206 行；ADR-008"测试" | 按 ADR-009：前端 lint 与类型检查可以进 CI（静态），组件测试与端到端在本机运行并纳入 `pre-release` |
| P5-17 ☆ | `bili23 doctor --bundle` 导出脱敏诊断包，连同日志脱敏（SESSDATA、bili_jct、token、w_rid）的守护测试 | 仍有效（拍板 #2 从 P4-04 拆出） | Plan 10.3"可观测性" | |
| P5-18 ☆ | 解析列表的库内状态与任务状态：节点没有 `library_state` / `task_state` 字段，没有订阅 `library.item_changed` 去发 `NodesUpdated`；目前只有选择表达式 `not-in-library` 会查库 | 仍有效 | 草案 01 §3、§10；草案 03 §6.3、§10；`crates/domain/src/session.rs:109-121` | P4 的 `parse --json` 若要输出库内状态，需提前到 P4 |
| P5-19 ☆ | `task.queue_drained` 的事件类别：ADR-006 写"通知"，代码是 `EventClass::State` | 仍有效 | ADR-006 §4；`crates/domain/src/event.rs:106` | 与 W10（进度事件频率）一起定 |
| P5-20 ☆ | 解析会话中设计了、P2/P3 没有实现的部分：默认勾选策略（2.x 的 `auto_select_mode`，现在是"有目标取目标，否则全选"）；平铺投影中的分组标题项（现在只有条目）；`parse.background_resolve` 只有配置键、没有功能；`SourceStateChanged` 的"重定向""等待 wbi 密钥"子状态；休眠清扫 `sweep_dormant` 与启动恢复 `restore_sessions` 要由宿主主动调用 | 仍有效 | 草案 01 §4.1、§6、§7、§9、§10；`crates/app/src/session.rs:407-411`、`parse_ops.rs:496,796,948` | GUI 宿主负责定时清扫与启动恢复 |
| P5-21 ☆ | GUI 的名称：`tauri.conf.json` 的 `productName` 与窗口标题是"Bili23 Downloader Next"，ADR-002 要求界面显示名为"Bili23 Downloader"；Linux 包名 `bili23`、desktop 文件与 WM_CLASS 用 `com.scottsloan.bili23.next` 没有配置覆盖，要实际构建核实 | 仍有效 | ADR-002 §1；`apps/gui/src-tauri/tauri.conf.json`；`tauri.release-linux.conf.json` | P0 空壳的遗留 |

### 3.3 P6（媒体库 L2，3.0 正式版之前）

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| P6-01 | 媒体库 L2：文件监听、后台定期检查、盘符变化时提示更新根目录、接管文件的变体由 ffprobe 补全 | 仍有效；**可合并** | STATUS §4；草案 03 v0.3 修订第 2、4、5 条；P3 清单 Q13 | 与 Plan 6.2 的"PR #492 媒体信息（ffprobe）""#498 一键刷新元数据"同属 P6 范围，合成一条 |
| P6-02 ☆ | SourceKey 标签的播放器（mpv、VLC、PotPlayer）与媒体服务器（Jellyfin、Kodi）兼容性核对 | 已过期 → **并入 P6 验收**（拍板 #7） | P3 清单 3.1 节 W8-1 | 媒体服务器部分随 Plan 8.1 P6 的"Jellyfin / Kodi 识别 NFO"验收；播放器部分在 P5 有了 GUI 后顺手做 |
| P6-03 | `must_use_candidate` 是否收紧 | 仍有效 | STATUS §4；P1 报告 §3.1 | 3.0 发布前复审 |
| P6-04 | 过程文档（STATUS、`docs/phases/`、`docs/research/`、`docs/design/`、Plan、porting-ledger，以及本文）停止跟踪，同步改 CLAUDE.md | 仍有效 | STATUS §4；审计 F 节 | 本文也属于过程文档 |
| P6-05 | ledger 第 19 行（#509 的 1600 任务经代理 2 小时）仍为"待实现"，与 ledger 规则 4 冲突 | 仍有效 | ledger 第 19 行、"登记规则"第 4 条 | 拍板 #8 选 A：3.0 发布前跑一次长测（MAN-03），通过后改为"已覆盖" |
| P6-06 ☆ | 小重构：`crates/api/src/parse/{bangumi,cheese,lesson}.rs` 之间 8 处、`playurl/{mod,urls}.rs` 3 处重复 | 仍有效（可选） | 审计 B.3 | "P4 之后可选"，不阻塞 3.0 |
| P6-07 ☆ | 媒体库 L1 未完成的细节：`MediaGroup` 只登记番剧季（合集、投稿、课程组在 L2 补全）；课堂的 `tvshow.nfo` 以无组登记、后续条目不关联，可能与"共享文件只在最后一个关联者删除时才删除"冲突（待确认）；合并失败后"保留原始文件、放弃合并"没有找到用户入口（待确认） | 仍有效 | 草案 03 §1、§2、§7、§8；`crates/app/src/pipeline.rs:245-260,1089-1104` | |

### 3.4 3.1 及以后

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| L31-01 | 媒体库 L3：TMDB 刮削 | 仍有效 | STATUS §4；Plan P0-5、7.6 | 接入方式见 STATUS 第 3 节 W14 |
| L31-02 | backlog：动态 / 专栏 / 文集（#266 / #300）、收藏夹展开合集（#501）、多音轨（#419） | 仍有效 | STATUS §4；Plan 6.2 | #266 的对外说明见 W12 |
| L31-03 | 空间、收藏夹、历史、稍后再看的筛选与排序参数，以及依赖它的 `parse.replace_source` | 仍有效；**可合并** | STATUS §4（两行）；Plan 6.2（TODO.md）；P2 报告 §3；ADR-006"P2 落地的细节" | STATUS 中两行合成一行 |
| L31-04 ☆ | MP4 的 avif 封面会失败（随包 FFmpeg 没有 AV1 软件解码器；2.x 也一样），需要时评估 libdav1d | 仍有效（已知限制） | `docs/ffmpeg-components.md` 第 31 行；E5 实施笔记第 8、9 节 | MKV 附件不受影响 |

### 3.5 3.0 之后

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| POST-01 | 直播录制；需要 HLS-TS 时在组件清单中加 `mpegts`、`aac_adtstoasc` | 仍有效 | STATUS §4；补充 8；R3；ADR-005 §3 注 | 下载引擎的 Source 抽象已预留 |
| POST-02 | P7：daemon、Docker（#487）、MCP、订阅（#495） | 仍有效 | STATUS §4；Plan P0-4 | |
| POST-03 | 多账号切换 | 仍有效 | STATUS §4；P2 清单 Q2 | 存储已按 uid 区分 |
| POST-04 | Web 端 Cookie 自动刷新 | 仍有效；**3.0 之后**（拍板 #9） | STATUS §4；P2 清单 Q12 | P5 实测中登录态过期很频繁时再提前 |

### 3.6 等素材再补录

> 【事实】ADR-009 之后，接口录制与黄金样例只在主检出目录中，补录只能在主检出目录进行，worktree 会话做不了；新测试开头要写 `require_fixtures!`。

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| FX-01 | 课堂取流的成功样例（需要一门不带 DRM 的课堂） | 仍有效；**可合并** | STATUS §4；P0 报告 §4；P2 报告 §4 | 与 FX-02 是同一次"找课程"，可合成一条 |
| FX-02 | 会员购课程的解析与取流（需要已购或免费的课程），并借此核实 P06 / S05 是否属于 Web 端 | 仍有效；**可合并** | STATUS §4；P2 清单 F6 | |
| FX-03 | 超过 30 条的系列（第 2 页）、收藏夹第 2 页、超过 100 首的公开歌单 | 仍有效 | STATUS §4；P2 报告 §4；ledger D11 | 逻辑已有模拟传输层测试 |
| FX-04 | 附加内容的标签接口 D05 的录制 | 仍有效（需你同意联网） | STATUS §4；P3 报告 §4、§7 | |
| FX-05 ☆ | S02 的 `fnval` 与 v2 路径（R5 中"待核实"），需要抓包 | 仍有效（可选） | P2 报告 §4（U3） | 取值沿用 2.x |
| FX-06 ☆ | #486 的真实回放用例 | 仍有效（等 E4） | P3 清单 U7；STATUS 第 5 节 E4 | 拿到 BV 号与日志后补 |

### 3.7 需要你在本机手动操作

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| MAN-01 | Linux 上 Secret Service 的真实往返测试：`cargo nextest run -p bili23-platform --run-ignored all` | 仍有效；措辞已改 | STATUS §4；P1 报告 §4 | 原因写的是"CI runner 没有 Secret Service"；现在 CI 本来就不跑测试，改为"只能在有桌面会话的 Linux 本机运行" |
| MAN-02 | macOS / Linux 的系统代理实测（`bili23 dev net-probe` 对比 Python `getproxies()`） | 仍有效 | STATUS §4；P2 报告 §2.5（U2） | |
| MAN-03 | 3.x 的 1600+ 任务经代理连续 2 小时、该场景的峰值内存不高于 457.6 MB | P3 时你决定不跑；拍板 #8 改为 **3.0 发布前跑一次** | STATUS §4；P3 报告 §2.4、§4；R7 §5.2 | 按 `tools/perf-baseline/README.md`"3.x 一侧"，先 `--dry-run`；P5 有了 GUI 后跑更合适；工具只在主检出目录中 |
| MAN-04 ☆ | macOS / Linux 的真实文件系统与回收站（原 `library-realfs` 三平台 CI）、移动盘拔出的真机核对 | 新缺口（ADR-009 后果），已登记（拍板 #10） | ADR-009"后果"；P3 清单 U6 | 有实机时运行 `cargo xtask pre-release`；发布清单注明"macOS / Linux 的卷离线、回收站只在有实机时验证" |

### 3.8 永久不做

| 编号 | 事项 | 出处 |
|---|---|---|
| NO-01 | TV 端接口 / TV 源（#462）——合规红线 R1 | ADR-000；STATUS §4；Plan 6.3 |
| NO-02 | SOCKS5 代理（只支持 HTTP 代理） | ADR-003；STATUS §4 |
| NO-03 ☆ | PAC 脚本（"跟随系统"识别不到时提示改用手动 HTTP 代理） | ADR-003"待定事项"；P2 报告 §2.5 |
| NO-04 | 自动更新（只检查更新并给出下载链接） | ADR-005；STATUS §4 |
| NO-05 | CI 定时任务（夜间冒烟）、在 `main` 上放转发工作流 | ADR-007；STATUS §4 |
| NO-06 | Win7、Windows arm64、Flatpak | ADR-005；STATUS §4 |
| NO-07 | 迁移 2.x 的配置、任务库、下载记录（改为"接管已有文件"） | ADR-002；草案 03；STATUS §4 |
| NO-08 ☆ | 改写 Git 历史以清理 2.x 的大文件 | 审计 E 节 P2-1（违反"2.x 只读"） |

## 4. 已完成或已结案（移出跟踪）

| 编号 | 事项 | 原去向 | 结果 | 证据 |
|---|---|---|---|---|
| DONE-01 | 风控纯函数（buvid_fp、bili_ticket、ExClimbWuzhi） | P1 → P2 | 已完成 | PR #523；`crates/api/tests/risk_golden.rs` |
| DONE-02 | 弹幕 ASS | P1 → P3 | 已完成 | PR #553；`crates/media/src/danmaku_ass.rs` |
| DONE-03 | 互动视频的增量探查 | P2 → P3 | 已完成 | PR #542（`BV1fY4y197js`） |
| DONE-04 | app 层的 `media.stream_options` | P2 → P3 | 已完成 | PR #542；ADR-006"P3 落地的细节" |
| DONE-05 | parser 中的 2.x 缺陷 10 条 | P2 → P3 | 已完成 | PR #553；ledger D14～D21 |
| DONE-06 | Dolby Vision 产物样例 | P0 → P3 | 已完成 | P3 B10 的联网验收（产物快照随 PR #556 入库）；`fixtures/products/dv_{mkv,mp4}.json`；ledger 第 9 行 |
| DONE-07 | 2.22 的 1600 任务长测与下载吞吐基线 | P0 → P3 前 | 已完成（长测不满 2 小时，你决定不重跑） | R7 §2.5、§2.6 |
| DONE-08 | 安装包与便携版随附 FFmpeg | P0 → P3 前（E5） | 已完成 | PR #545、#551、#555；ADR-005"P3 落地的细节" |
| DONE-09 | core 解析 1282 集的性能对照 | P2（收尾漏掉） | 已完成 | R7 §5.1；`crates/app/tests/perf.rs` |
| DONE-10 | FFmpeg 产物比对进入 CI | P1 → E5 之后 | 已完成（#541），**之后被 ADR-009 取代**，改为发布前本机 `pre-release` | P3 报告 §2.5；ADR-009 |
| DONE-11 | 合规门禁 A2 的摘要表（W16） | P1 前 | 已完成 | PR #520 |
| DONE-12 | `ffmpeg-products` 跑稳两周后提议设为必需检查 | P3 清单 Q9 | **被取代**（ADR-009 已删除该作业） | ADR-009 |
| DONE-13 | 真实产物比对的 2.22 一侧（约 10 条） | P3 清单 Q17、U3 | 结案：你确认不再单独比对，`cargo xtask probe-diff` 保留 | P3 报告 §2.2 |
| DONE-14 | 吞吐与 2.22 交替测量 | P3 清单 U4 | 结案：你确认以 R7 §2.6 为对照 | P3 报告 §4；R7 §5.2 |
| DONE-15 | `download.max_concurrent_tasks` 默认值（实测后给建议） | P3 清单 Q6 | 结案：保持 1 | P3 报告 §4 |
| DONE-16 | FFmpeg 组件需求清单、锁定文件（E5 的后续事项） | E5 | 已完成 | `docs/ffmpeg-components.md`；`tools/ffmpeg.lock.toml` |
| DONE-17 | ledger 第 1、16、17 行（凭据部分）已实现，状态仍写"待实现" | P0 / P1 | 已完成，只需改状态 | 第 1 行：`crates/naming/src/validate.rs`（时间变量缺少 `date` 时校验失败）；第 16 行：`.github/workflows/release.yml` 的"提交公证（不等待）""轮询公证结果"（PR #510）；第 17 行：`crates/platform/src/secret.rs` 的 `keyring_store_roundtrip`、`dpapi_file_roundtrip`（PR #517）。第 17 行的权限与导出部分拆到 P4-03 |

## 5. 已同步修改的过时说法（2026-12-01）

第 1～11 项已修改，第 12、13 项按建议不改。

| # | 位置 | 原来的说法 | 处理 |
|---|---|---|---|
| 1 | STATUS §4 第 88 行 | "CI runner 没有 Secret Service，测试标为 `#[ignore]`" | "测试标为 `#[ignore]`，只能在有桌面会话的 Linux 本机运行"（MAN-01） |
| 2 | STATUS §4 第 98 行 | "下一次推 `v3.*` tag（P5 或第一个 alpha）时验证" | 改为 P5（P4 不发 tag），补上"推 tag 前先在本机跑 `cargo xtask pre-release`"（P5-15） |
| 3 | STATUS §4 表格 | 第 96 行空行把表格截断；第 103 行后缺空行 | 整节按本文第 3 节重写，问题随之消失 |
| 4 | R7 §3 第 119 行 | "P5 时在 CI runner 上补测" | 改为"有实机时在本机补测，没有就不做（ADR-009：CI 不运行测试）" |
| 5 | 草案 03 §13 第 4 项 | "三平台真实回收站在 `library-realfs` job 中验证（2026-11-30 起在发布流程 release.yml 的构建之前运行）" | "……原在 CI 三平台验证；ADR-009 起改为发布前本机 `cargo xtask pre-release`，只覆盖本机平台" |
| 6 | ADR-002"验证方式"第 114 行 | "只能在干净的虚拟机或 CI runner 上验证" | 不改原文，在该节末尾追加注记"CI 不再运行测试（ADR-009），只能在本机虚拟机中验证" |
| 7 | ADR-006"P2 落地的细节"表第 171、172 行 | `parse.explore_interactive`、`media.stream_options`"推迟到 P3" | 不改原表，在表下追加注记"两者已在 P3 实现，见下文'P3 落地的细节'" |
| 8 | 草案 01 文件头第 16 行、§10 第 278 行 | `parse.explore_interactive`"推迟到 P3" | 改为"P3 已实现（PR #542）"；`parse.replace_source` 保持推迟 |
| 9 | ledger 第 1、16、17 行 | "待实现" | 按 DONE-17 改为"已覆盖"并附测试位置；第 17 行拆出 P4-03 |
| 10 | ledger 第 19 行 | "1600 任务经代理 2 小时留在 P3，待下载引擎就绪" | 改为"P3 时维护者决定不跑；3.0 发布前在本机跑一次（拍板 #8）"，阶段改为 P3 / 3.0 前 |
| 11 | Plan 10.3"性能"、10.4 | "CI 中对比 P0 基线，劣化即告警"；"每次提交跑 `nextest`……前端跑组件测试" | 不改原文，两处各加一条注记"已由 ADR-009 取代：CI 只做静态检查" |
| 12 | ADR-008"测试"一行 | 没有说明在哪里运行 | 不改。P5 定前端栈时一并写明"本机运行，纳入 `pre-release`"（P5-16） |
| 13 | P3 报告 §3 第 88 行 | "覆盖率门槛与产物比对此后在推 `v3.*` tag 时才执行" | 不改（阶段报告是历史记录）；本文 DONE-10、DONE-12 已注明被取代 |

### 5.1 文档核对中修改的文档（2026-12-01，v1.1）

对照 P3 结束时的源码核对 ADR、设计草案、Plan 与约定文档后：

| 文档 | 处理 |
|---|---|
| ADR-001～007 | 文末追加"文档核对注记"，不改原文结论；ADR README 补上"部分取代 / 追加注记"的规则 |
| 草案 01、03 | 正文中与实现不一致的段落标注"【实现差异】"，文末新增"与 P3 实现的差异"一节 |
| 草案 02 | 就地更正：`tz` 默认值、FirstOf → 可选目录层、240 个 UTF-16 单元、冲突改名不看 SourceKey、`??` 可连写与转义、`naming.bindings` 与后缀预留的实现状态 |
| Plan | 正文标注"见附录 B-n"，新增附录 B（12 条） |
| porting-ledger | 第 8 行改为实际的测试函数与运行位置；第 17 行的期望行为改为"凭据库不可用时明确报错"，0600 的实现位置改为 platform |
| CLAUDE.md、STATUS 第 7 节、`fixtures/README.md`、CONTRIBUTING、PR 模板 | 阶段收尾的全量测试改为在主检出目录运行 `cargo xtask pre-release --skip-realfs`（只设 `BILI23_REQUIRE_FIXTURES=1` 不够）；本地静态检查补齐 CI 的全部项目；CLAUDE.md 开头与文档地图更新 |
| `docs/ffmpeg-components.md`、`docs/research/README.md` | 同步约定第 2 条改为本机 `pre-release`；R7 与有意差异的说明更新 |

代码与代码注释没有改动；误导的注释登记为 P4-16。

## 6. 关联但不计入本表

- STATUS 第 3 节的 W10、W11、W12、W14、W17、W19、W20 是**待决定**的事项，不是推迟项，留在第 3 节；W21（P4-07、P4-09、P4-10）已于 2026-12-01 拍板，结论在 ADR-006 文末；其中 W10（进度事件频率、`config.schema`）与 P5-07 一起在 P5 实测后定。
- STATUS 第 5 节的 E1～E4 是 2.x 一侧的外部待办；E4 与 FX-06 相关。
- Plan 第 4 节"现状调研清单"中有几项仍写"待做"（附加内容、媒体库与刮削等），实际已在 P1～P3 完成；Plan v0.6.1 是规划定稿，不逐项回填。
