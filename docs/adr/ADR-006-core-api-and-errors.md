# ADR-006 Core API 形态（Command / Query / Event）与错误码

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（2026-11-29，P0 结束后由维护者评审通过；"待定事项"一节按各自阶段确定） |
| 日期 | 2026-11-28 |
| 关联 | Plan 7.4、7.7、9.2、9.3；ADR-003、ADR-004、ADR-008 |

## 背景

- 同一套 core 要服务三个调用方：CLI（终端进度条和 `--json`）、GUI（Tauri command 与 event），以及 3.0 之后的 RPC / MCP / daemon。
- 2.x 的跨层通信依赖 35 个 Qt Signal 加一张全局的 EpisodeData 表。新的解析会覆盖旧的，GUI 与业务逻辑也耦合在一起。
- 3.x 需要一套**与传输方式无关、可序列化、可做契约测试**的接口。

## 决策

### 1. 对外只有一个入口：`App`

- `App` 是一个可以廉价克隆的句柄（内部是 `Arc`），满足 `Send + Sync`，所有方法都是 `async`。
- 只提供三类接口：
  - **Command**：改变状态，返回结果 DTO，或者返回一个"操作 ID"。
  - **Query**：只读，返回快照 DTO。
  - **Event**：通过 `subscribe(filter)` 得到事件流。
- 三类接口的参数和返回值都是 `bili23-domain` 中定义的 **DTO**，都能用 serde 序列化，并带 `schema_version`。领域内部类型不对外暴露。

### 2. 用例清单草案（P1/P2 细化）

| 分组 | Command | Query |
|---|---|---|
| 解析会话 | `parse.open_session`、`parse.add_urls`、`parse.load_more`、`parse.refresh`、`parse.close_session` | `parse.session_snapshot`、`parse.list_sessions` |
| 选择 | — | `selection.resolve(expr \| node_ids)`：把选择表达式或节点 ID 展开为具体条目，CLI 的 `--select` 和 GUI 的勾选都调用它 |
| 任务 | `task.create(nodes, options)`、`task.pause/resume/cancel/retry`、`task.remove`、`task.redownload`、`task.resolve_conflicts(decisions[])`（批量回答查重和冲突问题） | `task.list(filter, sort, page)`、`task.get`、`task.counts`（各状态的任务数） |
| 媒体信息（R2 新增） | — | `media.stream_options(node)`（可选的清晰度、编码、音质，以及预计大小）。2.x 把"媒体信息预览"作为能否下载的前置条件，3.x 需要单独提供这组接口 |
| 登录与账号 | `login.qr.start`、`login.qr.cancel`、`login.captcha.start`（**由 core 请求 B 站接口获取 challenge**）、`login.sms.send(captcha_result)`、`login.sms.verify`、`login.cookie.import`、`login.logout` | `login.status`、`account.profile` |
| 通知 | `notice.dismiss(id)` | `notice.pending()`（取回尚未处理的 sticky 通知） |
| 命名 | — | `naming.variables`（变量目录）、`naming.preview(template, sample)`、`naming.validate` |
| 配置 | `config.set`、`config.reset` | `config.get`、`config.schema`（GUI 设置页可以由 schema 驱动生成） |
| 媒体库 | `library.scan`、`library.relocate`、`library.refresh_metadata` | `library.lookup(source_key)`、`library.list`、`library.status` |
| 系统 | `system.shutdown` | `system.doctor`、`system.version`、`system.check_update` |

> geetest 的分工：challenge 由 core 获取（这是网络职责），前端只负责在 WebView 中渲染验证码并完成交互，再把结果回传给 core（R2）。

### 3. 标识符

- 对外的 ID（`SessionId`、`NodeId`、`TaskId`、`OperationId`、`MediaItemId`）都是带类型前缀的字符串，例如 `ses_…`、`tsk_…`。内部用 UUIDv7，按时间有序。
- 解析树的 `NodeId` 在同一个会话内保持稳定。会话刷新后，同一个来源条目尽量复用原来的 ID，保证前端的勾选状态不丢失。

### 4. 事件模型

- 统一的事件封套：`{ schema_version, seq, ts, scope: { session_id? task_id? operation_id? login_id? }, kind, payload }`。
  - `operation_id` 把长操作的结果和发起它的那次调用关联起来。2.x 的 MCP 只能靠"临时连接上广播的信号，再加超时"来等待结果，3.x 要避免这种做法（R2）。
  - `login_id` 区分不同的登录尝试。
- **`kind` 的字符串形式**：Rust 枚举的变体用 PascalCase（例如 `SourceAdded`）；封套中的 `kind` 是点分 snake 形式（例如 `parse.source_added`、`task.state_changed`），两者的对应关系由 schema 固定。CLI 的 `--jsonl` 和 JSON-RPC 通知都使用后一种形式。
- `seq` 在每个订阅中单调递增。
- **先取快照，再接增量**：订阅时先返回当前快照对应的 `seq`，之后只推送比它新的事件，避免"先取快照、后订阅"之间漏掉变化。
- **事件分为四类**（R2 修订，原为两类）：

| 类别 | 例子 | 规则 |
|---|---|---|
| 状态迁移类 | 任务开始、暂停、完成、失败；会话新增条目 | **不丢、不覆盖**。允许在一条事件里批量携带多项，例如批量创建或批量取消 1600 个任务时，合并成少数几条事件推送 |
| 进度类 | 下载进度、合并进度 | 在 core 内按任务合并为"最新值"，按 tick 批量推送。**默认每个任务 4 Hz**，另有全局总上限。中间值可以丢，最后一个值必须送达。**进度落盘与推送频率无关** |
| 聚合值类 | 各状态的任务数、配置版本 | 可以合并，最后一个值必须送达，并且必须有对应的快照字段可供查询，例如 `task.counts` |
| 通知类 | Notice、UpdateAvailable、TaskQueueDrained | 不合并，但可以按 `group_key` 聚合。**sticky 通知**会进入收件箱，能通过 `notice.pending()` 取回，启动、重连时不会漏掉；非 sticky 的瞬时通知允许丢失 |

- **Notice 只携带 `code + context`**，不携带文案。凡是能用状态事件表达的失败（例如任务失败），就不再另发通知，避免像 2.x 那样先改状态、再弹 toast，同一件事报两次（R2）。
- **长操作的进度**（`OperationProgress`）的 payload 只允许结构化字段：`done`、`total`、`unit`、`current`（当前对象的 ID）、`stage`。禁止携带文案。
- **过滤**：订阅时可以按 `scope` 和 `kind` 过滤，例如 GUI 的某个标签页只订阅自己的 `session_id`。
- **映射范围**：映射的对象不只是 2.x 的 35 个 signal_bus 信号，还包括 worker 信号、`invokeMethod`、dispatcher 派发和 MCP 的 `call_in_main_thread`。完整映射见 [R2](../research/R2-signal-event-mapping.md)，新增了 11 个事件。
- **调度归属 core**：任务并发调度，以及"全部下载完成"的判定，都在 core 中完成，并以事件形式通知前端。2.x 是由 GUI 扫描自己的任务列表来判断的（R2）。

### 5. 长操作

- 解析、批量创建任务、媒体库扫描这类长操作，Command 会立即返回 `OperationId`，之后通过事件报告进度和结果，并且可以用 `operation.cancel(id)` 取消。
- 所有长操作在内部都持有 `CancellationToken`（ADR-003）。

### 6. 错误模型

```
CoreError {
  code:      ErrorCode,          // 稳定的字符串码，例如 "RISK_412"
  category:  ErrorCategory,      // 用于 CLI 退出码映射与 UI 分组
  retryable: bool,
  context:   Map<String, Value>, // 结构化参数（bvid、http_status、path…），前端拼文案时用
  dev_message: String,           // 英文，只用于日志和诊断，不直接展示给用户
}
```

| 类别 | 码前缀 | 示例 | CLI 退出码（Plan 9.3） |
|---|---|---|---|
| 用法 / 参数 | `ARG_` | `ARG_INVALID_URL`、`ARG_BAD_SELECTION` | 2 |
| 网络 | `NET_` | `NET_TIMEOUT`、`NET_PROXY_TUNNEL`、`NET_TLS` | 3 |
| 鉴权 | `AUTH_` | `AUTH_REQUIRED`、`AUTH_EXPIRED`、`AUTH_PERMISSION` | 4 |
| 风控 | `RISK_` | `RISK_412`、`RISK_CAPTCHA_REQUIRED` | 5 |
| 资源 | `RES_` | `RES_NOT_FOUND`、`RES_REGION_LOCKED`、`RES_PAID_ONLY` | 8 |
| 解析 | `PARSE_` | `PARSE_UNSUPPORTED`、`PARSE_SCHEMA_CHANGED` | 1 |
| 下载 | `DL_` | `DL_ALL_CDN_FAILED`、`DL_INTEGRITY`、`DL_DISK_FULL` | 1 / 6（批量中部分失败） |
| 媒体处理 | `MEDIA_` | `MEDIA_FFMPEG_MISSING`、`MEDIA_FFMPEG_FAILED`、`MEDIA_WATCHDOG` | 7 |
| 媒体库 | `LIB_` | `LIB_ROOT_UNREACHABLE`、`LIB_DUPLICATE` | 9（去重命中且未指定覆盖） |
| 配置 / 存储 | `CFG_`、`IO_` | `CFG_INVALID`、`IO_PERMISSION` | 1 |
| 合规 | `POLICY_` | `POLICY_BLOCKED`（ADR-000） | 1 |
| 内部 | `INTERNAL` | — | 1 |

规则：

1. 错误码一经发布就**永不改义、永不复用**。废弃的码保留在枚举中，并标记为 deprecated。
2. core **不生成面向用户的文案**。前端按 `code` 加 `context` 去查翻译。查不到时显示通用文案，并附上错误码，方便用户反馈问题。
3. 日志里记录完整的错误原因链。传给前端的 `context` 不得包含 Cookie、令牌、带签名的 URL 等敏感信息（脱敏规则见 Plan 10.3）。

### 7. 传输映射

| 传输 | 映射方式 |
|---|---|
| CLI | 直接调用 `App`；`--json` 输出结果 DTO 或 `CoreError`；`--jsonl` 逐行输出事件封套 |
| Tauri | 每个 Command / Query 对应一个 `#[tauri::command]` 薄封装；事件通过 `emit` 转发；用 tauri-specta 生成 TS 类型（ADR-008） |
| RPC（P7） | JSON-RPC 方法名与用例名一一对应（例如 `task.create`）；事件走通知（notification）；MCP 的 tools 由这些用例组合而成 |

### 8. 版本与契约

- DTO 遵循"只增不改"：新增字段时要有默认值，这类变化不需要升级 `schema_version`。删除字段、改变字段含义属于破坏性变化，必须升级 `schema_version`，并在 3.x 内提供兼容期。
- 用 `schemars` 导出 JSON Schema，用 `insta` 做快照测试。schema 一旦发生变化，必须在 PR 中显式更新快照。
- **用例契约测试**：同一组场景分别经由 App 直接调用、CLI、Tauri command 运行，断言三者的结果一致（Plan 8.1 "CLI 与 GUI 行为一致性"）。

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| 按界面设计 API（每个页面一组专用接口） | UI 会反复调整（补充 3），API 会跟着频繁变动，CLI 也难以复用 |
| core 直接产出用户文案 | 文案只能在 core 里翻译，前端失去对措辞和语境的控制，2.x 中 util 层的 248 处 `tr()` 就是这样形成的 |
| 进度事件不节流、全量推送 | 1600 个任务同时运行时，事件量会压垮前端渲染 |
| 用 gRPC / protobuf 做内部契约 | 进程内调用用不上；Tauri 和 JSON-RPC 都基于 JSON，再引入 protobuf 只会增加转换环节 |

## 后果

- 前端只能看到 DTO，看不到领域内部细节。偶尔要为某个界面需求在 Query 中增加字段，但这比把领域类型直接暴露出去更可控。
- 事件模型（快照 + seq + 节流）有一定的实现成本，但它是多标签解析和大任务队列能够正常工作的前提。

## 验证方式

- P2：多会话并发解析时，每个标签页只收到自己的事件，快照与增量之间不缺失、不重复。
- P3：1600 个任务同时运行时，前端收到的事件总频率在上限之内，每个任务的最终状态都正确送达。
- P4/P5：契约测试在三种传输方式下全部通过。

## 待定事项

- 进度事件的默认频率暂定为每个任务 4 Hz（R2 建议），P5 实测后可能调整。
- `NET_*` 的细分（代理、TLS、超时等）在 P2 与 2.x 的 `util/network/error.py` 中 `NetworkErrorKind` 的分类逐项对齐（R2）。【P2 已定，见下文"P2 落地的细节"】
- `config.schema` 驱动生成设置页的程度：是全部自动生成，还是只用来提供校验和元数据。

## P2 落地的细节【已定·P2，2026-11-30】

本节记录 P2 实现时定下的细节，不改动上文的结论（先例：ADR-004 §5）。依据：P2 执行清单第 3 节、Q5、Q16。

### 用例命名（第 2 节）

- 批量添加来源的用例定名为 **`parse.add_sources`**，不用 `parse.add_urls`：输入除了链接，还可以是带关键词、筛选条件的 SourceQuery（草案 01 §4.1）。
- 用例名与 `App` 的方法一一对应，方法名见下表。

| 用例 | `App` 方法 | 类型 | P2 状态 |
|---|---|---|---|
| `parse.open_session` / `parse.close_session` / `parse.list_sessions` | `open_session` / `close_session` / `list_sessions` | Command / Command / Query | 已实现 |
| `parse.add_sources(session, inputs[], policy)` | `add_sources` | Command，长操作 | 已实现（`policy`：`Natural` / `TargetOnly`） |
| `parse.load_page` / `load_more` / `load_range` / `load_all` | 同名 | Command，长操作 | 已实现 |
| `parse.resolve_nodes` / `parse.refresh` | `resolve_nodes` / `refresh` | Command | 已实现（二次解析与刷新后 NodeId 不变） |
| `parse.session_snapshot(session, projection, range?)` / `parse.node_detail` | `session_snapshot` / `node_detail` | Query | 已实现（快照附带 seq） |
| `parse.restore_sessions` | `restore_sessions` | Command | 已实现（W6：默认关闭，配置 `parse.restore_sessions = true` 时生效） |
| `selection.resolve(session, expr)` | `resolve_selection` | Query | 已实现 |
| `cover.thumbnail(url, size_class)` / `cover.favorite(media_id)` | `cover_thumbnail` / `favorite_cover` | Query | 已实现 |
| `login.status` / `login.qr.start` / `login.qr.cancel` / `login.captcha.start` / `login.sms.send` / `login.sms.verify` / `login.cookie.import` / `login.logout` | `login_status` / `login_qr_start` / `login_qr_cancel` / `login_captcha_start` / `login_sms_send` / `login_sms_verify` / `login_cookie_import` / `logout` | Query / Command | 已实现 |
| `operation.cancel` / `operation.wait` | `cancel_operation` / `wait_operation` | Command | 已实现 |
| `parse.replace_source` | — | Command | **推迟**：随列表筛选与排序参数的 backlog（STATUS 第 4 节） |
| `parse.explore_interactive` | — | Command，长操作 | **推迟到 P3**（STATUS 第 4 节） |
| `media.stream_options` | — | Query | **推迟到 P3**，与下载器的选流一起设计（STATUS 第 4 节） |

> 注记（2026-12-01）：`parse.explore_interactive` 与 `media.stream_options` 已在 P3 实现（PR #542），见下文"P3 落地的细节"；上表保留 P2 结束时的状态。

### `NET_*` 的细分（第 6 节、待定事项）

| 码 | 含义 | 对应 2.x（`util/network/error.py:12-15`） |
|---|---|---|
| `NET_PROXY_CONNECT` | 连不上代理本身（拒绝连接、超时） | `PROXY` |
| `NET_PROXY_AUTH` | 代理返回 407 | `PROXY` |
| `NET_PROXY_TUNNEL` | CONNECT 失败，或隧道建立后 TLS 握手失败、被断开（#509） | `PROXY` |
| `NET_DNS` | 域名解析失败 | `CONNECTION` |
| `NET_CONNECT` | 直连时连接失败 | `CONNECTION` |
| `NET_TIMEOUT` | 连接、读或整体超时 | `CONNECTION` / `PROXY` |
| `NET_TLS` | 直连时证书或握手失败 | `CONNECTION` |
| `NET_HTTP_STATUS` | 4xx / 5xx（412 除外），`context.http_status` | — |
| `NET_REDIRECT_BLOCKED` | 跳转目标不在站内白名单中（R5 §6.2 第 5 项） | — |
| `NET_SIGNING_KEYS_UNAVAILABLE` | 取不到 wbi 签名密钥（R2 §3.4） | — |
| `NET_API_CODE` | 接口返回了没有归类的业务错误码，`context.api_code`、`context.api_message` 原样带上 | — |

- 所有 `NET_*` 的 `context` 都带 `via_proxy` 与 `proxy_mode`（禁用 / 系统 / 手动，不带地址中的用户名和密码）。经代理时的连接层失败一律归到 `NET_PROXY_*`，沿用 2.x 的判断。
- 业务码的映射集中在 `crates/api/src/net/error.rs` 的 `classify_code`：`-101` → `AUTH_REQUIRED`、`-111` → `AUTH_EXPIRED`、`-403` → `AUTH_PERMISSION`、`-404` / `62002` / `62004` / `62012` → `RES_NOT_FOUND`、`-10403` → `RES_REGION_LOCKED`、`-412` 与 HTTP 412 → `RISK_412`（不重试）；`-352` 先刷新风控参数再重试 1 次，仍失败报 `RISK_352`，带 `v_voucher` 时报 `RISK_CAPTCHA_REQUIRED`；`-509` / `-799` 退避后重试；`-500` / `-504` 指数退避重试（有意差异 D1）；其余非 0 的码报 `NET_API_CODE`。

### 事件的 seq（第 4 节）

- **seq 由流维护**：每个解析会话一条流（`scope.session_id`），会话以外的事件（登录、通知）共用一条全局流；seq 在流内单调递增。按种类过滤时 seq 允许有空洞，但不会重复、不会倒退。
- **先取快照，再接增量**：`parse.session_snapshot` 返回会话当前的 seq；`subscribe(filter, from_seq)` 先补发缓冲区中比 `from_seq` 新的事件，再接实时事件。发布与订阅在同一把锁下完成，补发与实时之间不缺不重。
- 每条流保留最近 1024 条事件的环形缓冲；`from_seq` 已经掉出缓冲区，或订阅者落后太多时，订阅者收到 `system.resync`，应重新取快照。
- 新增事件种类：`parse.target_located` / `parse.target_pending` / `parse.target_unresolvable`、`parse.session_dormant` / `parse.session_closed`、`system.resync`（契约快照已更新）。

### 风控的作用范围（Q5）

- 任一请求遇到 HTTP 412 或 `-412` 时，app 进入全局的"风控暂停"状态：**所有会话**的自动翻页、自动展开都暂停，并发出一条 sticky 的 `notice`（`{"code": "RISK_412", "sticky": true}`）。
- 用户手动发起的操作（重试、新解析）照常放行，不做自动重试；手动操作成功后状态清除。没有冷却计时器。

## P3 落地的细节【已定·P3，2026-11-30】

本节记录 P3 实现时定下的细节，不改动上文的结论（先例：本 ADR 的"P2 落地的细节"一节）。依据：P3 执行清单 Q2、Q4、Q12、Q13、Q15。

### 用例（第 2 节）

| 用例 | `App` 方法 | 类型 | 说明 |
|---|---|---|---|
| `task.create(session, nodes, options)` | `task_create` | Command | 每个节点一个任务；固化偏好（不固化 qn）、命名规则快照、附加内容选项、条目与元数据快照；查重第 1 检查点（只有"跳过"策略在这里生效） |
| `task.pause / resume / cancel / retry / remove` | `task_pause` / `task_resume` / `task_cancel` / `task_retry` / `task_remove` | Command | 批量；返回被拒绝的任务及原因（`ARG_INVALID`，`context.state`）；`remove` 只删记录，不删文件（D2） |
| `task.resolve_conflicts(decisions[])` | `task_resolve_conflicts` | Command | 回答 `awaiting_decision` 的查重问题，`answer.choice` 取 `DedupAction` 的代码 |
| `task.list(filter, sort, page)` / `task.get` / `task.counts` | `task_list` / `task_get` / `task_counts` | Query | 排序、筛选、键集分页都在 SQL 中完成；游标对调用方不透明 |
| `task.redownload` | — | — | **未单独实现**：对同一节点再次 `task.create`，由查重决定跳过 / 另存 / 新变体（草案 03 §6），从不删除已有文件 |
| `media.stream_options(session, nodes)` | `stream_options` | Query | 至多 4 个代表节点，会话内缓存 10 分钟（P2 推迟项） |
| `parse.explore_interactive(session, node)` | `explore_interactive` | Command，长操作 | 至多 500 个节点（P2 推迟项） |
| `library.lookup / item / list / roots` | `library_lookup` / `library_item` / `library_list` / `library_roots` | Query | `lookup` 1000 个键 11.5 ms（1 万条目 / 5 万文件，本机 release） |
| `library.check / verify_full / find_moved / adopt` | `library_check` / `library_verify_full` / `library_find_moved` / `library_adopt` | Command，长操作 | 进度与结束经 `operation.*` 事件 |
| `library.relocate_root`（两阶段）/ `undo_relocate` / `roots.rename` / `accept_changed` / `remove_records` / `reveal` | `library_relocate_preview` + `library_relocate_commit` / `library_undo_relocate` / `library_rename_root` / `library_accept_changed` / `library_remove_records` / `library_reveal` | Command | `remove_records` 默认只删记录；删文件默认进回收站，失败不降级（W8-2） |

- 任务服务在第一次使用时启动（`App::start` 是同步的，调度器需要运行时），之后常驻到 `App::shutdown`；`shutdown` 的退出协议依次处理任务服务与解析会话，共用时间预算。
- `library_remove_records` / `library_reveal` / `library_adopt` 目前返回 `bili23-library` 中的类型（`RemoveReport`、`RevealOutcome`、`AdoptReport`），P4 把它们纳入 CLI 契约前移到 domain（STATUS 第 4 节）。

### 事件（第 4 节）

| 事件 | 类别 | 载荷 |
|---|---|---|
| `task.created` | 状态迁移 | `{"items": [TaskTransition…]}`（`from` 为空） |
| `task.state_changed` | 状态迁移 | `{"items": [TaskTransition…]}`；`detail`：失败时 `{"error", "auto_retry_in_secs"?, "auto_retry_at_ms"?, "attempt"?}`，`completed_with_warnings` 时 `{"warnings": [...]}`，`awaiting_decision` 时为查重问题，`skipped` 时为原因 |
| `task.progress` | 进度 | `{"items": [TaskProgress…]}`（每任务至多 4 Hz，最后一个值必定送达） |
| `task.counts_changed` | 聚合值 | `{"counts": {...}}`（只含非 0 的状态） |
| `task.removed` / `task.queue_drained` | 状态迁移 / 通知 | `{"ids": [...]}` / `{}` |
| `library.item_changed` / `library.file_state_changed` / `library.root_reachability_changed` | 状态迁移 | 草案 03 §10 |
| `notice`（附加内容警告） | 通知 | `{"code", "context", "sticky": false}`，同类 60 秒内只发一次（#488） |

- 调度器按 tick（默认 250 ms）合并：状态迁移在一个事务中落盘、合并成一条事件；1600 个任务同时运行时每个 tick 至多 3 条（迁移、进度、计数），实测见 P3 报告。

### 新增错误码（第 6 节）

`IO_DATABASE`、`IO_DB_VERSION_TOO_NEW`、`IO_TRASH_UNSUPPORTED`、`MEDIA_COMPONENT_MISSING`、`LIB_RELOCATE_MISMATCH`、`LIB_NOT_FOUND`。`DL_ALL_CDN_FAILED` 的 `context.nodes` 列出全部节点（不截断），回退链失败时为 `context.stages`（每一步的节点诊断，R6 §2.5）。

## 文档核对注记（2026-12-01）

> 对照 P3 结束时的源码逐条核对后追加。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. **退出码**：`crates/domain/src/error.rs` 把 `ErrorCategory::Lib` 整类映射为 9，`LIB_NOT_FOUND`、`LIB_ROOT_UNREACHABLE`、`LIB_RELOCATE_MISMATCH` 也会返回"已存在"；第 6 节表中媒体库一行本身也把 `LIB_ROOT_UNREACHABLE` 与"9（去重命中）"放在一起。代码中没有任何地方产生 `LIB_DUPLICATE` 与 `DL_PARTIAL_FAILURE`，130 也没有错误码来源。已定，见文末"W21 的结论" a（P4-07）。
2. **DTO**："参数和返回值都是 domain 中的 DTO、都带 `schema_version`"与实现不符。`schema_version` 目前只在事件封套上；App 的公开签名中仍有 app 自己或其他 crate 的类型（例外清单见 P4-01）；用 `schemars` 导出 DTO 的 JSON Schema 需要先把它加入 domain 的 D1 白名单（P4-09）。
3. **对外 ID**：媒体库的 `file_id`、`root_id`、`variant_id` 是裸 `i64`，不是带前缀的字符串（P4-09）。
4. **用例**：第 2 节的 `config.*`、`system.*`、`naming.variables/preview/validate`、`notice.pending/dismiss` 在 App 上都还没有实现，也没有通知收件箱（P4-08）。媒体库用例与第 2 节草案的对应：`library.scan` / `library.status` 由 `library.check`、`library.lookup` / `library.item` 承担，`library.refresh_metadata` 属于 P6；实际名称见"P3 落地的细节"。
5. **同步方法**："方法都是 async"不准确，`App::start`、`config`、`paths`、`subscribe`、`risk_paused` 是同步的。
6. **事件**：`task.queue_drained` 在代码中属于状态类（`EventClass::State`），与第 4 节"通知"不一致（P5-19）；`seq` 按流维护（见"P2 落地的细节"），第 4 节"每个订阅中单调递增"以后者为准。
7. **风控**：412 的全局暂停目前只作用于解析的自动加载，取流与下载队列不看它，`-509` 的降速也没有接上（P4-14）。
8. **任务**：`task.create` 只接受已展开的 NodeId，不接受选择表达式（P4-10）；查重的配置键、非交互开关与"覆盖 / 替换"语义还没有落地（P4-11）。

## W21 的结论（已定·2026-12-01）

> 维护者按建议拍板（STATUS 第 3 节 W21，2026-12-01）。本节补充 P4 CLI 契约的细节，在 P4 实现；上文"文档核对注记"第 1～3、8 条中对应的出入以本节为准。

| # | 事项 | 结论 |
|---|---|---|
| a | 退出码与非交互 | 只有 `LIB_DUPLICATE` 映射为 9，其余 `LIB_*` 映射为 1（改 `ErrorCode::exit_code` 并更新契约快照）。6 与 9 由 CLI 按本次任务的汇总状态得出：有失败的任务为 6；没有失败、但有任务因查重被跳过且没有指定 `--on-exists` 时为 9。130 由 CLI 捕获中断后返回，不对应错误码。`--non-interactive` 时查重的"询问"按跳过处理（草案 03 §6.2）；退出码 4 只用于需要登录或需要用户完成验证的交互 |
| b | 契约格式 | `schema_version` 只放在事件封套与 CLI 的顶层输出上，单个 DTO 不带；把 `schemars` 加入 domain 的 D1 白名单（`xtask/deps-rules.toml` 的 `pure_data`，只用 derive，在 PR 中写明理由），DTO 的 JSON Schema 由它导出并用 `insta` 快照守护；媒体库的行 ID（`file_id`、`root_id`、`variant_id`）保持 `i64`，作为"对外 ID 都是带前缀的字符串"的例外；`CoreError` 的 JSON 以代码为准（`code, category, retryable, context, dev_message`），人类可读的文案由 CLI 按错误码生成 |
| c | `task.create` | 保持只接受**已展开**的 NodeId；"选择表达式 → 加载剩余页 → 展开 → 建任务"由调用方（CLI / GUI）编排；会话内重复的条目在 `task_create` 中按 SourceKey 去重（同一批中只建第一个） |


## P4 落地的细节【已定·P4，2026-12-01】

> 本节记录 P4 实现时定下的细节，不改动上文的结论（先例：本 ADR 的"P2 / P3 落地的细节"）。依据：P4 执行清单 Q1～Q15（[P4-checklist](../phases/P4-checklist.md)，维护者全部按建议确认）与"W21 的结论"。上文"文档核对注记"第 1～5、7、8 条在本阶段处理，处理结果如下。

### 契约类型（文档核对注记第 2 条，P4-01）

| 类型 | 去向 |
|---|---|
| `RemoveReport`、`RevealTarget`、`RevealOutcome`、`AdoptReport`、`FindMovedReport` | 移到 domain（`library.rs`），`bili23-library` 重新导出 |
| `AuthStatus`、`QrStart`、`SmsSent`、`Captcha`、`GeetestResult`、`SizeClass` | 移到 domain（新模块 `account.rs`）；`SizeClass` 的代码为 `small / medium / large`，缓存文件名的短名与 BFS 缩放后缀留在 api（`size_short`、`size_suffix`） |
| `TaskRejection`、`ConflictDecision`、`CreateOptions` | 移到 domain（`task.rs`）。`ConflictDecision` 由 `answer: Value` 改为 `choice: DedupAction` |
| `StreamSelection` | 移到 domain（`stream.rs`），store 的配置重新导出 |
| `App::paths()` | 返回 domain 的 `PathsView`（字符串路径与来源 `system / portable / override`） |
| `App::config()` | 改为 crate 内部；对外经 `config.*` |
| `App::bootstrap()` | 返回失败步骤的错误码列表，不再暴露 api 的 `BootstrapReport` |
| `start_tasks` / `create_tasks`、重新导出的 `DevTransport` / `MemorySecrets`、`AppOptions::transport` / `update_transport` / `library_ports` | 测试注入用，`#[doc(hidden)]`，不属于契约 |

- 契约 DTO 都派生 `JsonSchema`（`schemars` 已加入 D1 白名单）；`crates/domain/tests/contract_snapshots.rs` 的 `dto_schemas` 快照守护 39 个 DTO 的 schema。带前缀的 ID、`SourceKey`、`FileRole`、`ItemFlags` 的 schema 是带说明（ID 另带正则）的字符串。
- `TaskSummary` 新增 `final_path`、`outcome`（只增字段，带默认值）：CLI 汇总结果时要用。

### 新增用例

| 用例 | `App` 方法 | 说明 |
|---|---|---|
| `config.get / set / reset / schema / export` | `config_get` / `config_set` / `config_reset` / `config_schema` / `config_export` | 点分键 + JSON 值，键是否存在按配置的 JSON Schema 判断；`set` 经 serde 与 `Config::validate` 校验，写回只存与默认值不同的键并保留注释；结果 `ConfigChange` 带 `restart_required`。`reset` 整份重置时附加文件限定词保留（W4）。导出不含凭据（P4-03） |
| `system.version / doctor / check_update` | `system_version` / `system_doctor(offline)` / `system_check_update(manual)` | 诊断项的稳定代码：`ffmpeg`、`ffmpeg_components`、`ffprobe`、`dir_config`、`dir_data`、`dir_cache`、`dir_logs`、`secret_store`、`engine_lock`、`proxy`、`network`、`update`；结论 `ok / warn / fail / skipped`。检查更新走 verhub（见下） |
| `selection.prepare` | `prepare_selection(session, expr, load_cap)` | W21-c 的编排中 CLI 与 GUI 共用的一段：求值 → 表达式要求"全部"时加载剩余页 → 展开未展开的条目 → 再求值；返回的节点都已展开 |
| `task.run` | `task_run` | 放开派发并清除风控暂停（用户的手动操作） |
| — | `acquire_engine` / `engine_holder` / `ensure_tasks_mode(Manage \| Run)` | 引擎持有者锁与任务服务的运行方式（下节） |

- `naming.variables / preview / validate` 与通知收件箱 `notice.pending / dismiss` 没有 CLI 命令使用，留到 P5（推迟事项 P5-22）。
- `task.create` 返回 `CreateReport { tasks, duplicates }`：同一批中来源键相同的节点只建第一个（W21-c）。

### 引擎持有者锁与任务服务的运行方式（Plan 9.2；文档核对注记第 4 条之外的 P4-13）

- `<data>/engine.lock` 由 std 的 `File::try_lock` 加排他锁（三平台同一套代码，进程退出时由系统释放）；持有者的 PID、程序名、开始时间写在 `engine.lock.info`（Windows 的文件锁是强制锁，被锁的文件别的进程读不了）。新错误码 **`IO_ENGINE_BUSY`**（退出码 1，`context.pid / program / since_ms`）。
- 启动调度器、修改任务、修改媒体库（检查、校验、重定位、接受变更、删除记录、接管）之前取锁；只读查询（`task.list / get / counts`、`library.lookup / item / list / roots`、`config.*`、`system.*`）不取锁，任务库在没有任务服务时用独立连接只读打开。
- 任务服务分两种方式：`Manage`（只改状态，调度器暂停派发）与 `Run`（派发并运行）。`task.create` 以 `Run` 启动；`task.pause / cancel / remove / resolve_conflicts` 在没有任务服务时以 `Manage` 启动。调度器新增 `set_held`：暂停期间排队的任务保持排队、不改状态，运行中的任务照常完成。

### 风控对下载队列的作用（文档核对注记第 7 条，P4-14）

- HTTP 412 / `-412`：上文"P2 落地的细节"的全局风控暂停同时作用于下载队列——调度器停止派发新的取流，已经在下 CDN 字节的任务照常完成；取流时遇到 412 的任务进入 `failed`（`RISK_412`，不自动重试）。解除条件与解析相同：用户的手动操作（`task.resume / retry / run`、手动解析）成功后清除，没有冷却计时器。
- `-509` / `-799`：api 已退避 10 秒重试一次；app 收到 `RiskSignal::Throttled` 后开启 **60 秒降速窗口**（`ApiClient::slow_down`），窗口内 API 请求串行、相邻请求开始时间间隔不少于 1 秒，再次收到则顺延；只作用于解析与取流，不限制 CDN 下载。

### 查重（文档核对注记第 8 条，P4-11）

- 配置 `[library.dedup]`（`same_variant`、`other_variant`、`missing`、`unreachable`，值为 `DedupAction` 的代码），按 `DedupCase::allowed_actions` 校验：相同变体 `ask / skip / download_anyway / overwrite`；其他变体 `ask / skip / new_variant / replace`；缺失 `proceed / skip / find_first`；不可达 `ask / skip / download_anyway`。
- `CreateOptions.dedup` 覆盖配置，`non_interactive` 时"询问"按跳过处理；两项都固化进任务参数（`TaskSpec`）。第 1 检查点只在策略明确为"跳过"时生效（不因非交互把"询问"提前判为跳过）。
- **覆盖**：新产物合并完成后、改名到位之前，把相同变体的旧文件移入回收站并删除旧变体的记录，新产物改用旧主文件的基名；**替换**：新变体就位之后把其他变体移入回收站并删除记录（`Library::retire_variants`，只处理变体独占的文件）。回收站失败时不降级为永久删除，任务以 `completed_with_warnings` 结束，旧文件保留。
- CLI `--on-exists` 表达三种意图，套到会询问的各情形上（`DedupPolicy::on_exists`）：`skip`；`download_anyway` / `new_variant`（两份都留）；`overwrite` / `replace`（用新的替换旧的；不可达根目录无法替换，按两份都留）。
- `resolve_conflicts` 的回答不能是 `ask / proceed / find_first`（拒绝，`ARG_INVALID`）；回答不是该情形允许的动作时按跳过处理。
- 回答存进任务库（P5 起，`tasks.db` v2 的 `decision` 列）：暂停后继续、失败后重试、重开程序都沿用，不再问一遍；
  沿用的回答因情形变了而不再适用时，按策略重新判定（询问或执行），不按跳过处理。

### 退出码（"W21 的结论" a 的细化）

- 单个错误：`ErrorCode::exit_code`（只有 `LIB_DUPLICATE` 为 9，其余 `LIB_*` 为 1）。
- 批量（`download`、`task run / resume / retry`）：有失败的任务为 6——**但全部任务都失败、且各自错误的退出码相同时，用那个退出码**（例如唯一的任务合并失败为 7，取流被风控拦截为 5；这时并不是"部分失败"）；没有失败、但有任务因风控暂停没有运行为 5；都没有、但有任务因查重被跳过且没有指定 `--on-exists` 为 9；否则为 0。130 由中断得出。
- 【已定·2026-12-01】维护者确认按上述实现（W22）。规则在 `apps/cli/src/exit.rs` 的 `for_batch`，`apps/cli/tests/e2e.rs` 覆盖 6（部分失败）与 7、5（唯一的任务失败）。

### 检查更新（ADR-005 §4）

- verhub 的 HTTP API：`POST https://verhub.hanloth.cn/api/v1/public/scottsloan-bili23-downloader/versions/check-update`，请求体 `current_version`、`current_comparable_version`（语义化版本去掉预发布部分）、`include_preview`、`locale`（与 2.x `to_verhub_locale` 相同）。实现在 `crates/api/src/update.rs`；verhub 不是 B 站接口，不进接口目录。请求用独立的、不带 B 站 Cookie 的客户端，走应用的代理配置，不做事件采集。

### 日志（Plan 10.3，P4-12）

- `bili23_app::logging`：`tracing` 输出到 stderr 与 `AppPaths::logs` 下按天滚动的文件（`<前缀>.YYYY-MM-DD.log`，保留 14 个），写出前统一脱敏（Cookie 与认证头、`SESSDATA` / `bili_jct` / `refresh_token` / `access_key` / `w_rid` / `upsig` 等键值、地址中的用户名密码）；崩溃报告 `crash-<时间>.txt` 保留 10 份。环境变量 `BILI23_LOG` 覆盖级别。

### P4 合并后的补丁：CLI 易用性（2026-12-01）

以 2.x 老用户的视角复查 CLI 后补上（只增不改，DTO 快照随之更新）：

- **实际选中的流**：`ResolveOutcome::Ready` 增加 `selected`，取流阶段写入 domain 的 `SelectedStreams`（画质、编码、分辨率与帧率、音质、容器、预计大小；指定的画质 / 编码 / 音质没有被满足时给出 `wanted_*`；`preview_only`）。调度器把它带进此后各状态与完成时的 `TaskSummary.outcome.selected` 与 `TaskTransition.detail.selected`；完成有警告时与 `warnings` 并列。不另外请求取流接口。
- **`task.create`**：`CreateOptions.extras`（`ExtrasOverride`：弹幕格式、字幕与字幕格式、封面与封面格式、NFO、JSON 元数据、章节，只覆盖给出的项，按配置规则校验）；`CreateReport.reused`：同一来源键已有没有结束的任务（排队、运行中、暂停、失败、等待决定）时不新建，复用它（暂停的继续、失败的重试，沿用当时的选项与断点）。
- **输出目录**：`App::default_output_dir()`——配置 `download.default_dir`，没有设置时用系统的"下载"目录（`bili23_platform::paths::system_download_dir`），与配置说明一致。
- **`config.set`**：数组类的键接受逗号分隔的字符串。
- **封面格式**：新配置键 `extras.cover_format`（`jpg` / `png` / `webp` / `avif`，默认 `jpg`，与 2.x 的 `cover_type` 相同，经图片服务器的 `@.<格式>` 转换）。嵌入主文件总是用 jpg：另存的格式是 webp / avif 又要嵌入时，再取一次 jpg（`bili23_api::extras::fetch_cover`）。
- **展示辅助**：`App::display_date(ts)` 按 `naming.timezone` 显示日期（前端不能直接取本机时区，ADR-004 D6）。

## 文档核对注记（2026-12-01，P4 之后）

> 对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对后追加（U 轨道前的文档整理）。本节不改动上文已接受的结论，只记录实现与原文的出入、各追加节之间的先后；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. **契约快照的数量**："P4 落地的细节·契约类型"中"守护 39 个 DTO"：#564 新增 `ExtrasOverride`、`SelectedStreams`，现为 41 个（`crates/domain/tests/contract_snapshots.rs`）。
2. **`CreateReport`**："P4 落地的细节·新增用例"中"`task.create` 返回 `CreateReport { tasks, duplicates }`"：#564 之后另有 `reused`（见"P4 合并后的补丁"）。
3. **复用与查重的先后**："P3 落地的细节"说 `task.redownload` 是"对同一节点再次 `task.create`，由查重决定"；#564 之后，同一来源键只要还有没结束的任务（排队、取流、下载、后处理、登记、暂停、失败、等待决定），再次 `task.create` 就复用该任务，不新建、不经过查重，并沿用旧任务的选项与断点——本次给出的 `dedup`、`extras`、流偏好都不生效（`crates/app/src/pipeline.rs` 的 `unfinished_by_source`）。只有没有未结束的任务时，再次 `task.create` 才经过查重。
4. **同步方法**（上文"文档核对注记"第 5 条）：P4 的处理结论是"不需要等待的方法保持同步"（`crates/app/src/lib.rs` 模块注释），例如 `start`、`subscribe`、`risk_paused`、`acquire_engine`、`engine_holder`、`paths`、`system_version`、`default_output_dir`、`display_date`；`config()` 已改为 crate 内部。第 1 节"所有方法都是 async"以此为准。
5. **批量建任务不走 operation**：第 5 节把"批量创建任务"列为立即返回 `OperationId` 的长操作；实际 `task_create` 是同步 Command，直接返回 `CreateReport`。解析与媒体库检查仍返回 `OperationId`。
6. **退出码 4**："W21 的结论"a 中"4 只用于需要登录或需要用户完成验证的交互"：4 只对应 `AUTH_*`（例如非交互时的扫码登录）；人机验证 `RISK_CAPTCHA_REQUIRED` 属于风控类，退出码为 5（第 6 节表、`crates/domain/src/error.rs`）。
7. **W21-a 的批量规则**：以"P4 落地的细节·退出码"为准（W22 的细化：全部任务都失败且退出码相同时用那个退出码）。
8. **引擎锁的范围**："P4 落地的细节·引擎持有者锁"把 `config.*` 归为"只读查询"：`config.set / reset` 会写配置文件，只是不受引擎锁保护。不取锁的是只读查询，以及 `config.*`。
9. **用例表的补充**：`task.sync`（`App::task_sync`，调度器屏障：立即落盘并在事件发出后返回，CLI 在风控暂停时用它判断是否还有运行中的任务，P4 报告 F6）没有列进"新增用例"表。`stream_preference`、`config_path`、`ffmpeg`、`logs_dir`、`ensure_tasks`、`task_apply_limits` 是给前端用的辅助方法，不属于 Command / Query / Event 契约。
10. **封面嵌入的格式**："P4 合并后的补丁·封面格式"中"嵌入主文件总是用 jpg"：另存格式为 png 时嵌入的是同一份 png；只有另存格式为 webp / avif 时才按 jpg 再取一次（`crates/app/src/pipeline.rs` 的 `fetched_cover_ext` 与嵌入封面处）。3.x 因此不会把 avif 嵌入 MP4（推迟事项 DONE-33）。
11. **`config.set` 的逗号分隔**："P4 合并后的补丁"中"数组类的键接受逗号分隔的字符串"：只在键当前已有数组值时生效；未设置的可选数组键（`download.cdn_mirrors_cn / _ov`）会被当作字符串而校验失败（P5-26）。
12. **追加节的性质**："W21 的结论"b 实际修订了第 1 节"参数和返回值都带 `schema_version`"与第 3 节"对外 ID 都是带前缀的字符串"（媒体库行 ID 保持 `i64` 作为例外）。按 ADR README 的规则，W 项结论与本节一样以追加节记录，以追加节为准，不另开 ADR。

## CLI 易用性补丁第 2 轮（2026-12-01，对照 BBDown 的实测）

> 维护者让 AI 模拟真实用户，把 CLI 与 BBDown 对比后提出问题清单 B1～B24，执行清单经维护者确认（全部按建议）。本节记录其中改动 core 契约或行为的部分，细化上文"P4 合并后的补丁"与"文档核对注记（P4 之后）"第 3 条；以本节与源码为准。纯 CLI 的改动（帮助、文案、参数）见 `docs/cli.md`。

1. **复用与替换**（取代"P4 合并后的补丁"中"同一来源键已有没有结束的任务时复用它"与"文档核对注记（P4 之后）"第 3 条）：`task.create` 遇到同一来源键的未结束任务时，先比较两份任务参数的意图——输出目录、流偏好、流选择、附加内容、后处理、查重策略（`pipeline.rs` 的 `same_intent`，不比较命名快照与是否交互）。相同时复用（不新建，暂停的继续、失败的重试，沿用断点）；不同时**删除旧任务**（`task.remove`：清理它的临时文件、释放预留），按这次的选项新建并经过第 1 检查点。旧任务正在运行、删除被拒绝时退回复用。`CreateReport` 新增 `replaced`（被删除的旧任务，只增字段，带默认值）；DTO 快照随之更新。起因：#564 之后，用户第一次用错 `-o` 失败，之后改了 `-o`、`--quality`、`--codec` 再运行，旧任务被复用，新选项一个都不生效，只能 `task remove` 才能脱身（B1）。
2. **建任务前的预检**：`task.create` 在建任何任务之前检查输出目录（建出来，并在其中建、删一次 `.bili23-tmp` 确认能写；失败时报 `IO_*`，`context.field = "output_dir"`、`path` 为输出目录），流选择不是 `none` 时调用 `App::ffmpeg()`，找不到报 `MEDIA_FFMPEG_MISSING`（退出码 7）。此前两者都要到下载完成、合并之前才暴露，留下 `.part` 与一条排队的任务（B4、B5）。
3. **合并之后的最终路径与附带说明**：`bili23_download::TaskPipeline` 新增带默认实现的 `finished(id) -> Finished { final_path, notes }`，引擎在合并之后、登记之前调用：`final_path` 不为空时写回任务库（覆盖时新产物改用旧文件的基名，与取流时预留的 `名字 (1)` 不同；此前 `TaskSummary.final_path` 仍是 `名字 (1)`，B8）；`notes` 不为空时写进完成时的 `detail.notes`（稳定代码，不算警告，状态仍是 `completed`）。目前的代码：`no_subtitles`（要了字幕、条目没有字幕、取的过程没有出错）、`no_chapters`（同理，章节），B9。
4. **只下载附加内容**：流选择为 `none` 时，`post_process` 此前在取附加内容之前就返回，附加内容一项都不写（#564 的 `--streams none --danmaku ass` 实际没有产物；本轮读码发现）。现在照常取回、按预留的基名另存并登记，不运行 FFmpeg。
5. **BV 号本地校验**：`bili23_api::parse::video` 在请求之前用 `bvid_to_aid` 校验 BV 号，不合法时报 `ARG_INVALID_URL`，`context.reason = "bad_bvid"`、`bvid`（退出码 2）。此前请求接口后只得到 `-400 请求错误`（退出码 3），B10。
6. **FFmpeg 组件核对**：parser 没有运行期列表，只能从 configure 参数推断。此前只认 `--enable-parser=`，常规的完整构建（gyan essentials 等）不写这个参数，于是全部 parser 被报为缺失，`doctor` 显示"故障"而合并其实正常（B6）。现在只有带 `--disable-everything` 或 `--disable-parsers` 时才按 `--enable-parser=` 核对，否则视为默认全开、扣除 `--disable-parser=`（`bili23_media::components::missing_parsers`）。**更正**：P4 报告第 4 节第 8 条"系统 PATH 上的 FFmpeg 7.1.1 essentials 缺少组件"是这个误判，本机实测该构建具备清单中的全部组件。
7. **本次运行的并发数**：`AppOptions::max_concurrent_tasks`（1～10，CLI `--jobs`），只在内存中覆盖 `download.max_concurrent_tasks` 用于调度器的下载名额，不进 `Config`、不写回配置文件；默认值仍是 1（推迟事项 DONE-15）。
8. **临时覆盖不进配置文件**（P5-28 → DONE-34）："P4 落地的细节"中 `config.*` 读写的是内存中的配置，而 `AppOptions::proxy_override`（CLI `--proxy`）也覆盖在内存中的配置上，同一次运行里 `config set` 会把临时代理整份写回文件。现在 `App::start` 留下覆盖之前的代理配置，`config.get / set / reset / export` 都以去掉临时覆盖的配置（`App::saved_config`）为准，写回后再在内存中套上临时代理；`config get` 因此显示配置文件中的值，不显示 `--proxy`。
9. **残留的运行中状态**（复测反馈）：进程被强行结束后，任务库中的 `resolving / downloading / post_processing / registering` 要等下一次启动任务服务时才由启动恢复改回排队，在那之前只读查询一直显示"下载中"。现在 `task.list / get / counts` 在本进程没有任务服务、也没有任何进程持有引擎锁时（`App::stale_running`），按启动恢复的结果把这些状态显示为 `queued`，并在 `outcome` 中加 `interrupted: true`；按状态筛选时也按校正后的状态（问 `queued` 时包括它们，问运行中的状态时不返回）。只是查询时的校正，不写库（只读查询不取锁）。有进程持有锁时按库中原样返回。
10. **输出目录检查失败的退出码**：第 2 条的预检失败（`context.field = "output_dir"`）在 CLI 中按用法错误 2（`apps/cli/src/exit.rs` 的 `for_error`），不按 `IO_*` 的 1。

## 2.x 对齐注记（2026-12-04，2.x #569 / #544）

> 2.x 开发分支在冻结点之后的提交（porting-ledger 第 22～25 行）带来的契约变化。本节不改动上文已接受的结论；以本节与对应源码为准。

1. **配置键**：`download.cdn_area`、`download.cdn_mirrors_cn`、`download.cdn_mirrors_ov` 合并为 `download.cdn_mirrors`（不设置时用内置的 10 个镜像，国内在前、海外在后），与 2.x #569 取消地区选择一致（有意差异 D22 修订、D24）。3.x 尚未正式发布，旧键不迁移：配置文件中残留的旧键按未知键提示，不影响使用。配置的 JSON Schema 快照随之更新。上文第 11 条（P5-26）提到的可选数组键相应变为 `download.cdn_mirrors`。
2. **回退级别与候选层**：`bili23_download::fallback::FallbackStage` 的 `preferred_area / other_area` 改为 `original / mirror`（胜出节点是原始地址还是镜像，只在 core 内部使用）；候选层 `Tier` 的 `preferred / other` 合并为 `mirror`。`Tier` 会出现在 `DL_ALL_CDN_FAILED` 错误的 `context.nodes[].tier` 与 `context.stages[].nodes[].tier` 中，取值相应变为 `original` / `mirror`。
3. **CLI `download` 的未登录提示**（2.x #544）：要下载音视频流、且 nav 查得未登录时，开始前在标准错误提示一行；`--json` / `--jsonl` / `-q` 时不提示，不改变退出码与输出契约。GUI 的确认对话框见推迟事项 P5-30。

## P5 落地的细节（2026-12-23，通知收件箱）

> 第 2 节的 `notice.pending / dismiss` 与第 4 节"通知类"的实现。本节不改动上文已接受的结论；以本节与对应源码为准。

1. **负载**：`notice` 事件的负载与 `notice.pending` 的条目是同一个类型 `Notice`：`notice_id`（前缀 `ntc`）、`severity`（`info / warning / error`）、`code`、`context`、`scope`、`group_key`、`count`、`at_ms`、`sticky`。此前的 `code`、`context`、`sticky` 三个字段不变，其余是新增。R2 §2.1.1 提议的 `NoticeCode` 与 `error` 字段没有采用：现有的通知都能用 `ErrorCode` 加 `context` 表达。
2. **收件箱只在内存中**，最多 50 条，超出时丢掉最早的。通知说的是当前运行中的状况，下次启动会重新检查。
3. **合并**：收件箱中已有同一个 `group_key` 的通知时合并成一条，ID 不变、`count` 加一。
4. **移除**：新增事件 `notice.dismissed`（状态迁移类，负载 `{"notice_ids": […]}`）。用户关闭与 core 撤回都发这个事件；风控暂停解除时撤回 `RISK_412`。
5. **环境检查** `App::check_environment`：检查 FFmpeg 与默认保存位置，有问题时发 `error` 级的 sticky 通知，恢复后撤回；结果没有变化时不重复通知。由长期运行的宿主（GUI）启动后调用，之后 `config.set / reset` 改到相关的键时自动再查对应的一项。CLI 不调用，行为不变。

## P6 落地的细节（2026-12-23，媒体库 L2）

> 本节不改动上文已接受的结论；以本节与对应源码为准。行为见草案 03 文末"P6 补全的部分"。

1. **按作品查询**：`library.works`（分组、搜索、筛选、排序、分页都在 core）、`library.work`（一部作品的条目与共用文件）、`library.select`（把选中的作品或整个查询换成条目 ID，批量操作之前用）。`work_id` 是组的键；不属于任何组的条目，`work_id` 就是条目 ID。
2. **元数据**：`library.refresh`（长操作，结果 `RefreshReport`：已更新、重写与跳过的文件、没有取到的条目及原因、提前停止的原因）。来源经 `MetadataProvider`（`crates/library/src/metadata.rs`）接入，B 站是第一个实现。遇到 `RISK_*` 立即停止，连续 3 次连不上网络也停止，已完成的保留。
3. **媒体信息**：`library.media_info`（有缓存时不重读）。读取经 `MediaProbe` 接入；单个文件的错误放在它自己的 `error` 里，没有 ffprobe 时为 `MEDIA_FFMPEG_MISSING`，其他文件照常返回。
4. **文件夹**：`library.check_roots`（只看是否接入，变化由事件发出）、`library.remove_root`（只能移除没有文件记录的）。`RootView` 增加 `moved_to`（换盘符后的位置）。
5. **收编**：`AdoptReport` 增加 `damaged`（可能损坏的文件）与 `cancelled`；`library.adopt` 可以取消，已经读完的照常登记。
6. **任务**：`task.keep_streams`，合并失败的任务直接保留已下载的视频和音频。
7. **配置**：`library.watch`（默认 `true`）、`library.background_check`（默认 `false`），只由长期运行的宿主（GUI）执行，CLI 不启用。
8. **事件**：没有新增种类。监听与后台检查的结果照常以 `library.item_changed`、`library.file_state_changed`、`library.root_reachability_changed` 发出，`operation_id` 为空。

### P6 审查后修复（2026-12-24）

1. **移除时核对文件**：`library.remove_records` 带文件一起移除时，先检查文件夹是否接入、文件是否还是登记的那一个。不能删的条目连同记录一起保留，记在 `RemoveReport.failed`：没有接入，或者那个位置现在是另一块盘，为 `LIB_ROOT_UNREACHABLE`；内容不一致为新增的 `LIB_FILE_CHANGED`（`context.path`，退出码 1）。已经不在库中的条目也记在 `failed`（`LIB_NOT_FOUND`），不再让整个调用失败。
2. **新增用例**：`library.remove_preview`（作品数、条目数、文件数、其中完好的文件数，不碰磁盘）、`library.still_listed`（一组作品中哪些还符合查询条件，用来核对勾选）。`library.select` 跳过已经不在库中的作品。
3. **刷新元数据**：`RefreshReport` 增加 `files_failed`（没能写入的 NFO、JSON）；单个文件写不进去时继续，磁盘已满时停下，`stopped` 为 `DL_DISK_FULL`。风控暂停期间只有刷新的第一个请求照常发出、成功后解除暂停；之后每次请求前都检查，已暂停就停下，`stopped` 为 `RISK_412`。
4. **`task.keep_streams` 不查重**：不会跳过、询问，也不覆盖已有的版本。
5. **CLI**：`task resume / retry / keep-streams` 只输出一个 JSON 文档，被拒绝的任务在 `rejected` 中。
