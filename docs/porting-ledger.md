# Porting Ledger：2.x 修复 → 3.x 待办对照

| 项 | 内容 |
|---|---|
| 依据 | ADR-001 第 2 条：冻结点之后 2.x 的每一个修复，都要登记到这里，并对应一条 3.x 的待办或测试 |
| 冻结点 | 开发分支 `refactor/quality-baseline` @ `492b87eb`。v2.22.0 tag 打出后改为以 tag 为准，并补登 tag 之前新增的提交 |
| 起始范围 | `v2.21.0..492b87eb` 共 34 个提交，其中 `50594cd1` 是 v2.21.0 合入 main 的合并提交，不单独登记。这些提交都早于冻结点，不受 ADR-001 第 2 条约束，仍然全部登记，作为 3.x 的回归保护基线 |
| 状态取值 | `待实现`（3.x 尚未覆盖）/ `已覆盖`（3.x 已有对应测试，并注明测试位置）/ `不适用`（写明理由） |

## 登记规则

1. 2.x 每合入一个提交（包括 2.22.x 补丁），都在本表末尾追加一行。纯文档、纯 CI 的提交也要登记，状态可以写"不适用"。
2. 每一行都要指明 3.x 的归属（crate 或设计草案的章节）和验收方式：可以是一个具体的测试场景，也可以写"不适用 + 理由"。
3. 3.x 中对应的测试合入后，把状态改为"已覆盖"，并附上测试路径。
4. 3.0 发布前，本表不允许有"待实现"的行。

## 对照表（v2.21.0 → 冻结点）

| # | 2.x 提交 | issue / PR | 2.x 修复内容 | 3.x 归属 | 3.x 验收 / 测试 | 阶段 | 状态 |
|---|---|---|---|---|---|---|---|
| 1 | `d6c38fc2` | （PR #496 已关闭） | 命名规则中的时间变量没有默认格式，文件名里出现冒号，导致任务创建失败 | naming（草案 02 第 3、5 节） | 不带格式化器的时间变量，保存时直接校验失败；字段在格式化**之后**再清洗；黄金样例 `{t}` 与 `{t:%H:%M}` 转换后的输出与 2.22 一致 | P1 | 已覆盖（P1，PR #515）：`crates/naming/src/validate.rs` 与 `formatter.rs` 的严格校验（时间变量缺少 `date` 格式化器时保存失败）；`import_v2` 把不带格式的时间变量转写为 `date:YYYY-MM-DD HH_mm_ss`，与 2.22 逐字节一致（`crates/naming/tests/golden.rs`）。状态于 2026-12-01 补改 |
| 2 | `2f272e11` | — | 简繁译文的用语向 B 站官方网页靠齐 | 前端 i18n（ADR-008） | 不适用：3.x 的文案重新编写。2.22 的译文用语表作为 i18n 的参考词表 | P5 | 不适用 |
| 3 | `70c53532` | — | macOS 全屏时红绿灯按钮在悬浮标题栏两端来回跳动 | GUI（ADR-008） | 不适用于 Qt 的实现。macOS 全屏与标题栏行为纳入 U2 spike 和发布前人工走查清单（Plan 9.4） | U2 / P5 | 不适用 |
| 4 | `24edc4bd` | — | 已完成任务很多时，下载列表排序卡顿，改为在源模型中排序 | app / store（`task.list`） | 排序和筛选在 SQLite 中完成，并建立索引；1 万条已完成记录时，排序响应满足 P5 的性能预算 | P3 / P5 | 已覆盖（P3 B1）：排序、筛选、键集分页都在 SQL 中完成，建了状态、完成时间、标题的索引；`crates/download/tests/task_list.rs` 的 `keyset_pages_cover_everything_once_in_order`、`first_page_of_10k_completed_is_fast`；本机 release 首批 100 条：1 万条 0.32 ms、10 万条 0.33 ms（`first_page_scaling`，2.22 为 2.38 ms）。界面的性能预算在 P5 复测 |
| 5 | `116eecb1` | （PR #482 的思路） | 已完成列表改为滚动到底时按需从数据库分批读取 | app / store（`task.list(filter, page)`） | 分页查询使用键集分页（keyset），首屏加载时间与总记录数无关 | P3 / P5 | 已覆盖（P3 B1）：见第 4 行；首屏耗时与总量无关（1 万 / 10 万两档相同） |
| 6 | `ebf6cade` `1f116272` `d284ff0f` `05120a16` `376d5e37` | #498 / PR #500 | 合集视频的元数据（NFO、JSON）简介串用或错用其他视频的简介；JSON 加入标签；NFO 做 XML 转义 | media / api（草案 01 第 2 节的元数据快照） | 合集批量下载时，每个视频的简介、标签都正确，且与目标 bvid 一致；简介中含 `<`、`&` 时，NFO 仍是合法 XML（用 XML 解析器校验）。注意：`1f116272` 中"按下载记录刷新元数据"的功能已被 `d284ff0f` 回退，3.x 改由媒体库 L2 承接 | P3 | 已覆盖（P3 B7 / B9）：NFO 全部文本 XML 转义、用 XML 解析器校验含 `<`、`&` 的简介与标签（`crates/media/src/metadata.rs` 的 `ugc_json_and_nfo_escape_and_tags`）；合集条目按当前 bvid 重查简介、对不上就留空（`crates/api/src/extras.rs` 的 `failures_only_degrade`）；元数据按来源隔离并随任务固化（`TaskSpec.meta`）；端到端：`crates/app/tests/pipeline.rs` 的 `extras_tags_and_registration`（NFO 含 bili23 uniqueid、JSON 含 `source_key`） |
| 7 | `459113be` `d0f09abc` | PR #502 | 下载完成后校验完整性时，峰值内存降低 50% | download（integrity） | 整文件校验采用流式哈希，内存占用是常数；对 4GB 文件做校验时，峰值内存不超过 64MB | P3 | 已覆盖（P3 B5）：`crates/download/src/integrity.rs` 的流式 MD5（4 MiB 缓冲反复使用）；`crates/download/tests/md5_memory.rs` 用计数分配器断言 256 MiB 文件的堆内存新增 ≤ 8 MiB；4 GiB 本机实测新增 4096 KiB（`md5_4gib`） |
| 8 | `6e826d11` | #493 | MKV 嵌入的封面被封装成一条额外的视频轨 | media（FFmpeg 命令） | 输出 MKV 时，ffprobe 中没有多余的视频流，封面以附件（attachment）形式存在 | P3 | 已覆盖（P3 B2）：`crates/media/tests/ffmpeg_products.rs` 的测试 `ffmpeg_products_bundled` 中的场景 `cover_png_mkv`、`all_in_mkv`、`flv_parts_cover_mkv`（场景定义在 `crates/media/tests/common/mod.rs`；随包 FFmpeg 9.0.1；P3 时在 CI 三平台运行，ADR-009 起由本机 `cargo xtask pre-release` 运行，只覆盖本机平台） |
| 9 | `61102538` | #499 | 杜比视界视频输出 MKV 时合并失败 | media（FFmpeg 命令） | 用 DV 样本分别输出 MKV 和 MP4，都能成功，并保留 DV 配置信息（ffprobe 中可见 DOVI 配置） | P3 | 已覆盖（P3 B10，3.x 一侧）：真实 DV 样本（`BV1toByBiEaM`，Profile 5 + 全景声）经 3.x 流水线输出 MKV 与 MP4，都保留 DOVI 配置，MP4 为 `dvh1`（`fixtures/products/dv_{mkv,mp4}.json`）；与 2.22 产物的比对见 P3 报告 |
| 10 | `21829991` | #497（后半） | 批量解析属于合集的视频时，会把整个合集加入下载列表；批量解析的多条链接共用同一份剧集数据 | app / api（草案 01 第 4.1、5 节） | 批量模式使用 `TargetOnly`，只保留目标稿件（分P稿件保留全部分P）；各来源的元数据快照互相隔离；验收用例 BV1NhWk6xEgR、BV1XrHy6BERF | P2 | 已覆盖：`crates/app/tests/sessions.rs` 的 `batch_target_only_and_metadata_isolation`（模拟数据）与 `issue_497_with_recordings`（真实录制）；`crates/api/tests/parse_golden.rs` 的 `parse_batch_golden`（与 2.22 批量解析的黄金样例 `parse_batch/batch_497.anon` 逐条一致） |
| 11 | `28381ba5` | #488 | 字幕接口被风控拦截（412）时，已下载完成的任务被判为失败 | media / app（附加内容）；ADR-003（风控不重试） | 附加内容失败时只降级：主产物正常交付，任务状态为"完成（有警告）"；`RISK_*` 不重试；提示做节流（60 秒内同类提示只出现一次）；代码自身的异常不能被吞掉 | P3 | 已覆盖（P3 B7 / B9）：附加内容逐项获取、失败只记警告（`crates/api/src/extras.rs` 的 `failures_only_degrade`）；`RISK_*` 不重试；同类提示 60 秒节流（`throttle`）；`INTERNAL` 不吞掉（`internal_errors_propagate`）；端到端：`crates/app/tests/pipeline.rs` 的 `extras_tags_and_registration`（附加内容失败时任务为 `completed_with_warnings`、主产物照常） |
| 12 | `13aefc89` `97270e45` | #490 | 设置中可以调整 FFmpeg 同时合并的任务数（推荐保持 1）；修复"有关并行合并的说明"点击无反应 | download（调度器的合并名额） | 合并并行数默认为 1，可以配置；设置页附带说明（属于前端） | P3 / P5 | 已覆盖（P3 B6，core）：合并名额与下载名额分开计数，默认 1、可配置、运行中可调（`task_apply_limits`）；`crates/download/tests/engine.rs` 的 `happy_path_slots_events_and_persistence`（合并并发恒为 1）。设置页说明属于 P5 |
| 13 | `e3798dcf` | — | CHANGELOG 补漏 | — | 不适用：纯文档 | — | 不适用 |
| 14 | `61d244d5` | #498 相关 | 查询合集条目的简介失败时留空，不再让已下载完成的任务失败 | media / api | 获取元数据失败时，对应字段留空，并记录警告，任务不判为失败 | P3 | 已覆盖（P3 B7）：`crates/api/src/extras.rs` 的 `failures_only_degrade`（合集条目简介查不到时留空、记警告，其余附加内容照常） |
| 15 | `d98f76a5` | （PR #485 的思路） | 收藏夹列表的封面一直显示为占位图；未设置封面的收藏夹改为显示其中第一个视频的封面 | api / app（封面缓存，草案 01 第 7 节） | 收藏夹封面先查出真实 URL，再按 URL 缓存；未设置封面时回退为第一个视频的封面；空收藏夹也会查询封面 | P2 | 已覆盖：`crates/api/src/cover.rs` 的 `favorite_cover_fallbacks`（三种情况）；`crates/app/tests/sessions.rs` 的 `favorite_cover_and_thumbnail_cache` |
| 16 | `3631f23d` `2ab1de08` | PR #504 | 新增 macOS 应用签名与公证 | 发布流程（ADR-005） | 凭据已在 2026-11-28 实测可用。3.x 改为"先提交公证、再轮询结果"，并把公证超时和公证被拒分开处理 | P0 | 已覆盖（P0，PR #510）：`.github/workflows/release.yml` 的"提交公证（不等待）"与"轮询公证结果"两步；测试 tag `v3.0.0-alpha.0` 两种架构公证 Accepted（P0 报告 §2.3）。状态于 2026-12-01 补改 |
| 17 | `28df8b72` `1cc146a1` `bb50b776` | — | 登录 Cookie 与 MCP 令牌改为加密存储（DPAPI / Secret Service / Keychain）；导入导出配置时不再带登录态；非 Windows 平台上配置文件权限收紧为 0600 | platform（SecretStore、文件权限）/ store（配置导出），ADR-002 | 凭据只存在系统凭据库中（便携版存为 DPAPI 加密文件）；导出的配置中不含任何凭据字段；在非 Windows 平台上，配置文件和数据文件的权限为 0600（平台相关代码只能在 platform，ADR-004 D6）；系统凭据库不可用时明确报错并提示，不回落到明文文件（与 2.x 的降级不同，P1 清单 Q7） | P1 / P4 | 已覆盖：**凭据部分**（P1，PR #517）：`crates/platform/src/secret.rs` 的 `keyring_store_roundtrip`、`dpapi_file_roundtrip`（系统凭据库与 Windows 便携版 DPAPI 文件），Linux 没有 Secret Service 时明确报错、不回落到明文。**权限与导出已覆盖（P4）**：`crates/platform/src/perm.rs`（配置、`tasks.db` / `library.db` 及其 `-wal` / `-shm`、设备与会话状态、崩溃报告设为 0600，目录（含日志目录）0700，Windows 上为空操作；按天滚动的日志文件由 `tracing-appender` 创建，没有单独收紧，见推迟事项 P5-24）；`bili23_store::export_toml` 与 `bili23 config export`（去掉代理用户名与地址中的用户信息；代理地址本身不允许内嵌用户名密码）。测试：`perm::tests::unix_modes`（只在 Unix 上运行，macOS / Linux 真机核对见推迟事项 MAN-06）、`io::tests::export_strips_credentials`、`crates/app/tests/system.rs` |
| 18 | `fe86147e` | #507 | 只下载附加文件的任务，点"打开文件位置"时误报文件不存在 | library（草案 03 第 8 节第 5 条） | 定位按角色优先级进行，只把实际存在的文件交给文件管理器；`attachments_only` 变体也能定位 | P3 | 已覆盖（P3 B8）：`crates/library/tests/library.rs` 的 `attachments_only_reveal_and_embedded`（只下附加内容的变体能定位到附加文件、只交出存在的文件） |
| 19 | `27bd63cd` | #509 | 经代理下载时，隧道握手失败的连接永久占住连接池 | api / download（ADR-003） | 用假代理测试"CONNECT 成功、TLS 握手失败"的情况，连接池容量不减少；1600 个任务经代理连续运行 2 小时以上，不出现停摆 | P2 / P3 / 3.0 前 | 待实现（连接释放部分已覆盖）：`crates/api/tests/net.rs` 的 `proxy_tunnel_failures_do_not_leak`（原在 CI 三平台运行，ADR-009 起在本机运行）与 `proxy_tunnel_failures_long_run`（本机 2 小时，2026-11-30 通过，P2 报告第 2.4 节）；P3 的 `crates/download/tests/fetch.rs` 的 `connections_are_released` 与调度器 1600 任务测试（假 CDN）。3.x 的 1600 任务经代理 2 小时：P3 时维护者决定不跑（P3 报告 §2.4），2026-12-01 改为 3.0 发布前在本机跑一次（推迟事项总表 P6-05、MAN-03） |
| 20 | `43e88cd6` `a0c33641` `492b87eb` | #505 / PR #506 | 弹幕文件后缀可以自定义，也可以不加后缀 | naming（草案 02 第 6 节，产物组） | 弹幕限定词可以配置，也可以为空（为空时文件名是 `stem.ass`）；自定义值按文件名规则清洗；限定词不随界面语言改变 | P3 | 已覆盖（P1 / P3 B7）：`crates/naming/src/group.rs` 的 `names`（限定词为空时 `stem.ass`）、`qualifiers_do_not_follow_ui_language`、`custom_qualifiers_are_cleaned`（自定义值按文件名规则清洗） |
| 21 | `463d3249` `e02d8bb1` | — | CHANGELOG 补充 | — | 不适用：纯文档 | — | 不适用 |

> 提交范围参考 `git log --oneline v2.21.0..492b87eb`。上表中的合并提交（例如 `376d5e37`、`a0c33641`、`2ab1de08`）和它们包含的功能提交登记在同一行。

## 冻结点之后（2.22.x）

| # | 2.x 提交 | issue / PR | 2.x 修复内容 | 3.x 归属 | 3.x 验收 / 测试 | 阶段 | 状态 |
|---|---|---|---|---|---|---|---|
| — | （暂无） | | | | | | |

## 有意差异（3.x 有意与 2.x 行为不同的地方）

| # | 2.x 行为 | 3.x 行为 | 依据 | 状态 |
|---|---|---|---|---|
| D1 | 取流解析遇到 `-352` / `-412` / `-500` / `-504` / `-509` 时，3 秒后统一重试 1 次（`parse_worker.py:27-32`） | 按错误码分别处理：`-412` / HTTP 412 不重试；`-352` 先刷新风控参数再重试 1 次；`-509` 退避后重试 1 次；`-500` / `-504` 按指数退避重试，最多 2 次 | ADR-003、R5 第 1.3 节；测试：`crates/api/src/net/client.rs` 的 `http_412_is_not_retried`、`code_412_is_not_retried`、`code_352_refreshes_once_then_blocks`、`code_509_backs_off_once`、`server_errors_retry_twice`、`post_is_not_retried`、`connection_errors_retry_for_get` | 已定（P2 实现） |
| D2 | 已完成任务点"重新下载"时，会把成品当作临时文件删除（`manager.py:614-627`） | 不在用户未明确操作时删除任何文件 | 草案 03 第 8 节 | 已定 |
| D3 | 命名编号默认为 CONTINUOUS（跨解析全局递增，重启后归零） | 废弃 CONTINUOUS，改用 `batch_index` | 草案 02 第 4.2 节 | 已定 |
| D4 | 文件名冲突时可以选择 OVERWRITE | 不同条目之间不允许覆盖，一律整组改名 | 草案 02 第 6 节 | 已定 |
| D5 | 附加文件名中的限定词使用界面译文 | 限定词是固定的配置值，不随界面语言变化 | 草案 02 第 6 节 | 已定 |
| D6 | 文件名中的 Windows 保留名（`CON`、`NUL`、`COM1` 等）原样输出（黄金样例 `sanitize/windows_reserved_name`） | 在主名后追加 `_`（`CON` → `CON_`），三平台一致 | 草案 02 §5.3；P1 执行清单 Q4① | 已定（2026-11-29 维护者确认） |
| D7 | 路径段长度不设限（黄金样例 `sanitize/long_title`：300 个汉字原样输出，900 字节） | 单段不超过 255 字节且不超过 255 个 UTF-16 单元，超出时保留前部并追加 `…`；"兼容 260 路径"默认开启（W5） | 草案 02 §5.3；P1 执行清单 Q4①、W5 | 已定（2026-11-29 维护者确认） |
| D8 | 可选段可以跨多个目录层嵌套，例如 `<{a}/<{b}/>>{c}`、`<{a}/../>{b}`（黄金样例 `naming/case_opt_nested_*`、`naming/case_opt_dir_dotdot_literal`） | 3.x 的模型只支持单层的可选目录层（`<{x}/>`），`naming.import_v2` 对跨层写法报"不支持"，由用户手动改写；2.x 的内置预设都不受影响 | 草案 02 §2.1、§9.1 | 已定（2026-11-29 维护者确认） |
| D9 | 裸 ID 规则 `(?:BV\|bv\|AV\|av)(\w+)` 等没有词边界，普通单词也会被识别成链接，例如 `javascript` 被当成投稿（黄金样例 `url/e_word_with_av`） | 裸 ID（`BV…`、`av…`、`ep…`、`ss…`、`md…`、`au…`、`am…`）要求前后是词边界；其余 63 条链接的分类与 2.x 一致 | P1 执行清单第 5 项"风险" | 已定（2026-11-29 维护者确认） |
| D10 | 启动时无条件调用 ExClimbWuzhi：首次启动时这次调用早于 buvid3 到手，拿到 buvid3 后又调一次（`auth/cookie.py:22-26,57`，R5 第 6 组"启动顺序"） | 启动顺序固定为 spi → GenWebTicket → ExClimbWuzhi，只在拿到 buvid3 之后才调用 ExClimbWuzhi；spi 失败时跳过 | P2 清单第 3 项；测试：`crates/api/src/risk/manager.rs` 的 `bootstrap_fresh_then_cached`、`spi_failure_skips_exclimbwuzhi` | 已定（P2 清单确认） |
| D11 | 歌单只取第 1 页，最多 100 首（`parser/audio.py:73-74`） | 歌单分页取全 | P2 清单第 6 项；测试：`crates/api/src/parse/audio.rs` 的 `menu_fetches_all_pages`。真实的大歌单录制还没有（STATUS 第 4 节） | 已定（P2 清单确认） |
| D12 | 只有链接中含 `b23` 时才展开短链（`parse/worker.py:145-151`），`bili2233.cn` 的链接不展开，落到"未知的解析类型" | `b23.tv` 与 `bili2233.cn` 都展开，只跟随站内跳转（接口目录 P23、P23b） | R5 §6.2 第 5 项；`crates/api/src/parse/redirect.rs`；分类见黄金样例 `url/t_bili2233` | 已定（P2） |
| D13 | 合集按目标过滤（`target_episode_info`）后残留空的章节分组 | 过滤后移除空章节 | 草案 01 §8；测试：`crates/api/src/parse/video.rs` 的 `target_only_drops_empty_sections`，`crates/app/tests/sessions.rs` 的 `batch_target_only_and_metadata_isolation` | 已定（P2） |
| D14 | 课堂条目地址拼成 `/cheese/play/{ep_id}`（`episode/cheese.py:69`），网页打不开 | `/cheese/play/ep{ep_id}` | P3 清单 3.2 节第 1 条；`crates/api/src/parse/cheese.rs`；黄金样例 `parse/cheese.*` 按字段登记（`crates/api/tests/parse_golden.rs` 的 `apply_intended`） | 已定（P3） |
| D15 | 番剧首播时间按本机时区解释 `publish.pub_time`（`format/time.py:47-48`） | 按 UTC+8 解释成时刻，命名与元数据再按 W3 换算到系统本地时区 | P3 清单 3.2 节第 2 条；P2 已实现（`crates/api/src/parse/bangumi.rs` 的 `beijing_timestamp`），现有样例不产生差异 | 已定（P3 登记） |
| D16 | 课堂首播时间取序列化文本中第一处 `release_date`，依赖键的顺序（`episode/cheese.py:113-122`） | 取第一个有课时的章节中第一个课时的 `release_date`，没有章节时取顶层 `episodes` 的第一个 | P3 清单 3.2 节第 3 条；`crates/api/src/parse/cheese.rs` 的 `premiered_takes_first_episode_of_first_section`；现有样例不产生差异 | 已定（P3） |
| D17 | 未知的番剧 type：分类为 `None`，风格追加 `"Bilibili None"` | 分类为空串（"没有"），不追加风格；命名的可选段整段丢弃，NFO 不写对应的 `<genre>` | P3 清单 3.2 节第 4 条；`crates/api/src/parse/bangumi.rs` 的 `season_meta`；现有样例不产生差异 | 已定（P3） |
| D18 | UP 主空间条目的 `ep_id` 放的是稿件所属合集的 season_id（`episode/space.py:30`） | 投稿条目的 `ep_id` 为 0，合集 ID 放进新字段 `collection_id`（避免课程类空间条目被算成错误的 `bili:cheese:ep:` 来源键） | P3 清单 3.2 节第 6 条；`crates/api/src/parse/space.rs`；黄金样例 `parse/space.anon`、`parse/space_p2.anon` 按字段登记 | 已定（P3） |
| D19 | 收藏夹条目 aid 恒为 0，把资源 id（投稿即 aid）放进 `ep_id`（`episode/favlist.py:24-36`） | 投稿条目的 aid 为资源 id，`ep_id` 为 0；番剧条目 aid、`ep_id` 都为 0，二次解析后才知道剧集 | P3 清单 3.2 节第 7 条；`crates/api/src/parse/favlist.rs`；黄金样例 `parse/favlist.normal` 按字段登记 | 已定（P3） |
| D20 | 历史记录不填 aid（`history.oid` 对投稿而言就是 aid，但没有使用） | 投稿（`business == "archive"`）取 `history.oid` 作为 aid | P3 清单 3.2 节第 8 条；`crates/api/src/parse/history.rs`；黄金样例 `parse/history.normal` 按字段登记 | 已定（P3） |
| D21 | `space_owner_id` 是字符串（`space.py:84-87`） | 整数（不是数字时保留原文）；渲染到文件名时数字相同 | P3 清单 3.2 节第 9 条；`crates/api/src/parse/space.rs`；黄金样例 `parse/space.*` 按字段登记 | 已定（P3） |
| D22 | CDN 候选地址中"地区"决定的是候选**集合**：CN 时只用 8 个国内镜像改写，OV 时只用 2 个海外镜像改写（`util/network/cdn.py:66-103,163-184`、`util/common/config.py:255-309`）；首选地区的候选全部失败后不会改用另一地区（#486 的放大因素，R6 §2.2） | 地区只决定**顺序**：在 2.x 的候选（首选地区镜像 + 原始地址，顺序与 `prefer_cdn_server_provider` 的语义相同）之后，再追加另一地区的镜像改写作为最后一层（`CandidateKind::OtherAreaMirror`），不需要用户手动切换地区。去掉这一层后与 2.x 逐条一致 | R6 §2.5 第 1 条；P3 清单 Q5；`crates/api/src/cdn.rs` 的 `candidates`；黄金样例 `cdn/`（合成 7 个、真实取流响应 10 个）由 `crates/api/tests/p3_golden.rs` 的 `cdn_golden` 比对 | 已定（P3 B4） |
| D23 | 字幕 ASS 把含换行的字幕内容原样写进 `Dialogue` 行（`SubtitlesASS.generate`），ASS 解析器会把第二行当成一条格式错误的新行而丢弃 | 内容中的换行（`\r\n`、`\n`、`\r`）写成 ASS 的硬换行 `\N`；其余与 2.x 逐字节一致，srt / lrc / txt / json 不变 | P1 报告 §5；推迟事项 P4-05（拍板 #3）；`crates/media/src/subtitle.rs` 的 `ass_text`；黄金样例 `subtitle/` 中含换行的 3 个（`real_video_single.normal.ru`、`real_video_single.vip.ru`、`synthetic_ass`）登记在 `crates/media/tests/golden.rs` 的 `D23_CASES`，比对时把 `\N` 还原成换行后逐字节一致，并核对含换行的样例恰好是这 3 个 | 已定（P4） |
