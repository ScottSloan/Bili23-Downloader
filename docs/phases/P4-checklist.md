# P4 执行清单（CLI alpha）

> 状态：**已完成（2026-12-01）**，报告见 [P4-report](P4-report.md)。2026-12-01 确认：Q1～Q15 **全部按建议**；本地分支 `feat/p4-cli-alpha`，一个 PR。
> 依据：STATUS.md 第 6 节草案；Plan 8.1 P4 行、9.2、9.3、10.2、10.3、附录 B；ADR-002、ADR-005 §4、ADR-006（含"P2 / P3 落地的细节""文档核对注记""W21 的结论"）、ADR-009；草案 01 §13、草案 03 §6 与文末"与 P3 实现的差异"；P3 报告第 7 节；推迟事项总表第 3.1 节（P4-01～P4-16）。文档与源码有出入时以上述核对记录和源码为准。
> 编写日期：2026-12-01。会话：[P4：CLI alpha（Bili23 3.x）](claude://claude.ai/epitaxy/local_750ee273-a0b0-485a-9e9a-ca6518635bfc)。
> 工作方式（CLAUDE.md、STATUS 第 7 节）：在主检出目录的本地分支上工作；中途只跑 `cargo check` / `cargo clippy`（必要时跑与改动直接相关的单元测试）；全阶段**一个 PR**，分轮推进，每轮结束把进度记进 STATUS；收尾时在本机跑全量测试（严格变量，不允许跳过）；**P4 不推 `v3.*` tag**。

## 0. 现状核实【事实】

| 项 | 结果 |
|---|---|
| 本地仓库 | `next` @ `3e694ad0`（#560），跟随 `origin/next`，`git fetch` 后没有新提交，工作区干净；本地专用的 `fixtures/api/`、`fixtures/golden/` 都在 |
| CLI | `apps/cli` 只有 `main.rs`（无子命令时打印"尚未实现"）与 feature `dev` 下的 `dev.rs`、`dev_download.rs`；**只有 bin 目标，没有 lib**；依赖 `bili23-app`、`bili23-domain`、`clap`，`dev` 时另加 `qrcode`、`serde_json`、`tokio` |
| `dev download` | 流程：`App::start`（临时数据目录 + 内存凭据库）→ 测试身份 Cookie → `bootstrap` → `ensure_tasks` → 会话 → `add_sources` → 可选 `load_all` → `resolve_selection`（`auto` = 先 `target` 再 `all`）→ `task_create` → 订阅事件直到 `task.queue_drained`；成功数不等于任务数时退出 6 |
| 任务服务 | `ensure_tasks` 启动 `Engine::start`，**启动即做启动恢复并开始派发**，没有"只管理、不派发"的模式；`task_list` 等查询也要先启动任务服务 |
| 查重 | `task_create`（第 1 检查点）与流水线 `resolve`（第 2 检查点，`pipeline.rs:575-606`）都写死 `DedupPolicy::default()` 与 `interactive = true`；`Overwrite` / `Replace` / `NewVariant` / `DownloadAnyway` 一律继续下载并改名 `(1)`，从不调用回收站；`DedupAction` 的代码：`proceed / skip / ask / download_anyway / new_variant / replace / overwrite / find_first` |
| 退出码 | `ErrorCode::exit_code`（`crates/domain/src/error.rs:190-209`）把整个 `Lib` 类别映射为 9；`DL_PARTIAL_FAILURE`、`LIB_DUPLICATE` 从未被产生；契约快照 `crates/domain/tests/snapshots/contract_snapshots__error_codes.snap` 含 `exit=` 列 |
| 契约 | domain 只有码表快照（错误码、事件种类、各稳定代码），没有 DTO 的 JSON Schema；`schemars` 不在 D1 白名单（store 已在用 `schemars` 生成配置 schema：`bili23_store::config_schema()`） |
| App 签名中的实现层类型 | `library_remove_records` / `library_reveal` 的 `RemoveReport`、`RevealTarget`、`RevealOutcome`（`bili23-library`）；`App::config()` 返回 `bili23_store::Config`；`paths()` 返回 `AppPaths`；`bootstrap()` 返回 api 的 `BootstrapReport`；登录的 `AuthStatus` / `QrStart` / `SmsSent` 在 app；`TaskRejection`、`ConflictDecision`、`CreateOptions` 在 app；`start_tasks` / `create_tasks` 暴露 `TaskPipeline` / `NewTask`；`lib.rs` 重新导出 `Captcha`、`GeetestResult`、`SizeClass`、`DevTransport`、`MemorySecrets` |
| 缺少的 app 用例 | `config.*`、`system.*`、`naming.variables/preview/validate`、`notice.pending/dismiss` 都没有；3.x 中没有任何 verhub（检查更新）代码，接口目录里也没有它 |
| 日志 | workspace 没有 `tracing`；`bili23_platform::paths` 已算出日志目录（`%LOCALAPPDATA%\<id>\logs\` 等，覆盖 / 便携模式下为 `<dir>/logs/`），没有写入方 |
| 跨进程 | 没有数据目录锁；SQLite 是 WAL + `busy_timeout`，多进程读写不会损坏库，但两个进程会**各自启动调度器、各自做启动恢复**，同一个任务可能被两个进程同时下载 |
| 风控 | 412 只置 `risk_paused` 并发 sticky 通知，只拦解析的自动加载（`parse_ops.rs:533`）；`-509` 的 `RiskSignal::Throttled` 在 app 的 sink 中被忽略 |
| `pre-release` | 跑 `bili23-cli` 测试时不开 `dev`、不设严格变量（`xtask/src/pre_release.rs:63-93`，P4-15） |
| 依赖规则 | D4 只检查 normal / build 依赖：CLI 的**集成测试可以 dev-依赖** `bili23-testkit`、`bili23-api`（回放）；D3 允许 `apps/` 使用 `clap_*`、`indicatif`、`console` 等；D6 平台 `cfg` 只允许在 platform 与 gui |
| 本机平台 | 只有 Windows 11 x86_64；macOS / Linux 的验收按 P4-06 转"本机操作"组 |

### 0.1 读文档和代码时发现、会影响 P4 的问题

| # | 问题 | 处理 |
|---|---|---|
| F1 | CLI 没有 lib 目标，端到端测试只能黑盒跑二进制，而离线端到端需要注入回放传输与假 CDN（与 `crates/app/tests/pipeline.rs` 相同的做法），二进制里注入不了 | 第 4 项：CLI 拆成 `lib.rs`（命令层，可注入 `AppOptions` 与输出流）+ 薄 `main.rs`；离线端到端在进程内驱动命令层，黑盒测试只覆盖不联网的命令与退出码 |
| F2 | 没有守护进程时，任务只在某个 CLI 进程持有引擎期间运行；而 `Engine::start` 一启动就恢复并派发，`task list` 这类查询也会把队列跑起来 | Q1、Q2 |
| F3 | 短信登录要在 WebView 里完成 geetest，终端做不了 | Q6 |
| F4 | `App::config()` 直接返回 store 的 `Config`；`config get/set` 需要的是按键读写与 schema 校验 | 第 3 项：`config.*` 用例以 JSON 值与点分键为界面，`Config` 不再出现在公开签名中 |
| F5 | 检查更新要访问 verhub（第三方域名），要进接口目录与合规检查，且不能复用带 B 站 Cookie 的客户端（R4、R2 U1） | Q11 |
| F6 | 0600 权限只在非 Windows 平台生效，本机测不到 | 第 3 项实现与单元测试（逻辑在 platform，`cfg(unix)`）；真机核对记入"本机操作"组 |

---

## 1. 需要你拍板的事项

| # | 事项 | 建议 | 涉及 |
|---|---|---|---|
| Q1 | **数据目录跨进程锁**（P4-13，Plan 9.2） | 新增"**引擎持有者锁**"：`<data>/engine.lock`，用 std 的 `File::try_lock`（1.89 起稳定，三平台同一套代码，不需要平台 `cfg`、不加依赖），文件中写入持有者的 PID、程序名与启动时间供诊断。**要启动调度器或改任务、改媒体库的命令**取排他锁；取不到时立即失败，报新错误码 **`IO_ENGINE_BUSY`**（退出码 1，`context` 带对方的 PID 与程序名），不排队等待。**只读命令**（`task list/get`、`library lookup/item/list/roots`、`config get/schema/path`、`doctor`、`login status`）不取锁：任务库与媒体库用只读方式打开，不启动调度器（WAL 下读到最近一次提交的快照）。`config set`、`login`、`logout` 不涉及任务库，也不取锁（配置文件本来就是原子替换写入）。进程退出（含崩溃）时操作系统自动释放锁，不会留下僵死锁。P5 的 GUI 同样取这把锁，CLI 检测到 GUI 持有时提示（Plan 9.2），P7 再改为连接 GUI 的引擎 | 第 2 项 |
| Q2 | **CLI 中任务何时运行**（F2） | ① App 增加"只管理、不派发"的任务服务模式：打开任务库、能改状态，但不做启动恢复、不派发（`Engine` 增加 `dispatch` 开关）。② `download`、`task resume`、`task retry`、新增的 **`task run`**（不改状态，只把库里 `queued` 的任务跑完）是"前台运行"命令：持锁、启动派发、跑到队列中**本次涉及的任务**全部到达终态或等待决定为止，然后退出；`task pause / cancel / remove / resolve` 只改状态，不派发。③ 中断（Ctrl-C）时按退出协议把运行中的任务落盘，下次 `task run` 或 `download` 续传 | 第 2、6 项 |
| Q3 | **风控 412 与 `-509` 对下载队列的作用**（P4-14） | **412**：全局风控暂停同时作用于下载队列——调度器**停止派发新的取流**（`queued` 的任务保持 `queued`，不改状态），已经在下 CDN 字节的任务照常完成（CDN 下载不经过 B 站接口），取流时遇到 412 的那个任务进 `failed`（`RISK_412`，不自动重试）；解除条件与解析一致：用户手动操作（`task resume/retry/run`、新的解析）成功后清除，没有冷却计时器。CLI 的 `download` / `task run` 在"风控暂停且没有运行中的任务"时结束，**退出码 5**，提示稍后用 `bili23 task run` 继续。**`-509` / `-799`**：现在 api 已退避 10 s 重试 1 次；app 收到 `Throttled` 后进入 **60 秒降速窗口**：API 请求并发降为 1、相邻请求间隔不少于 1 秒（作用于解析与取流，不限制 CDN 下载），窗口内再次收到则顺延；窗口结束自动恢复，不发通知，只记 info 日志。ADR-003 / ADR-006 中"会话"与"所有会话"的说法以此为准，写进 ADR-006 新增的"P4 落地的细节" | 第 2 项 |
| Q4 | **日志文件的位置、滚动与保留天数**（P4-12） | 位置用 `AppPaths::logs`（ADR-002，已实现：Windows `%LOCALAPPDATA%\com.scottsloan.bili23.next\logs\`，覆盖 / 便携模式 `<dir>/logs/`）。文件名 `bili23-cli.YYYY-MM-DD.log`（GUI 在 P5 用 `bili23-gui.*`），**按天滚动，保留 14 天**（启动时清理更早的文件），单个文件不设大小上限。级别：文件默认 `info`；stderr 默认只输出 `warn` 及以上，`-v` 为 `info`、`-vv` 为 `debug`，`-q` 关闭；环境变量 `BILI23_LOG`（`tracing` 过滤语法）覆盖两者。`--json` / `--jsonl` 时日志仍走 stderr，不污染 stdout。**脱敏**在写出前统一做（`SESSDATA`、`bili_jct`、`DedeUserID__ckMd5`、`refresh_token`、`access_key`、`access_token`、`w_rid`、`csrf`、Cookie 头、URL 中的 `upsig` / `uparams` 等签名参数、代理 URL 中的用户名密码），有单元测试守护（Plan 10.3）。崩溃报告（panic hook）写 `logs/crash-<时间>.txt`（版本、平台、panic 信息与位置、backtrace，同样脱敏），最多保留 10 份；stderr 只提示报告路径，退出码 1 | 第 5 项 |
| Q5 | **查重的配置键、`--on-exists` 与覆盖 / 替换语义**（P4-11，W21-a） | ① 配置新增 `[library.dedup]`：`same_variant = "ask"`、`other_variant = "ask"`、`missing = "proceed"`、`unreachable = "ask"`（值为 `DedupAction` 的代码，校验各情形允许的取值；只增字段、带默认值，`schema_version` 不变）。② `CreateOptions` 增加 `dedup: Option<DedupPolicy>` 与 `interactive: bool`，两个检查点都改用它们；`interactive = false` 时"询问"按跳过处理。③ CLI `--on-exists <ACTION>` 取值直接用 `DedupAction` 的代码：`skip`、`download_anyway`、`new_variant`、`replace`、`overwrite`（`proceed`、`ask`、`find_first` 不接受）；给了它就覆盖所有"会询问"的情形。④ **覆盖**（`overwrite`，只用于相同变体已存在）：新产物先在临时目录做完，再把旧文件移入回收站，然后新文件改名到旧文件的位置（不加 `(1)`），以同一变体重新登记；**回收站失败时不降级为永久删除**，任务以 `completed_with_warnings` 结束，新文件按产物组规则另存为 `(1)`，旧文件保留（W8-2、D2）。⑤ **替换**（`replace`，用于已有其他变体）：新变体完成并登记后，把旧变体的文件移入回收站、删除旧变体的记录；回收站失败同样只警告、保留旧变体。⑥ 交互终端（TTY 且没有 `--non-interactive`）：队列中只剩等待决定的任务时，CLI 按情形分组汇总，每组问一次（`跳过 / 仍然下载 / 新变体 / 替换 / 覆盖` 中该情形允许的几个），可选"本组全部如此"，然后调用 `task.resolve_conflicts`；非 TTY 或 `--non-interactive` 时绝不询问 | 第 1、6 项 |
| Q6 | **CLI 的登录方式**（F3） | P4 只做：`login qr`（终端打印二维码，复用已有的 `qrcode` 依赖，扫码后保存凭据）、`login cookie`（从文件或 stdin 导入 Cookie 文本）、`login status`、`logout`。**短信登录留到 P5**（geetest 要在 WebView 中完成，并入 P5-03）。`--non-interactive` 时 `login qr` 直接失败，返回 `AUTH_REQUIRED`（退出码 4） | 第 6 项 |
| Q7 | **`naming.*` 与 `notice.*` 用例**（P4-08） | P4 只补 CLI 命令要用的 `config.*`、`system.*`（含组件核对、检查更新）。`naming.variables / preview / validate` 与通知收件箱 `notice.pending / dismiss` 没有 CLI 命令使用（CLI 是短进程，sticky 通知直接打印到 stderr），**移到 P5**，和命名编辑器、通知界面一起做，并顺手修正 `lib.rs:225` 的注释（P4-16） | 第 3 项 |
| Q8 | **`config` 子命令的范围**（P4-03） | `config get [KEY]`（点分键，例如 `download.max_concurrent_tasks`）、`config set KEY VALUE`（按 schema 校验，非法值报 `CFG_INVALID`，退出码 1）、`config reset [KEY]`、`config schema`、`config path`、`config export [-o 文件]`。**导出**的内容是完整配置去掉凭据相关字段：`network.proxy.username` 与代理 URL 中的用户信息去掉（代理密码本来就只在凭据库中），导出文件开头注明"不含凭据"。**导入不在 P4 做**（P5 设置页需要时一起设计迁移与校验）。非 Windows 平台上 `config.toml`、`tasks.db` / `library.db`（含 `-wal`、`-shm`）、设备状态与会话 JSON、日志与崩溃报告的权限收紧为 0600，所在目录 0700，由 platform 提供 `harden_file` / `harden_dir`，创建或启动时调用；Windows 上不做处理（用户目录的默认 ACL 已只对本用户可写） | 第 3 项 |
| Q9 | **人类可读输出的语言** | CLI alpha 只输出**中文**：CLI 内置一张"错误码 → 中文一句话"的表（查不到时显示"错误 CODE"并附 `dev_message`），`--verbose` 时追加 `dev_message` 与 `context`。英文与 i18n 方案随 P5（W11）。`--json` 的结构与语言无关 | 第 4 项 |
| Q10 | **新增依赖**（见第 6 节） | `tracing`（core 各适配器与 app）、`tracing-subscriber`、`tracing-appender`（只在 app 的日志初始化模块与 CLI）、`clap_complete`（CLI）、`indicatif`（CLI 进度条，只在 TTY 且不是 `--json/--jsonl` 时启用）；tokio 打开 `signal` feature（Ctrl-C，三平台同一套代码）。端到端测试**不引入 `assert_cmd`**，用 std 的 `Command` 与 `env!("CARGO_BIN_EXE_bili23")`。`tracing` **不进** domain、naming（D1 / D2 不变） | 全部 |
| Q11 | **检查更新**（ADR-005 §4、R2 U1，F5） | 在 api 中新增 verhub 客户端：直接调用 verhub 的 HTTP API（`https://verhub.hanloth.cn/api/v1`，项目键沿用 2.x 的 `scottsloan-bili23-downloader`，`update.py:14-15`；具体路径在实现时对照 verhub 仓库核对），用**独立的、不带 B 站 Cookie 的客户端**，走应用的代理配置；端点登记进接口目录（`check-endpoints`）。app 用例 `system.check_update(manual)`：自动检查时应用 `update.skipped_version`，手动时忽略；`update.include_prerelease` 生效。CLI：`bili23 version --check` 与 `doctor` 中的一项（`doctor --offline` 跳过）。测试用模拟传输，**真实请求一次需要你同意联网**（第 8 项）。【提议】3.x 在 verhub 上的版本条目由你在发布 3.0 前登记，P4 只要求接口通、解析对 | 第 3、7 项 |
| Q12 | **"干净环境全流程"的验收方式**（Plan 8.1，P4-06） | 在本机（Windows）用**全新的数据目录**（`--data-dir` 指向空目录，不读已有配置与凭据）、随包 FFmpeg（按发布产物的目录布局放在 CLI 同目录），由你执行 `bili23 login qr` 扫码（测试账号），我随后运行 `bili23 parse` → `bili23 download`（一个公开稿件 + 一个番剧免费集，`--on-exists` 不给）→ 检查合并产物 → `bili23 library lookup` 显示 Complete → 再次 `download` 同一链接退出码 9。需要联网，**运行前我会再问一次**。macOS / Linux 没有实机，P4-06 转入"本机操作"组（MAN-05），3.0 发布前有机器时补做 | 第 8 项 |
| Q13 | **`bili23 dev download` 的去留** | 保留（MAN-03 长测与吞吐对照要用测试身份与临时数据目录），但改为复用正式 `download` 的编排代码，只保留测试身份、临时目录、`--report-secs` 等开发参数，避免两份流程分叉 | 第 6 项 |
| Q14 | **中断（退出码 130）** | 第一次 Ctrl-C：取消解析，按退出协议暂停运行中的任务并落盘（有界等待 10 秒），退出 130；第二次 Ctrl-C：立即退出 130（未落盘的进度最多丢最近 2 秒，下次续传时按已写字节核对）。只用 `tokio::signal::ctrl_c`，Unix 的 SIGTERM 不单独处理（需要平台 `cfg`，D6；P7 daemon 再说） | 第 4 项 |
| Q15 | **对外操作的授权方式** | 本阶段只有**一个 PR**：收尾时推送分支、建 PR 前问你一次；CI 全绿后由你合并（或你授权我合并）。逐项问你的：联网（第 7 项检查更新的一次真实请求、第 8 项全流程与真实冒烟）。不推 tag，不改分支保护 | 全部 |

---

## 2. 轮次划分（全部在一个本地分支上，收尾时合成一个 PR）

分支名【提议】：`feat/p4-cli-alpha`，从最新的 `next` 切出。每轮结束：`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo xtask check-deps`、`cargo fmt --check` 通过，提交到本地分支，把进度记进 STATUS 第 1 节与第 8 节。

| 轮 | 内容 | 依赖 |
|---|---|---|
| 第 1 轮：core 前置 | 第 1 项（契约类型与退出码）、第 2 项（引擎锁、任务服务模式、风控）、第 3 项（`config.*`、`system.*`、0600 与导出、检查更新） | — |
| 第 2 轮：CLI 骨架 | 第 4 项（lib/bin 拆分、全局参数、输出层、错误与退出码、中断）、第 5 项（日志、脱敏、panic hook） | 第 1 轮 |
| 第 3 轮：命令 | 第 6 项（`login / parse / download / task / config / library / doctor / completions / version`）、第 7 项（顺带的修正：P4-05、P4-16） | 第 2 轮 |
| 第 4 轮：测试与验收 | 第 8 项（契约快照、两条路径的契约测试、端到端、退出码逐项、`pre-release` 改造、干净环境全流程、全量测试）、第 9 项（文档收尾、PR） | 第 3 轮 |

---

## 3. 对外操作一览（授权方式见 Q15）

| # | 操作 | 时机 |
|---|---|---|
| X1 | 检查更新的一次真实请求（verhub） | 第 7 项实现后，问你 |
| X2 | 干净环境全流程（你扫码；之后解析、下载、合并、入库，联网） | 第 8 项，问你 |
| X3 | 真实接口冒烟 `cargo xtask smoke --live`（Plan 10.2 规定每个阶段验收前跑） | 第 8 项，问你 |
| X4 | 推送分支、建 PR | 收尾，问你 |

---

## 4. 逐项清单

### 第 1 项　契约类型、退出码与 `task.create` 去重（第 1 轮；P4-01、P4-07、P4-09、P4-10、P4-11 的 core 部分）

- **改动**：
  - **契约类型移到 domain**（P4-01）：`RemoveReport`、`RevealTarget`、`RevealOutcome`、`AdoptReport`（`operation.finished` 的载荷，纳入契约）、`AuthStatus` / `QrStart` / `SmsSent`、`TaskRejection`、`ConflictDecision`、`CreateOptions`、`Captcha` / `GeetestResult`、`SizeClass`；`bili23-library` / api 中保留内部类型，由 app 转换。`App::paths()` 改为返回 domain 的 `PathsView`（只读 DTO），`App::config()` 改为 `pub(crate)`（外部经 `config.*`）；`bootstrap()` 返回 domain 的精简摘要；`start_tasks` / `create_tasks`（测试注入流水线用）与 `DevTransport` / `MemorySecrets` 的重新导出移到 feature `dev` 或 `#[doc(hidden)]`，并在文档注明"不属于契约"。逐个类型的去向写进 ADR-006"P4 落地的细节"。
  - **契约格式**（P4-09，W21-b）：`xtask/deps-rules.toml` 的 `pure_data` 加入 `schemars`（只用 derive，理由写在文件中）；domain 中进入契约的 DTO（命令结果、查询快照、事件载荷、`CoreError`）派生 `JsonSchema`；`schema_version` 只在事件封套与 CLI 顶层输出；媒体库行 ID 保持 `i64`。
  - **退出码**（P4-07，W21-a）：`exit_code` 改为只有 `LIB_DUPLICATE` 为 9，其余 `LIB_*` 为 1；`DL_PARTIAL_FAILURE` 保留 6；更新错误码快照并在 PR 中说明。
  - **`task_create` 去重**（P4-10，W21-c）：同一批中 SourceKey 相同的节点只建第一个，其余在返回值中标为"重复"（返回类型改为 `CreateReport { created: Vec<TaskId>, duplicates: Vec<NodeId> }`，进入契约）。
  - **查重策略**（P4-11，Q5 ①～⑤）：配置 `[library.dedup]`；`CreateOptions.dedup / interactive`；两个检查点改用它们；覆盖与替换的回收站语义（经 library 已有的 `Trash` 端口）；`resolve_conflicts` 的 `choice` 校验各情形允许的取值。
- **验收**（第 4 轮统一跑）：错误码快照只有 `LIB_*` 的 `exit=` 变化；DTO 的 JSON Schema 快照（新增 `crates/domain/tests/snapshots/schema__*.snap`）；`task_create` 同批重复只建一个（app 单元测试）；查重四种策略 × 五种情形的判定表测试；覆盖 / 替换在假回收站成功与失败两种情况下的文件与记录状态（`crates/app/tests/library.rs` 新增用例，临时目录，不碰真回收站）。
- **风险与回滚**：DTO 迁移牵动 app、download、library 的签名，改动面大 → 先迁类型、保留旧名的 `pub use` 过渡一轮，第 3 轮 CLI 接上后删除；覆盖语义出错会删掉用户文件 → 只经回收站、失败不降级，测试断言"任何失败路径下旧文件都还在"。回滚：本项各子项各自一个本地提交，可单独 revert。

### 第 2 项　引擎持有者锁、任务服务模式与风控（第 1 轮；P4-13、P4-14，Q1～Q3）

- **改动**：
  - platform：`EngineLock::try_acquire(data_dir)`（`File::try_lock`，写入 PID / 程序名 / 时间）与 `holder(data_dir)`（读取诊断信息）；新错误码 `IO_ENGINE_BUSY`（退出码 1）。
  - app：`App::start` 不取锁；新增 `App::acquire_engine()`（取锁，持有到 `shutdown`）；任务服务分 `TaskMode::Manage`（打开任务库、可改状态、不恢复不派发）与 `TaskMode::Run`（取锁 + 启动恢复 + 派发）；查询类用例在没有任务服务时直接用只读连接读库，不启动调度器；媒体库的写用例要求持锁。download：`Engine` 增加 `dispatch` 开关与"风控暂停"开关（暂停期间不派发新的取流，运行中的继续）。
  - 风控：412 时置 `risk_paused` 并通知调度器暂停派发；手动的 `task resume/retry/run` 成功派发后清除；`Throttled` 触发 60 秒降速窗口（`ApiClient` 增加运行时可调的并发与最小间隔）。
- **验收**：两个 `App` 实例共用一个临时数据目录：第二个取锁报 `IO_ENGINE_BUSY` 且 `context` 带 PID；第一个 `shutdown`（或句柄丢弃）后第二个能取到；`Manage` 模式下 `queued` 的任务不被派发、不做恢复；只读查询不启动调度器（断言事件流里没有 `task.*`）。风控：回放 412 后调度器不再派发、运行中的任务完成、手动 `run` 后恢复；`-509` 后 60 秒内 API 请求间隔 ≥ 1 秒（`tokio::time::pause` 确定性测试）。
- **风险与回滚**：`File::try_lock` 在网络盘上的语义依赖文件系统 → 数据目录在网络盘时锁可能不生效，文档注明，不阻塞；`Engine` 加开关可能影响 P3 的启动恢复 → 默认 `dispatch = true` 保持原行为，P3 的任务测试在第 4 轮全量跑。回滚：锁与任务模式各一个提交。

### 第 3 项　`config.*`、`system.*`、0600 与导出、检查更新（第 1 轮；P4-03、P4-08，Q7、Q8、Q11）

- **改动**：
  - app `config.get(key?) / set(key, value) / reset(key?) / schema() / export()`：以点分键与 JSON 值为界面，复用 store 的 `toml_edit` 保留格式写入、`validate()` 与 `config_schema()`；修改后热更新可热更新的项（并发数、限速、代理需重建客户端的项注明"重启后生效"，结果 DTO 中带 `restart_required`）。
  - app `system.version()`（版本、目标三元组、构建提交、随包 FFmpeg 版本）、`system.doctor(opts)`（逐项结果 DTO：FFmpeg 来源与路径、组件需求清单核对——经 app 包装 `bili23_media::components`、ffprobe 可用性、数据 / 配置 / 缓存 / 日志目录可写、凭据库可用、引擎锁持有者、代理模式与系统代理探测、到 `api.bilibili.com` 的连通性（`--offline` 跳过）、检查更新）、`system.check_update(manual)`。
  - api：verhub 客户端（独立客户端、不带 Cookie、走代理），端点入目录。
  - platform：`harden_file` / `harden_dir`（`cfg(unix)` 设 0600 / 0700，Windows 空实现）；store、download、library 的建库与写配置处调用。
- **验收**：`config set` 非法值报 `CFG_INVALID` 且文件不变；`set` 后再 `get` 一致、注释与键顺序保留；导出文本中不含 `username`、代理 URL 的用户信息（单元测试）；`doctor` 在缺 FFmpeg、凭据库不可用、目录只读三种注入下逐项给出正确状态；检查更新用模拟传输覆盖"有新版本 / 已是最新 / 跳过此版本（自动）/ 手动忽略跳过 / 预发布开关 / 网络错误"；0600 的单元测试在本机编译但只在 Unix 运行（`cfg(unix)` 写在 platform 的测试中），本机只能确认 Windows 空实现，真机核对记入 MAN 组。
- **风险与回滚**：verhub 的 API 与 2.x SDK 的用法可能对不上 → 实现前读 verhub 仓库的接口文档，有疑问在第 1 轮结束时问你；`doctor` 的联网项在没网时会慢 → 每项超时 5 秒、并行执行。回滚：各用例独立提交。

### 第 4 项　CLI 骨架（第 2 轮；Q9、Q14，Plan 9.3）

- **改动**：
  - `apps/cli` 拆为 `src/lib.rs`（`pub async fn run(args, Env) -> u8`，`Env` 注入 `AppOptions`、stdout / stderr 写入器、是否 TTY、中断令牌）+ `src/main.rs`（解析参数、建运行时、装 panic hook 与日志、处理 Ctrl-C、返回退出码）。
  - 全局参数：`--data-dir`、`--json`、`--jsonl`、`--non-interactive`、`-v` / `-vv`、`-q`、`--no-color`（另遵守 `NO_COLOR`）、`--proxy`（本次运行覆盖代理，不写配置）。URL 参数支持 `-` 从 stdin 读（每行一个）。
  - 输出层：人类可读（中文，表格 / 列表 / 进度条）、`--json`（顶层 `{"schema_version": 1, "result": …}` 或 `{"schema_version": 1, "error": CoreError}`，一次输出一个 JSON 文档）、`--jsonl`（逐行事件封套，最后一行是同样结构的结果或错误）；结果只写 stdout，提示、进度、日志都写 stderr。
  - 错误：`CoreError` → 中文一句话（码表，查不到退回码本身）→ 退出码 `code.exit_code()`；批量结果的 6 / 9 由汇总状态得出（W21-a）；130 由中断得出。
- **验收**：`bili23 --help` 与各子命令帮助快照（`insta`）；发布构建（不开 `dev`）的帮助中没有 `dev`（沿用现有测试）；`--json` 与 `--jsonl` 下 stdout 每行都能被 `serde_json` 解析（端到端中断言）；`NO_COLOR=1` 时输出不含 ANSI 转义。
- **风险与回滚**：进度条与 `--jsonl` 同时开会弄乱 stderr → `--json/--jsonl` 或非 TTY 时一律不画进度条；Windows 控制台的 UTF-8 → `indicatif` / `console` 负责，Windows 10 以上默认支持 VT。回滚：骨架是新增代码，不影响 core。

### 第 5 项　日志、脱敏与 panic hook（第 2 轮；P4-12、P4-04 的一半，Q4）

- **改动**：app 新增 `logging` 模块（`init(paths, LogOptions) -> Guard`，GUI 在 P5 复用）：`tracing-subscriber` 两个输出（stderr、按天滚动的文件），写出前经脱敏层；启动时清理 14 天前的日志与多余的崩溃报告。core 各适配器在关键处加 `tracing` 事件与 span（会话 ID、任务 ID、链接类型、错误码与原因链；不记录 Cookie、带签名的 URL 原文）。CLI `main` 安装 panic hook，写崩溃报告。
- **验收**：脱敏单元测试覆盖 Q4 列出的全部字段、Cookie 头、带签名的 CDN URL、代理 URL（Plan 10.3 的"单元测试守护"）；滚动与保留期用假时钟测试；panic hook 写出的报告中不含测试注入的 SESSDATA。
- **风险与回滚**：日志量过大（1600 任务时每个分片都打日志）→ 分片级只在 `debug`；脱敏遗漏 → 采用"按名称匹配键值对 + 按 URL 查询参数名匹配"的双重规则，并在端到端结束时扫描整个日志目录断言没有测试 Cookie 原值。回滚：日志初始化失败时只警告、继续运行（不因为日志目录不可写而无法下载）。

### 第 6 项　命令（第 3 轮；Plan 9.3、附录 B-5，Q2、Q5、Q6、Q8、Q13）

| 命令 | 内容 | 主要退出码 |
|---|---|---|
| `login qr / cookie / status`、`logout` | Q6；`qr` 在终端打印二维码并轮询，`--non-interactive` 时报 `AUTH_REQUIRED` | 0、3、4、5 |
| `parse <URL…\|->` | 开会话 → `add_sources` → 可选 `--load-all [N]` → 列出条目（序号、标题、SourceKey、可用性、是否已在库中）；`--select` 只列出被选中的；`--streams` 附带 `media.stream_options` | 0、2、3、4、5、8 |
| `download <URL…\|->` | 复用 `dev download` 的编排：会话 → 选择（`--select`，默认 `auto`）→ 需要时加载剩余页 → `resolve_nodes` 展开 → `task_create`（同批去重）→ 前台运行到本批任务全部终态；参数 `-o/--dir`、`--select`、`--load-all`、`--limit`、`--quality`（画质代码，如 `1080p`）、`--codec`（`avc/hevc/av1`）、`--audio`、`--streams`、`--container`、`--on-exists`、`--dry-run`；交互询问按 Q5 ⑥ | 0、2～9、130 |
| `task list / get / run / pause / resume / cancel / retry / remove / resolve` | Q2；`list` 支持 `--state`、`--limit`、游标；`resolve <ID…> --choice <ACTION>` | 0、1、2、6、9、130 |
| `config get / set / reset / schema / path / export` | Q8 | 0、1、2 |
| `library lookup / item / list / roots / check / verify / relocate / undo-relocate / rename-root / find-moved / accept-changed / remove / reveal / adopt` | 名称以代码为准（草案 03 文末第 6 项）；`relocate` 先显示抽样报告，交互时确认，非交互时要求 `--yes`；`remove` 的 `--files none\|trash\|permanent` 默认 `none`，`permanent` 要求 `--yes`；长操作在前台等 `operation.finished` 并显示进度 | 0、1、2、130 |
| `doctor [--offline]` | 第 3 项的逐项结果；有失败项时退出 1 | 0、1 |
| `version [--check]` | 版本信息；`--check` 检查更新 | 0、3 |
| `completions <SHELL>` | `clap_complete` 生成 bash / zsh / fish / PowerShell / elvish 的补全脚本（P4-04） | 0、2 |
| `dev …`（feature `dev`） | Q13：`dev download` 改为调用正式 `download` 的编排 | — |

- **验收**：见第 8 项。
- **风险与回滚**：命令多、参数多，容易与 App 的语义不一致 → 每个命令只做"参数 → App 调用 → 输出"，不写业务逻辑（ADR-008 的精神同样适用于 CLI），选择表达式的帮助文本照 `crates/app/src/selection.rs` 文件头的表写（草案 01 §13 第 6 项）。

### 第 7 项　顺带的修正（第 3 轮；P4-05、P4-16）

- **改动**：
  - P4-05：`crates/media/src/subtitle.rs` 的 ASS 输出把内容中的换行写成 `\N`；`porting-ledger.md` 登记有意差异 **D23**；受影响的黄金样例只在 `fixtures/golden/` 的比对配置中登记为"有意差异"，不重新导出。
  - P4-16：产物组的后缀预留改用 `bili23_naming::group::longest_suffix`（按配置的限定词与容器算最长后缀，并给 ` (n)` 留出预算），替换写死的 `.danmaku.json`；修正 `crates/app/src/lib.rs:12-14`（"方法都是 async"）、`lib.rs:225`（通知收件箱）、`library_ops.rs:9`（"第 B9 批"）、`crates/domain/src/event.rs:144`（seq 按流）、`xtask/src/main.rs` 用法说明（补 `ffmpeg stage/notices/verify`、`artifacts-manifest --require`、`pre-release`）。
- **验收**：字幕单元测试含多行内容；受影响的黄金比对条目按 D23 通过；长限定词 + 冲突改名时最终路径不超过 260 预算（命名单元测试）。
- **风险与回滚**：后缀预算变大会让少数长标题被多截几个字符 → 这正是修正的目的，报告中说明；回滚为单个提交。

### 第 8 项　测试与验收（第 4 轮；P4-02、P4-06、P4-15，Q12）

- **契约快照**：domain DTO 的 JSON Schema；CLI 各命令 `--json` 输出的快照（离线场景，时间与 ID 规范化）；错误码与退出码表。
- **两条路径的契约测试**（P4-02）：同一组离线场景（解析、建任务、任务查询、媒体库查询、配置读写、错误）分别经 App 直接调用与 CLI 命令层（`--json`）运行，断言结果 DTO 相同（Tauri 一路在 P5）。
- **端到端（离线，`apps/cli/tests/e2e.rs`）**：进程内驱动 CLI 命令层，回放录制 + 假 CDN + FFmpeg（沿用 `crates/app/tests/pipeline.rs` 的改写传输），覆盖"cookie 导入 → parse → download → 合并 → 入库 → `library lookup` Complete → 再次 download 退出 9 → `--on-exists download_anyway` 退出 0 → `overwrite` 旧文件进假回收站"；读本地录制的测试开头写 `require_fixtures!`，缺 FFmpeg 时按 `BILI23_REQUIRE_FFMPEG` 处理。
- **退出码逐项**：0、1（`IO_ENGINE_BUSY`、`doctor` 失败）、2（参数错误、非法选择表达式）、3（假代理不可达）、4（`--non-interactive` 下需要登录）、5（回放 412）、6（假 CDN 让一个任务失败）、7（指定不存在的 FFmpeg 目录）、8（回放地区限制）、9（查重跳过且没有 `--on-exists`）、130（进程内触发中断令牌；另在本机手动对二进制按一次 Ctrl-C 确认）。黑盒（`CARGO_BIN_EXE_bili23`）覆盖不联网的 2、1、`completions`、`config`、`--help`。
- **`pre-release` 改造**（P4-15）：`bili23-cli` 的测试改为 `--features dev` 并设置三个严格变量；用法说明同步。
- **干净环境全流程**（Q12）：本机 Windows，问你后执行；结果写进报告。P4-06 转 MAN-05。
- **真实接口冒烟**（X3）：问你后跑 `cargo xtask smoke --live`。
- **全量测试**：在主检出目录运行 `cargo xtask pre-release --skip-realfs`（随包 FFmpeg、严格变量、覆盖率门槛、CLI 测试），输出最后一行为"pre-release：全部通过"，没有任何测试被跳过。
- **风险与回滚**：CLI 进程内测试与 App 测试共用全局状态（日志订阅者、panic hook）→ 命令层的测试不初始化全局日志，只有 `main` 初始化；Windows 上无法向子进程发送 Ctrl-C → 130 的自动化测试走进程内中断令牌，二进制层手动确认一次并写进报告。

### 第 9 项　收尾（第 4 轮）

- `docs/phases/P4-report.md`：完成了什么、验收结果（逐项对照第 5 节）、偏离计划的地方、遗留问题、给 P5 的提示。
- STATUS：第 1、2、3、4、6（改写为 P5 的下一步）、8 节。
- 推迟事项总表：关闭 P4 组；P4-06 → MAN-05；本阶段移出的 `naming.*`、`notice.*`（Q7）、短信登录（Q6）、`config import`（Q8）、Unix 0600 真机核对并入对应分组；同步 STATUS 第 4 节摘要。
- ADR-006 文末新增"P4 落地的细节"（用例与 CLI 命令对照、契约类型的去向、`IO_ENGINE_BUSY`、风控对下载队列、`CreateReport`）；草案 03 §6.2 / §11 的实现差异条目更新为已实现；Plan 附录 B-4 / B-5 / B-6 / B-7 追加"P4 已落地"；ledger 登记 D23 与第 17 行后半；CLAUDE.md 若测试做法有变则同步。
- 问你后推送分支、建 PR（X4），CI 全绿后合并。

---

## 5. 验收对照（Plan 8.1 P4 行与本阶段的完成标准）

| 验收项 | 怎么验 | 预期 |
|---|---|---|
| 端到端全绿 | 第 8 项离线端到端 + `pre-release` 中的 CLI 测试（`--features dev`、严格变量） | 全部通过，没有跳过 |
| 干净环境"登录 → 解析 → 下载 → 合并 → 入库" | Q12，本机 Windows | 通过；macOS / Linux 转 MAN-05（P4-06） |
| 契约快照稳定 | domain schema 快照、CLI `--json` 快照、错误码表；连续运行两次无差异 | 通过 |
| 退出码逐项测试 | 第 8 项的 0～9、130 | 每个退出码至少一个自动化用例（130 另有手动确认） |
| App 与 CLI 两条路径一致（P4-02） | 契约测试 | 通过 |
| 全量测试 | `cargo xtask pre-release --skip-realfs` | 最后一行"pre-release：全部通过" |
| P4 组推迟事项 | P4-01～P4-16 逐条 | 全部关闭或按 Q6～Q8 转组，写明去向 |

---

## 6. 本阶段计划新增的依赖（每项在第 4 轮跑 `cargo deny check`）

| crate | 用途 | 许可证 | 所在 crate |
|---|---|---|---|
| `tracing` | 结构化日志与 span | MIT | app、api、download、library、media、store、platform（不进 domain / naming） |
| `tracing-subscriber`（`fmt`、`env-filter`） | 输出与过滤 | MIT | app（`logging` 模块）、cli |
| `tracing-appender` | 按天滚动的日志文件 | MIT | app（`logging` 模块） |
| `clap_complete` | 补全脚本 | MIT / Apache-2.0 | cli |
| `indicatif` | 进度条（只在 TTY） | MIT | cli |
| tokio `signal` feature | Ctrl-C | MIT | cli |
| `bili23-testkit`、`bili23-api`（dev） | CLI 端到端的假 CDN 与回放 | — | cli（dev-dependencies，D4 不限制） |

不引入 `assert_cmd`、`dialoguer`（交互询问用 stdin 逐行读取即可）。跨进程锁用 std `File::try_lock`，不加 `fs2` / `fd-lock`。
