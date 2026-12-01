# P4 阶段报告：CLI alpha

| 项 | 内容 |
|---|---|
| 阶段 | P4 CLI alpha |
| 会话 | [P4：CLI alpha（Bili23 3.x）](claude://claude.ai/epitaxy/local_750ee273-a0b0-485a-9e9a-ca6518635bfc) |
| 起止 | 2026-12-01 ～ 2026-12-01 |
| 执行清单 | [P4-checklist.md](P4-checklist.md)（2026-12-01 确认：Q1～Q15 全部按建议）；联网的三项（干净环境全流程、真实接口冒烟、检查更新一次）经你同意后执行 |
| 结论 | **P4 完成**。Plan 8.1 P4 的验收：端到端全绿；本机 Windows 的干净环境完成"登录 → 解析 → 下载 → 合并 → 入库"；契约快照稳定；退出码逐项测试通过。macOS / Linux 没有实机，转入推迟事项 MAN-05（P4-06）。全量测试 `cargo xtask pre-release --skip-realfs` 在阶段收尾全部通过，没有测试因缺数据或缺 FFmpeg 被跳过（第 2 节） |
| 分支 | 本地分支 `feat/p4-cli-alpha`，全阶段一个 PR |

## 1. 完成了什么

| 轮 | 清单项 | 本地提交 | 结果 |
|---|---|---|---|
| — | 开工 | `dffcc0a9` | 执行清单定稿，STATUS 改为进行中 |
| 第 1 轮 | 第 1 项 | `de379ba1` | 契约类型移到 domain（媒体库、登录、任务、`StreamSelection`），DTO 派生 `JsonSchema`（`schemars` 加入 D1 白名单）；退出码按 W21-a；`task.create` 同批按 SourceKey 去重（`CreateReport`）；配置 `[library.dedup]`、`CreateOptions.dedup / non_interactive`；覆盖 / 替换经回收站退役旧变体（`Library::retire_variants`，失败只警告、不降级） |
| 第 1 轮 | 第 2 项 | `de379ba1` | 引擎持有者锁 `engine.lock`（`File::try_lock`）与新错误码 `IO_ENGINE_BUSY`；任务服务分"只管理 / 运行"，查询不取锁；调度器 `set_held`；412 停止派发新取流；`-509` 的 60 秒降速窗口（`ApiClient::slow_down`） |
| 第 1 轮 | 第 3 项 | `6fddd0eb` | `config.get / set / reset / schema / export`；`system.version / doctor / check_update`（verhub，独立客户端、不带 Cookie）；非 Windows 平台权限 0600 / 0700（`bili23_platform::perm`）；导出配置不含凭据，代理地址不允许内嵌用户名密码；App 公开签名只用契约类型 |
| 第 2、3 轮 | 第 4、5、6 项 | `1d5b88c6` | `bili23-cli` 拆为库 + 可执行文件；正式命令 `login / logout / parse / download / task / config / library / doctor / version / completions` 与全局参数；`selection.prepare` 用例；`task run`；查重问题在终端中按情形分组询问；`tracing` 日志（按天滚动，保留 14 天，写出前脱敏）与崩溃报告；Ctrl-C 一次落盘退出 130、两次立即退出 |
| 第 3 轮 | 第 6、7 项 | `39210db7` | `dev download` 改为调用正式编排（Q13）；字幕 ASS 换行写成 `\N`（D23）；后缀预留接上 `longest_suffix`；`pre-release` 跑 CLI 测试时开 `dev` 并设严格变量；修正误导的注释与 xtask 用法 |
| 第 4 轮 | 第 8 项 | `628f236c`、`ba1769d4`、`0aa7b109` | CLI 端到端（进程内：回放 + 假 CDN + FFmpeg）、黑盒测试、契约快照；全量测试中发现的两处问题与干净环境验收中发现的 P3 遗留缺陷（第 5 节） |
| 第 4 轮 | 第 9 项 | 本 PR | 本报告、STATUS、推迟事项总表 v1.2、ADR-006"P4 落地的细节"、草案 01 / 03、Plan 附录 B、porting-ledger（D23、第 17 行）、CLAUDE.md |
| 你验收期间 | — | `9b15e639`、`47095689`、`b2035d50`、`cb5614fe` | CLI 使用说明 `docs/cli.md`；用户可见文案审查（P0/P1/P2）；`exit_codes` 偶发失败的修正（第 5 节 F6）；release 体积优先（F7） |

## 2. 验收结果（Plan 8.1 P4 行）

| 验收项 | 怎么验 | 结果 |
|---|---|---|
| 端到端全绿 | `apps/cli/tests/e2e.rs`（3 个场景）、`apps/cli/tests/bin.rs`（4 个）、CLI 单元测试；`cargo xtask pre-release` 中以 `--features dev` 与严格变量运行 | ✅ 12 个全部通过 |
| 干净环境"登录 → 解析 → 下载 → 合并 → 入库" | 本机 Windows：全新数据目录、release 版 `bili23.exe` 与随包 FFmpeg 9.0.1 放在同一目录（与 CLI 压缩包的布局相同）；见 2.1 | ✅ 本机通过；macOS / Linux → MAN-05 |
| 契约快照稳定 | domain：错误码 / 事件 / 码表 6 个快照 + 39 个 DTO 的 JSON Schema（`dto_schemas`）；CLI：帮助文本、`download --json` 的结果；单独运行与全量运行（`serde_json` 的 `preserve_order` 经 feature 统一打开）结果相同 | ✅ |
| 退出码逐项测试 | 见 2.2 | ✅ 0、1、2、3、4、5、6、7、8、9、130 都有自动化用例 |
| App 与 CLI 两条路径一致（P4-02） | `download_dedup_and_contracts`：`library.lookup`、`task.get`、`config.get` 经 App 直接调用与经 CLI `--json` 的结果逐字段相同 | ✅（Tauri 一路在 P5） |
| 全量测试 | 第 4 轮收尾在主检出目录运行 `cargo xtask pre-release --skip-realfs`，见 2.3 | ✅ |

### 2.1 干净环境全流程（本机 Windows，2026-12-01）

1. `bili23 doctor --offline`：FFmpeg 解析为随包（`bundled`，9.0.1），组件需求清单核对通过，各目录、凭据库、数据目录占用正常。
2. `bili23 version --check`：verhub 正常应答（"已是最新版本"）。
3. `bili23 login qr`：终端显示二维码，你用测试账号（大会员）扫码确认，凭据写入系统凭据库。
4. `bili23 download`：一个公开稿件（`BV1GJ411x7h7`）与一个番剧免费集（`ep289986`），`--quality 720P`，两项都完成；ffprobe 确认产物为 H.264 + AAC 的 MP4；`bili23 library lookup` 两项均为 `complete`。
5. 再下载同样两项（`--non-interactive`）：两项都"已跳过：库中已有相同的版本"，**退出码 9**。
6. `bili23 doctor`（联网）：12 项全部正常。日志文件中没有任何凭据原文；`bili23 logout` 清除凭据。

第 4 步发现番剧的文件名不对（第 5 节 F3），修正后删除该条记录重下一次，产物为 `犬夜叉/第1话 穿越时空的少女与被封印的少年.mp4`。

### 2.2 退出码

| 退出码 | 用例 |
|---|---|
| 0 | 下载、合并、入库；`--on-exists download_anyway / overwrite`；`task run` 续传 |
| 1 | 数据目录被另一个实例占用（`IO_ENGINE_BUSY`）；`LIB_NOT_FOUND`（W21-a：不再是 9）；`CFG_INVALID` |
| 2 | clap 用法错误；选择表达式无效（`ARG_BAD_SELECTION`）；`--quality` 无效；`task get` 的 ID 无效 |
| 3 | 解析时连接失败（`NET_CONNECT`） |
| 4 | `--non-interactive` 时扫码登录（`AUTH_REQUIRED`） |
| 5 | 解析时 HTTP 412；取流时 HTTP 412（唯一的任务失败，调度器暂停派发） |
| 6 | 多P稿件选两集、一集的 CDN 全部失败 |
| 7 | 唯一的任务合并失败（下载到的不是媒体文件，`MEDIA_FFMPEG_FAILED`） |
| 8 | 解析时 `-10403`（`RES_REGION_LOCKED`） |
| 9 | 库中已有、非交互、没有 `--on-exists` |
| 130 | 下载中途触发中断令牌；任务落盘为排队，之后 `task run` 完成。二进制层的 Ctrl-C 在 Windows 上无法从测试中发送，在干净环境中手动确认过 |

### 2.3 全量测试（`cargo xtask pre-release --skip-realfs`）

在主检出目录、提交 `0aa7b109` 上运行（随包 FFmpeg 9.0.1；`BILI23_FFMPEG_DIR`、`BILI23_REQUIRE_FFMPEG=1`、`BILI23_REQUIRE_FIXTURES=1`）：

| 步骤 | 结果 |
|---|---|
| 随包 FFmpeg 下载、SHA-256 与组件需求清单核对 | ✅ |
| 全量测试（不含 CLI、GUI） | 456 个全部通过；另有 7 个 `#[ignore]` 的手动测试按设计不运行（第 4 节第 6 条）；没有任何测试因缺本地数据或缺 FFmpeg 被跳过 |
| 覆盖率门槛 | domain 99.65%、naming 99.45%、api 98.20%、media 97.53%、download 91.34%、library 89.25%（门槛 80%）；只统计的：app 82.27%、store 92.96%、platform 87.90%、testkit 96.53% |
| CLI 的测试（`--features dev`，严格变量） | 12 个全部通过 |
| GUI 的测试 | P5 之前没有测试 |
| 媒体库真实文件系统 | `--skip-realfs` 跳过（会把文件移入本机回收站；P4 没有改动媒体库的文件系统部分） |

最后一行输出为"pre-release：全部通过（只覆盖本机平台）"。第一次运行（提交 `628f236c`）暴露了第 5 节的 F1 与 F4，修正后重跑通过。

### 2.4 真实接口冒烟（`cargo xtask smoke --live`）

2026-12-01 本机运行（2.22 对照副本由 `golden_export prepare-oracle` 重新解包，2.x 仓库前后无变化；输出在 `.cache/smoke-1796101979/`，不进仓库）。工具报告"一致 18 / 92"，逐条核对如下：

| 类别 | 条数 | 说明 |
|---|---:|---|
| 一致 | 18 | |
| 有意差异（P3 已登记） | 5 | `cheese.{anon,normal,vip}`：课堂条目地址 `/cheese/play/ep{id}`（D14）；`favlist.normal`：收藏夹投稿的 aid 与 `ep_id`（D19）；`history.normal`：历史记录投稿的 aid（D20）。差分工具不读有意差异的登记，所以算作"不一致" |
| 风控 | 1 | `space.anon`：3.x 请求空间投稿列表（P21）时收到 HTTP 412；2.22 几分钟前同一请求成功。P2 的冒烟中也出现过同样的首轮 412，重跑后一致 |
| 没有比对 | 68 | 3.x 的 anon 一侧遇到 412 后按账号保护规则（R5 §8.2）停止请求剩余链接，其中会员购课程两条（normal、vip）两边都报业务码 81100009，是已登记的待补录项（推迟事项"等素材再补录"） |

结论：已比对的 24 条中，除风控 1 条外全部与 2.22 一致或属于已登记的有意差异；P4 没有改动 parser。你确认：未登录访问个人空间被风控属于正常现象（浏览器无痕模式下同样常见），只要登录后能正常访问即可，anon 一侧不再重跑；normal / vip 两种身份的结果都已比对（见上表）。

## 3. 偏离计划的地方

| # | 清单中的说法 | 实际 | 原因 |
|---|---|---|---|
| 1 | 批量退出码"有失败的任务为 6"（W21-a） | 全部任务都失败、且各自错误的退出码相同时，用那个退出码；否则仍为 6 | 只有一个任务时，"部分失败"不成立，用错误本身的退出码（合并失败 7、风控 5、资源 8）更有用，也让 7 能经下载得到。**已定**（W22，2026-12-01 你确认按实现） |
| 2 | Q11：verhub 端点登记进接口目录 | 不进接口目录，地址只在 `crates/api/src/update.rs` | 接口目录与 `check-endpoints` 只针对 B 站接口（ADR-000 执行方式 1）；verhub 是第三方服务 |
| 3 | 第 6 项 `download` 的 `--container` | 没有做；用 `bili23 config set postprocess.container mkv` | `CreateOptions` 没有后处理选项，为一个参数改 DTO 不划算；`dev download --container` 仍写进临时配置 |
| 4 | `dev download` 的 `--report-secs`、`--streams` 的取值 | 去掉 `--report-secs`（长测用 `--jsonl` 统计）；`--streams` 改为与正式命令相同的 `av / video-only / audio-only / none` | Q13：与正式命令共用编排 |
| 5 | 媒体库长操作的用例签名 | `library_check / verify_full / find_moved / adopt` 改为返回 `Result<OperationId, CoreError>` | 要先取引擎持有者锁，可能失败（`IO_ENGINE_BUSY`） |
| 6 | `check-endpoints` | 不扫描 `apps/*/tests/` | CLI 端到端以链接为回放输入，与各 crate 的单元测试一样不发真实请求 |
| 7 | 第 8 项"7（指定不存在的 FFmpeg 目录）" | 改为"下载到的不是媒体文件，FFmpeg 报错" | `BILI23_FFMPEG_DIR` 优先于配置（ADR-005 §3），`pre-release` 中设置了它，"不存在的目录"测不到 |
| 8 | 新增的用例 | `selection.prepare`、`task.run` 不在清单中 | W21-c 的编排中 CLI 与 GUI 共用的一段；Q2 的"前台运行"需要一个放开派发的用例 |

## 4. 遗留问题

| # | 问题 | 去向 |
|---|---|---|
| 1 | macOS / Linux 的干净环境全流程 | MAN-05 |
| 2 | Unix 上 0600 / 0700 的真机核对 | MAN-06 |
| 3 | `naming.variables / preview / validate`、通知收件箱 | P5-22 |
| 4 | `config import` | P5-23 |
| 5 | `doctor --bundle` | P5-17（日志脱敏已在 P4 完成） |
| 6 | 全量测试中有 7 个 `#[ignore]` 的测试（长测、性能、与系统 FFmpeg 7.1.1 比对的产物测试、重新生成输入），按设计只在手动时运行，与 P3 相同 | 不变 |
| 7 | 日志只记了任务结束、风控信号、接口失败等少数事件，排查复杂问题时可能不够 | P5 随 GUI 的诊断需求补充 |
| 8 | 系统 PATH 上的 FFmpeg 7.1.1 essentials 版缺少组件需求清单中的组件（`doctor` 报"故障"）；随包 FFmpeg 正常 | 不变（`doctor` 的提示就是为此设计的，#476）。**【更正 2026-12-01】** 是核对的误判：parser 只认 configure 中的 `--enable-parser=`，常规完整构建默认全开、不写这个参数，于是全部 parser 被报缺失；该构建实际具备清单中的全部组件。已修正，见 ADR-006 文末"CLI 易用性补丁第 2 轮"第 6 条 |
| 9 | 真实接口冒烟的 anon 一侧因 412 只比对了一部分（2.4） | 你确认属于未登录时的正常风控，不再重跑 |

## 5. 过程中的发现

| # | 发现 | 处理 |
|---|---|---|
| F1 | 全量测试时 `serde_json` 经 feature 统一打开了 `preserve_order`，DTO schema 快照的键序随之变化；单独运行 domain 的测试时不会 | 快照前按键排序（`sorted`） |
| F2 | 任务列表的 SQL 只选了部分列，`TaskSummary` 新增的 `final_path`、`outcome` 读不到 | 补上两列；CLI 端到端覆盖 |
| F3 | **P3 遗留缺陷**：番剧、课堂、会员购课程的 `episode_title` 变量没有派生（R1 E21 要求由条目标题派生），番剧默认规则 `{season_title}/{episode_title}` 把每一集都命名为番剧名（`犬夜叉.mp4`），多集会变成 `(1)`、`(2)` | `naming_ops` 按内容类型派生；`crates/app/tests/naming.rs` 断言 `episode_title`。P3 的端到端只覆盖了投稿 |
| F4 | `check-endpoints` 把 CLI 集成测试中的链接当成端点字面量 | 见第 3 节第 6 条 |
| F5 | `cargo xtask smoke --live` 需要 2.22 的对照副本（`.cache/` 在审计时清理过） | 先运行 `python -m golden_export prepare-oracle`（只读解包 2.x，见 `tools/golden-export/README.md`） |
| F6 | 验收时发现 `exit_codes` 偶发失败（约三四次一次）：取流 412 时退出码正确为 5，但任务停在 `queued`。调度器按 tick（250 ms）攒批写库与发事件，风控标志却在 412 当时同步置上；前台跟踪先看到"风控暂停"、还没收到"开始运行"的事件，就提前结束 | 调度器加屏障 `Engine::sync`（立即 flush）与用例 `App::task_sync`；CLI 在风控暂停、看似没有运行中的任务时，先过屏障、读完事件再判断。连续运行 30 次全部通过 |
| F7 | 验收时你发现 release 版 CLI 偏大（18.3 MiB）。调试符号已剥离（`strip = "symbols"`，MSVC 的调试信息本来就在单独的 .pdb 中）；cargo-bloat 显示体积分散在约 15000 个函数里（异步状态机、泛型实例化），没有单个大头依赖。实测：`opt-level = "s"` 13.0 MiB、`"z"` 12.1 MiB、fat LTO 17.9 MiB | release 改为 `opt-level = "s"`，`blake3`、`aws-lc-sys`、`libsqlite3-sys` 保留 3：14.2 MiB（-23%）。2 GiB 文件的完整校验两版都是 0.82 秒 |

## 6. 工期

一个会话内完成（2026-12-01）。四轮：core 前置、CLI 骨架、命令、测试与验收。

## 7. 给 P5 的提示

- **Tauri command**：契约类型都在 domain 并派生了 `JsonSchema`；tauri-specta 生成 TS 类型时以 `dto_schemas` 快照为对照。`App` 中 `#[doc(hidden)]` 的方法与 `AppOptions` 字段只给测试用。
- **GUI 取锁**：GUI 启动后调用 `ensure_tasks_mode(TaskMode::Run)`（会取引擎持有者锁）；CLI 同时运行时，CLI 的写操作会报 `IO_ENGINE_BUSY`，`engine_holder()` 给出对方的 PID 与程序名（`bili23-gui`），据此提示。
- **查重对话框**：`awaiting_decision` 的 `detail.case` 加 `DedupCase::allowed_actions()` 就是按钮；回答用 `task.resolve_conflicts`（`choice` 不能是 `ask / proceed / find_first`）。CLI 的分组询问（`apps/cli/src/wait.rs`）可作参考。
- **日志**：`bili23_app::logging::init` 的 `file_prefix` 用 `bili23-gui`；panic hook 用 `write_crash_report`。
- **风控**：412 时调度器停止派发，前端要给"继续"的入口（`task.run`）；`-509` 只降速，不提示。
- **退出码细化**（第 3 节第 1 条）已定（W22），见 ADR-006"P4 落地的细节"。
