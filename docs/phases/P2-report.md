# P2 阶段报告：网络与多会话解析

| 项 | 内容 |
|---|---|
| 阶段 | P2 网络与多会话解析 |
| 会话 | [P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0) |
| 起止 | 2026-11-29 ～ 2026-11-30 |
| 执行清单 | [P2-checklist.md](P2-checklist.md)（2026-11-29 确认；Q1～Q17、W6、W7 及第 3 节其余事项全部按建议，Q17 取默认；之后你授权本阶段的代码 PR"推送、建 PR、CI 绿后合并"不再逐个询问，联网录制与冒烟在 2026-11-30 单独授权） |
| 结论 | **P2 完成**。Plan 8.1 的四条验收标准全部满足（第 2 节）。清单中有三项功能没有落地，经你同意推迟（第 3、4 节） |

## 1. 完成了什么

| # | 清单项 | PR | 结果 |
|---|---|---|---|
| 0～2 | 开工准备、api 网络层、接口目录 | [#522](https://github.com/ScottSloan/Bili23-Downloader/pull/522)（`5df1e69`） | `Transport` 抽象（reqwest 实现、回放实现，parser 与重试都在它之上）；API / 下载 / 探测三个客户端连接池隔离；超时；D1 的按错误码重试；代理（禁用 / 跟随系统 / 手动 HTTP，代理密码走凭据库）；`CookieStore`；全局并发 4；`NET_*` 细分与业务码映射；站内跳转白名单。接口目录 `endpoints.rs` 登记 47 条端点，`cargo xtask check-endpoints` 进 CI 的 lint job。#509 假代理测试 |
| 3～4 | 风控与 wbi 密钥、登录状态机 | [#523](https://github.com/ScottSloan/Bili23-Downloader/pull/523)（`dbc6f87`） | buvid_fp、bili_ticket（有效期按响应的 `created_at + ttl`）、ExClimbWuzhi、`_uuid` / `b_lsid`；`RiskManager` 的启动顺序 spi → GenWebTicket → ExClimbWuzhi（D10）；wbi 密钥只放内存，6 小时过期，强制刷新 30 秒节流且单飞，nav 失败时用 ticket 附带的密钥兜底。登录：扫码、极验 challenge、短信、Cookie 导入（请求头与 Netscape 两种格式）、登出，凭据经 `CredentialVault` 持久化 |
| 5 | 录制回放与规范化树 | [#524](https://github.com/ScottSloan/Bili23-Downloader/pull/524)（`15e3034`） | `ReplayTransport`（请求键算法与 golden-export 逐项一致，用全部录制文件验证）；`NormTree v1` 及 2.x / 3.x 两个转换与结构化 diff；golden-export 新增 `fetch` 子命令与 `--samples` / `--store` / `--out` 选项 |
| 6～7 | 全部 parser 与 5 种取流 | [#526](https://github.com/ScottSloan/Bili23-Downloader/pull/526)（`8f51fc7`） | 13 类链接的 parser（短链只跟随站内跳转、`md` 换 season、活动页、列表播放页的 sid 判定）；5 种取流整理成"可选流"DTO，DRM 内容一律返回 `RES_DRM_PROTECTED`（R3）；BV↔AV 换算 |
| 8～9 | `bili23-app` 与 `bili23 dev` | [#527](https://github.com/ScottSloan/Bili23-Downloader/pull/527)（`6d392c3`） | 新 crate `bili23-app`：多会话、每会话独立的 seq 与 1024 条环形缓冲、稳定 NodeId、目标定位、批量 `TargetOnly`、选择表达式、风控全局暂停（Q5）、休眠与恢复（W6）、登录接入凭据库、封面缓存（BFS 后缀、LRU 256 MB）。`bili23 dev parse / net-probe / login`（feature `dev`）；`cargo xtask diff`、`cargo xtask smoke --live` |
| 10 | 补录与真实冒烟 | [#528](https://github.com/ScottSloan/Bili23-Downloader/pull/528)（`ad5dfd7`）、[#529](https://github.com/ScottSloan/Bili23-Downloader/pull/529)（`6f13510`）、[#530](https://github.com/ScottSloan/Bili23-Downloader/pull/530)（`f14709f`） | 补录 #497 验收用例、列表第 2 页与批量解析；2 小时代理泄漏压测；真实冒烟 2.22 与 3.x 各一次（HTTP/1.1、HTTP/2）。#528 修正了长跑压测自身耗尽临时端口的问题，#530 修正了冒烟输出中测试账号 mid 未脱敏的问题 |
| 11 | 收尾 | 本 PR | 本报告、STATUS、porting-ledger、ADR-006 补充一节、草案 01 v0.3、R5 回填 |

## 2. 验收结果（Plan 8.1 P2 行）

### 2.1 录制回放全绿

| 类别 | 样例数 | 结果 | 测试 |
|---|---:|---|---|
| `parse` | 34 | 全部一致，没有登记差异 | `crates/api/tests/parse_golden.rs` |
| `parse_batch`（第 10 项新增） | 1 | 一致：3.x 按 `TargetOnly` 逐条解析，与 2.x 批量解析的 4 个条目逐个相同 | 同上，`parse_batch_golden` |
| `streams` | 13 | 全部一致（`cheese` 的 3 个失败样例比对错误类别） | `crates/api/tests/streams_golden.rs` |
| `risk` | 14 | 全部通过（`uuid_b_lsid_format` 按生成规则校验格式，见第 5 节） | `crates/api/tests/risk_golden.rs` |
| CLI 回放路径 | 29 | `bili23 dev parse --replay` 的输出经 `cargo xtask diff` 与黄金样例比对，29/29 一致（第 10 项补录之前的全部样例） | #527 中的手工核对；`xtask/src/diff.rs` 的测试 |

第 10 项补录了 6 个样例（全部是 anon 身份的公开内容）：BV1NhWk6xEgR、BV1XrHy6BERF 的单链接解析和批量解析，合集第 2 页，目标在合集第 2 页的列表播放页，UP 主空间第 2 页。新增 5 个录制文件；原有黄金样例重新导出后逐字节不变；`verify` 0 个问题。回放过程中 3.x 没有缺失的请求，所以不需要 `fetch` 补录。

### 2.2 真实冒烟与 2.22 一致 95% 以上

【事实】2026-11-30 同一天内，2.22 与 3.x 各按 `tools/golden-export/smoke.toml` 联网解析一次（82 条链接、92 个"链接 × 身份"样例：anon 78、normal 9、vip 5），由 `cargo xtask diff` 转成规范化树后逐条比对。请求之间间隔 3 秒，风控即停。输出在本机 `.cache/smoke-20261130/`，不进仓库。

| 轮次 | 一致 | 说明 |
|---|---|---|
| HTTP/1.1 第一轮 | 84 / 92（91.3%） | 两类差异，都不是 3.x 的解析缺陷，见下表 |
| 对风控中止的 8 条单独重跑（2.22 与 3.x 各一次） | 8 / 8 | 清单第 10 项"风险②"允许对出问题的链接单独重跑确认 |
| **HTTP/1.1 合计** | **92 / 92（100%）** | 第一轮原始结果保留在 `.cache/smoke-20261130/first/` |
| **HTTP/2** | **92 / 92（100%）** | 一次跑完，没有遇到风控 |

差异逐条归类：

| 类别 | 条数 | 内容 | 处理 |
|---|---:|---|---|
| 有意差异 | 0 | D10、歌单取全、bili2233 短链、空章节移除在本次冒烟的链接中都没有造成差异 | — |
| 2.x 缺陷 | 0 | — | — |
| 3.x 解析缺陷 | 0 | — | — |
| 工具缺陷 | 1 个样例（7 处） | `favlist.normal` 的 `favorites_owner_id`：2.22 一侧的录制已把测试账号 mid 脱敏为占位符，3.x 的输出写的是真实 mid | #530：`bili23 dev parse` 输出前做同样的脱敏。本机 `.cache` 中含真实 mid 的 2 个文件已删除，normal、vip 重跑后一致；复查冒烟目录没有残留 |
| 风控 / 环境 | 8 个样例 | anon 的每周必看第 3～10 期：3.x 在第 3 期遇到 `-352` 后按"风控即停"停下，第 4～10 期没有请求。同一轮中 2.22 的第 6～10 期也是 `-352` | 单独重跑，两边都成功且一致 |

【事实】本次遇到的 `-352` 响应只有 `{"code": -352, "message": "-352"}`，不带 `data`，也就没有 `v_voucher`。

**HTTP/2 的默认值（Q4）**：【推断】用每个结果文件的写入时间间隔减去 3 秒的固定间隔，估算单条链接的耗时（81 条，不含重跑的那 8 条）：HTTP/1.1 中位数 0.143 秒、合计 14.1 秒；HTTP/2 中位数 0.138 秒、合计 13.2 秒，快约 4～7%，没有新增错误。没达到 Q4 定的"快 20% 以上"，**API 客户端默认保持 HTTP/1.1**，配置项 `network.http2` 保留。`api.bilibili.com`、`www.bilibili.com` 在 ALPN 中都选 h2，所以 HTTP/2 这一轮应当确实走了 h2（3.x 一侧没有记录协商结果）。

### 2.3 多会话并发解析互不干扰

`crates/app/tests/sessions.rs`（11 个测试）全部通过：

- 两个会话并发解析不同来源，回放传输层注入随机延迟，重复 30 轮：每个订阅只收到自己会话的事件；快照的 seq 与之后的增量之间不缺不重；关闭一个会话不影响另一个；`from_seq` 掉出缓冲区时收到 `Resync`；
- 批量 `TargetOnly` 与元数据隔离（#498 / `21829991`）；单链接定位（#497 前半）；目标在后续页时自动加载定位、跨页序号连续、选择表达式（#489）；
- 一个会话遇到 412，其他会话的自动翻页也暂停，手动重试放行（Q5）；
- 休眠与恢复（W6）；二次解析后 NodeId 不变；收藏夹封面三种情况（`d98f76a5`）；Cookie 登录持久化与登出清空；
- 第 10 项新增 `issue_497_with_recordings`：用真实录制回放 #497 的三种情况。

### 2.4 #509 场景不泄漏连接

| 测试 | 结果 |
|---|---|
| `proxy_tunnel_failures_do_not_leak`（CI 三平台） | 通过。三种故障：CONNECT 返回 200 后立即断开、返回乱码、一直不响应 |
| `proxy_tunnel_failures_long_run`（本机 2 小时，`#[ignore]`） | **通过**：120 分钟 1018 轮，每轮结束时假代理一侧仍开着的连接数都归零，之后对正常服务的请求成功 |

【事实】第一次 2 小时运行在约 50 分钟时报 `os error 10048`（端口被占用）。复跑 3 分钟时每 20 秒采样一次：`ESTABLISHED` 稳定在 100～110 条，`TIME_WAIT` 涨到约 2 万条，超过了 Windows 默认 16384 个临时端口的上限，原因是测试每轮新建约 340 条连接、建得太快。#528 在每轮之间加了 5 秒间隔，之后的 2 小时运行通过。口径与清单第 1 项"风险②"一致：reqwest 不公开连接池状态，泄漏从假代理一侧观察连接是否被关闭，再加"之后的请求仍然成功"间接证明。

### 2.5 其他

| 项 | 结果 |
|---|---|
| CI | #522～#524、#526～#530 的 lint、三平台 test、coverage 全部通过 |
| 测试数量 | 默认 feature 下 296 个：api 118、app 25、domain 27、media 17、naming 48、platform 10、store 17、testkit 11、xtask 22、cli 1。另有 2 个 `#[ignore]`（#509 长跑、Linux Secret Service），以及 1 个只在开 `dev` 时运行（`account_mid_is_redacted`） |
| 覆盖率（`next` @ `6f13510` 的 CI） | domain 99.88%、naming 99.44%、**api 98.15%**、media 99.72%（以上门槛 80%）；store 97.46%、platform 80.44%、testkit 97.10%、**app 86.88%**（只统计） |
| 合规门禁 | `check-compliance` 错误 0；10 条 G2 警告都是取流与错误码中的 DRM 判断（`RES_DRM_PROTECTED`），按 R3 属于"拒绝"一侧 |
| 发布产物不含 `dev` | `help_lists_dev_only_with_feature` 在 CI（不开 `dev`）中断言 `--help` 没有 `dev`；本机 release 构建也核对过 |
| 性能对照：core 解析 1282 集（R7 §4 的 P2 项，收尾后补测） | **达成**。同一份录制、同样方法：3.x app 会话路径首次 0.042 s、之后中位数 0.039 s（2.22 为 0.095 s、0.049 s），进程峰值工作集 37.8 MB（2.22 为 98.4 MB）。详见 R7 第 5.1 节；测试 `crates/app/tests/perf.rs`（`#[ignore]`，本机手动运行） |
| 三平台代理实测 | Windows：去掉环境变量后，3.x 与 Python `urllib` 探测到的系统代理一致（都是本机的 HTTP 代理端口）。CI 三平台的环境变量部分通过。macOS / Linux 的系统设置部分没有实测（U2，推迟）。不支持 PAC（与 2.x 相同） |

## 3. 偏离计划的地方

| 偏离 | 原因 | 去向 |
|---|---|---|
| **互动视频的增量探查没有实现**（清单第 6 项的 `interactive` 模块，P02 + D02 的 graph_version；第 8 项的 `parse.explore_interactive`） | 解析到互动视频时，来源只标为"可以探查"，后续的探查没有做；录制中也没有互动视频的样例 | 经你同意推迟到 P3（STATUS 第 4 节） |
| **`parse.replace_source` 没有实现**（第 8 项） | 它用于修改关键词或筛选条件后替换来源，而列表筛选与排序在 3.1 的 backlog 中 | 经你同意随筛选 backlog 推迟（STATUS 第 4 节） |
| **app 层的 `media.stream_options` 没有实现**（第 7、8 项） | api 层的 5 种取流与"可选流"DTO 已完成；"代表条目的候选与回退"要和下载器的选流一起定 | 经你同意推迟到 P3（STATUS 第 4 节） |
| `bili23 dev parse --norm` 改为由 `cargo xtask diff` 做规范化 | `NormTree` 在 `bili23-testkit` 中，CLI 不能依赖测试辅助 crate（D4、T1）；CLI 输出 3.x 的解析结果，规范化放在 xtask | `apps/cli/src/dev.rs`、`xtask/src/diff.rs` |
| 第 8、9 项合成一个 PR（#527） | 两项共用 app 的开发接口，拆开反而不好审 | — |
| release 工作流没有加"`--help` 中没有 `dev`"的检查 | 改为 CI 中的测试 `help_lists_dev_only_with_feature`：CI 构建与发布构建一样不开 `dev`，每个 PR 都会检查，比只在发版时检查更早发现问题 | `apps/cli/src/main.rs` |
| T1 规则给 xtask 开了例外 | `cargo xtask diff` 需要 `bili23-testkit` 的 `NormTree`；xtask 不进任何产物 | `xtask/deps-rules.toml` 的 `allowed_dependents = ["xtask"]` |
| `check-deps` 修正：跳过 crate 对自身的依赖 | 带 feature 的自依赖（测试中打开 `replay`）被误报为 D5 | #522 |
| 收藏夹、历史记录条目的 aid 由 bvid 换算 | 第 3 节 SourceKey 的结论：只有 bvid 时在本地换算成 aid，键保持 `bili:ugc:{aid}` | `crates/api/src/bvid.rs` |
| 规范化树的字段以实现为准 | Q8 列的是建议字段；`NormTree v1` 实际包含标题、链接类型、分类、目标、分组（种类 + 标题 + 元数据）与条目的 20 余个字段，2.x 中没有对应概念的字段不进入 | `crates/testkit/src/norm.rs` |
| golden-export：批量解析的驱动、`pn`、新类别 `parse_batch` | #497 后半在 2.x 中走 `ProgressParseWorker` + `ParserType.BATCH`，不经过单链接的 `ParseWorker` | #529 |
| 录制的样例间隔由 2 秒改为 3 秒 | R5 §8.2 要求请求间隔 ≥ 3 秒 | `tools/golden-export/golden_export/record.py` |

## 4. 遗留问题

| 事项 | 去向 |
|---|---|
| 互动视频的增量探查、app 层的 `media.stream_options` | P3（STATUS 第 4 节） |
| `parse.replace_source` | 随列表筛选与排序 backlog（3.1） |
| 课堂取流、会员购课程的成功样例（U1：暂时没有可用课程） | 继续推迟（STATUS 第 4 节） |
| 补录时没找到合适样例的三项：超过 30 条的系列（第 2 页）、收藏夹第 2 页（测试账号收藏夹只有 7 条）、超过 100 首的公开歌单（歌单取全的真实录制） | 有合适链接时补录（STATUS 第 4 节）；这些分页与取全的逻辑已有模拟传输层的测试 |
| macOS / Linux 的系统代理实测（U2） | 推迟（STATUS 第 4 节） |
| 短信登录的真实流程（需要在 WebView 中完成极验） | P5（清单 Q12） |
| 真实扫码登录（U5，可选） | 没有做；扫码只有模拟服务器测试 |
| S02 的 `fnval` 与 v2 路径（U3，可选抓包） | 没有抓包，接口目录与 R5 保持"待核实"，取值沿用 2.x（必须等价） |
| parser 中发现的 2.x 缺陷 10 条（见第 5 节），P2 一律复刻 | 你决定 P3 生成文件名与元数据时统一定 |
| 多账号切换（Q2）、Web 端 Cookie 自动刷新（Q12） | backlog（3.0 之后） |
| 1600 任务经代理连续 2 小时（ledger 第 19 行的另一半） | P3（下载引擎就绪后），与 STATUS 第 4 节已有的性能基线推迟项一起做 |

## 5. 过程中的发现

**parser 中的 2.x 缺陷**（P2 按"必须等价"复刻，你决定 P3 再定；每条都有回放测试守护当前行为）：

1. 课堂条目地址少了 `ep`：2.x 拼 `/cheese/play/{ep_id}`（`episode/cheese.py:69`），网页实际是 `/cheese/play/ep{ep_id}`。
2. 番剧首播时间：2.x 按本机时区解释 `publish.pub_time`（`format/time.py:47-48`）；3.x 固定按 UTC+8 解释，与样例一致。
3. 课堂首播时间取序列化文本中第一处 `release_date`（`episode/cheese.py:113-122`），依赖键的顺序。
4. 未知的番剧 type：2.x 的分类为 `None`、风格为 `"Bilibili None"`；3.x 给空串。
5. 2.x 遇到格式不对的数据会崩溃（`pub_time` 格式错，缺少 series / styles / up_info），3.x 宽松处理。
6. 空间条目的 `ep_id` 放的是合集的 season_id（`episode/space.py:30`）。
7. 收藏夹条目 aid 为 0，`ep_id` 放的是资源 id，也就是 aid（`episode/favlist.py:24-36`）。
8. 历史记录不填 aid。
9. `space_owner_id` 是字符串（`space.py:84-87`）。
10. 缺少列表字段时 2.x 报 KeyError，3.x 按空列表处理。

取流（子代理报告，均按 2.x 复刻或已在报告中说明）：歌单分页取全（有意差异）；DRM 判断比 2.x 更严（R3）；自动画质的 qn、未知音质 id、未知 format、会员购课程的 timelength 的取法与 2.x 一致。

**其他**：

- 【事实】风控黄金样例 `uuid_b_lsid_format` 的 `_uuid_regex` 写错了（`[0-9A-F10]{8}`），2.x 自己生成的样本都不满足；3.x 的测试改为按生成规则逐段校验。
- 【事实】GenWebTicket 的响应带 `created_at` 与 `ttl`（录制中为 259200 秒），还附带 `nav.img` / `nav.sub`；3.x 按响应计算有效期，并把附带的密钥作为 nav 之外的兜底（R5 回填）。
- 【事实】字幕列表（D02 的 `subtitle.subtitles`）需要登录：两个带字幕的样例在 anon 下都返回空列表，normal、vip 分别返回 12 种和 1 种（AI 字幕）。
- 【事实】Windows 上连接本机未监听的端口要约 2 秒才被拒绝（SYN 重传），读超时也覆盖"等待响应头"的阶段，测试的超时按此放宽。
- 有意差异：D10（ExClimbWuzhi 只在拿到 buvid3 之后调用）、D11（歌单分页取全）、D12（bili2233.cn 短链）、D13（合集按目标过滤后移除空章节），登记在 porting-ledger。

本阶段 2.x 没有新的提交（HEAD 仍为 `492b87eb`），porting-ledger 的对照表没有新增行。

## 6. 工期

Plan 估算 6～8 周，实际 2 天。parser 由我搭骨架、写投稿解析，其余 12 类分给三个子代理并行实现，再由我合并核对；时间主要花在与 2.x 的结构逐项对齐，以及多会话事件模型的不变式测试上。

## 7. 给 P3 的提示

- **先做两件推迟过来的事**：app 层的 `media.stream_options`（与下载器的选流、回退一起设计，api 层的"可选流"DTO 已就绪，见 `crates/domain/src/stream.rs`）；互动视频的增量探查（需要联网补录一个互动视频样例：P02 + D02 的 graph_version）。
- **下载客户端**已经在 `crates/api/src/net/http.rs` 中按用途分开（`Purpose::Download`：固定 HTTP/1.1、`Accept-Encoding: identity`），P3 的下载引擎直接用它；#509 的另一半（1600 任务经代理 2 小时）在下载引擎就绪后做。
- **元数据快照**：`ParsedItem` 带的元数据（简介、标签等）在 app 中按来源隔离（#498 已有测试），P3 生成 NFO、JSON 时从 `node_detail` 取，不要再走全局表。
- **2.x 缺陷 10 条**（第 5 节）在 P3 生成文件名与元数据时统一定，定下来的改为有意差异并更新黄金样例的登记。
- **风控**：真实冒烟中 anon 的每周必看容易遇到 `-352`；R5 §8.2 的间隔与"风控即停"在 P3 的批量下载中同样适用。
- `cargo xtask smoke --live` 可以直接复用：`--identities`、`--skip-v2`、`--skip-v3`、`--http2`、`--dir`。输出中的测试账号 mid 已脱敏，但仍然不要把 `.cache/smoke-*` 中的内容贴到聊天或 PR 里。
