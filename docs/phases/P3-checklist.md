# P3 执行清单（下载、后处理与媒体库 L1）

> 状态：**已完成（2026-11-30）**，报告见 [P3-report](P3-report.md)。2026-11-30 确认：Q1～Q19、W8、2.x 缺陷 10 条及第 3 节其余事项**全部按建议**；Q19 按建议：本阶段代码与文档 PR 的"推送功能分支 + 建 PR + CI 全绿后合并"不再逐个询问，X2～X7（联网、测试 tag）逐项询问；X6 与第三次测试 tag 你决定不做。2026-11-30 起按新规则：`coverage`、`ffmpeg-products`、`library-realfs` 从 `ci.yml` 移到 `release.yml` 构建之前（Q9 的"是否设为必需检查"不再适用），收尾的文档与 CI 调整合成一个 PR（B11）。
> 依据：STATUS.md 第 6 节草案；Plan 8.1 P3 行与 6.1 回归项；P2-report 第 5、7 节；ADR-001～006；设计草案 02（§6 产物组、§7 求值时机）、03（媒体库 L1）；R3 §6.4、R6 §1.5 / §2.5、R7；porting-ledger 第 4～9、11、12、14、18～20 行与有意差异 D2、D4、D5；`tools/ffmpeg.lock.toml`。
> 编写日期：2026-11-30。会话：[P3：下载、后处理与媒体库 L1（Bili23 3.x）](claude://claude.ai/epitaxy/local_69d4b679-2fe8-4644-b469-686f6d256672)。

## 0. 现状核实【事实】

| 项 | 结果 |
|---|---|
| 本地仓库 | `next` @ `7d9a2102`（已拉取 #538，R7 第 2.6 节下载吞吐已合并），工作区干净 |
| 2.x 对照基准 | `refactor/quality-baseline` 仍为 `492b87eb`，冻结点之后没有新提交；`v2.22.0` tag 未打（E1 未发生），ledger 不需要补登 |
| 已有 crate | domain、naming、store（只有配置 v1 与 JSON 状态文件，**没有 SQLite**）、platform（只有路径、凭据、时区）、api（网络层、风控、登录、parser、取流）、media（只有纯函数：argv 构造、弹幕 XML/JSON、字幕各格式、章节 ffmetadata）、app（多解析会话）、testkit。**`bili23-download`、`bili23-library` 尚未建立**（ADR-004 §2 规定 P3 建） |
| 取流 | `crates/api/src/playurl/mod.rs` 的 `organize` 产出 `StreamInfo`（`crates/domain/src/stream.rs`），**按设计不含任何 URL**（文件头注释）；下载阶段需要另取候选地址 |
| 下载客户端 | `crates/api/src/net/http.rs` 已有 `Purpose::Download`（固定 HTTP/1.1、`Accept-Encoding: identity`，无整体超时）与 `Purpose::Probe`（连接 5 s、读 5 s、整体 10 s） |
| 配置 | `download.max_concurrent_tasks` 的默认值注释写着"待 P3 吞吐实测后定，暂沿用 2.x 的 1"；`postprocess.max_concurrent_ffmpeg` 默认 1（#490）；`naming.qualifiers` 已按 W4 落地 |
| FFmpeg 产物比对 | `crates/media/tests/ffmpeg_products.rs`（19 个场景，`#[ignore]`）要求 PATH 中是 **FFmpeg 7.1.1**，并用 lavfi + libx264 现场合成输入（320×240、3 秒） |
| 随包 FFmpeg | `tools/ffmpeg.lock.toml` 锁定 ffmpeg-build `v9.0.1-1`，五个平台；构建参数为 `--disable-everything` 加组件白名单，**没有 lavfi、没有编码器** |
| 发布工作流 | `release.yml` 第 101～102 行："P0 尚无 FFmpeg……P3 前补上"；CLI 已通过 `tauri.release.conf.json` 的 `externalBin: ["binaries/bili23"]` 随 GUI 分发 |
| 依赖规则 | `xtask/deps-rules.toml` 的 `adapters.allowed_edges = []`；覆盖率门槛：domain、naming、api、media ≥ 80% |
| 2.22 性能对照 | R7 §2.5：1640 任务经代理、并发 3、约 78 分钟完成、峰值工作集 457.6 MB；R7 §2.6：`BV1R1e4zKEh1` 单任务吞吐中位数 8.92 MB/s，进程 CPU 平均 12.5%，峰值工作集 268.6 MB |
| E4（#486 的 BV 号与日志） | 仍未拿到。按 R6 §2.5 用假 CDN 设计与验收，**不阻塞** |

### 0.1 读文档和代码时发现、会影响 P3 的问题

| # | 问题 | 依据 | 处理 |
|---|---|---|---|
| F1 | **D5 与新 crate 的协作方式没定**：download 需要 api 的下载 / 探测客户端与取流，download、library 都要读写 SQLite（store），library 需要卷识别、回收站、打开文件位置（platform）。`allowed_edges` 目前为空 | ADR-004 §2、§3 D5；`xtask/deps-rules.toml` | 见 Q1 |
| F2 | **随包 FFmpeg 不能合成测试输入**：`ffmpeg_products.rs` 依赖 lavfi 与 libx264，随包构建都没有；而且样例是 7.1.1 生成的，随包是 9.0.1，ffprobe 的个别字段可能不同 | `ffmpeg_products.rs:8-70`；锁定文件；E5 笔记第 6 节 | 见 Q9 |
| F3 | **`StreamInfo` 不含 URL**，P3 要新增"取候选地址"的接口，以及 2.x 的 CDN 镜像改写表与黑名单（`cdn.py:123-212`、`config.py:255-309`） | `stream.rs` 文件头；R6 §2.2 | 第 5 项 |
| F4 | **P3 的验收需要一个驱动程序**：1600 任务长测、吞吐对照、真实产物比对都要能从命令行批量建任务，但正式 CLI 在 P4 | Plan 8.1 P3/P4 行；ADR-004 D4 | 见 Q15：沿用 P2 的 `bili23 dev`（feature `dev`）加 `download` / `task` / `library` 子命令 |
| F5 | **峰值内存的比较口径**：2.22 的 457.6 MB 含 Qt GUI，3.x 在 P3 没有 GUI | R7 §2.5 | 见 Q16 |
| F6 | **2.22 的长测不满 2 小时**（78 分钟），而 P3 验收要求 3.x 连续 2 小时以上 | R7 §2.5；Plan 8.1 | 见 Q16：3.x 需要更多任务 |
| F7 | **2.x 的完整性校验**有两道：逐响应核对 Content-Range 与 ETag；完成后把整文件 MD5 与 ETag 比对（upos 节点的 ETag 就是 MD5，PCDN 不给就跳过） | 2.x `downloader/integrity.py:1-82` | 第 6 项照此实现，MD5 改为流式（ledger 第 7 行） |
| F8 | **弹幕 ASS** 在 2.x 有实现（`additional/file/danmaku_ass.py`，249 行），ADR-001 定为"仅参考" | P1 清单 Q9 | 第 8 项参照它移植布局算法，不做黄金比对 |
| F9 | 草案 03 §4 默认"文件监听仅本地盘开启"，但监听的价值主要在 L2 的媒体库界面；L1 的验收只需要按需检查 | 草案 03 §4、§11、§12 | 见 Q13 |
| F10 | 草案 03 第 9 节"接管已有文件"的识别规则与登记逻辑定在 L1，界面在 L2 | 草案 03 §9 | 第 9 项实现 `library.adopt` 的 core 部分 |

---

## 1. 阻塞项，以及需要你动手的事

**没有阻塞项。** 下面这些需要你参与，都不阻塞开工，按批次到达时再做：

| # | 事项 | 何时需要 | 说明 |
|---|---|---|---|
| U1 | 提供一个**公开的互动视频**链接（或同意我联网找一个） | 第 B4 批 | 用于补录 P02 + D02 的 `graph_version` 与互动视频的分支接口（P2 推迟项）；anon 身份即可 |
| U2 | 同意我用**大会员测试账号**在本机取一次 DV 流并合成产物 | 第 B7 批 | STATUS 第 4 节"DV 产物推迟到 P3"。原始媒体只放 `.cache/`，不入库；只把 ffprobe 规范化结果作为样例入库 |
| U3 | **真实产物比对的 2.22 一侧**：用隔离实例（`perf.py gui`）按清单下载约 10 个条目 | 第 B10 批 | 3.x 一侧由我跑；两边的产物经 `cargo xtask probe-diff` 比对流信息。清单与步骤我写进 `tools/perf-baseline/README.md` |
| U4 | **吞吐对照**：2.22 与 3.x 在同一时间段交替各下 3 次 `BV1R1e4zKEh1` | 第 B10 批 | R7 §2.6 的推断要求交替测量。2.22 需要操作 GUI，由你跑；3.x 一侧可以由你跑，也可以由我在你跑 2.22 的间隙跑（见 Q16） |
| U5 | **1600+ 任务经代理 2 小时**：你的本机 HTTP 代理端口 | 第 B10 批 | 见 Q16 |
| U6（可选） | 在 macOS / Linux 本机核对一次"移动盘拔出 → 无法访问" | P3 期间任意时间 | CI 中用 `subst` / `hdiutil` / loop 设备模拟（第 9 项）；真机核对可选 |
| U7（可选） | E4：继续向 #486 报告者要 BV 号与日志 | 任意时间 | 拿到后补一个真实回放用例，拿不到不影响验收 |

---

## 2. 需要你拍板的事项

| # | 事项 | 建议 | 涉及 |
|---|---|---|---|
| Q1 | **新 crate 的边界与 D5 的例外**（F1） | 新建 `bili23-download`、`bili23-library`。`allowed_edges` 登记三条，理由写进 `deps-rules.toml`：① `download → api`：复用 ADR-003 按用途隔离的下载 / 探测连接池和取流，不另起网络栈；② `download → store`、③ `library → store`：store 只提供通用的 SQLite 基础设施（单写者 actor、迁移、备份），各库的表结构与查询放在各自 crate 内。**platform 不开例外**：library 定义端口 trait（`VolumeProbe`、`Trash`、`Reveal`），由 app 用 platform 实现注入——这样三平台的"无法访问"也能用假实现做确定性测试。download 与 media 之间不直接依赖：download 的状态机只定义"后处理阶段"的 trait（`PostProcess`），app 用 media 实现它。依赖方向：app → {download, media, library, api, store, platform} | 第 1、6、7、9 项 |
| Q2 | **任务状态机** | 状态：`Queued` → `Resolving`（取流、选流、渲染最终路径、查重第 2 检查点）→ [`AwaitingDecision`] → `Downloading` → `PostProcessing`（合并、附加内容、写元数据标签）→ `Registering`（入库）→ `Completed` / `CompletedWithWarnings`；旁路 `Paused`、`Failed{code, retryable}`、`Cancelled`、`Skipped{reason}`（查重跳过）。每次状态迁移带 `generation`（沿用 2.x 的代际计数，防止旧 worker 回写），迁移规则写成表并做穷举测试；`Paused` 只能从 `Queued` / `Resolving` / `Downloading` 进入，`PostProcessing` 期间暂停推迟到阶段结束（2.x 合并中不可暂停）。Source trait 按 R3 §6.4 预留 L1～L14（长度可为 `None`、不可 Range、地址重解析、分段、Sink 背压、独立调度），**P3 只实现有限长度的 HTTP 源** | 第 6、7 项 |
| Q3 | **分片、续传与完整性**（ledger 第 7 行，F7） | 分片 4 MiB、单任务并发沿用 `download.connections_per_task`（默认 4）；每片写入 `.part` 文件的对应偏移，已写字节数在内存中合并，**每 2 秒或每片完成时**落盘到 `tasks.db`（ADR-003 §3"进度写入"）；续传时按已写字节发 Range。逐响应核对 Content-Range（起止与总长）和 ETag（形如 MD5 时与首个响应一致），不符的响应一个字节都不写。完成后若 ETag 是 MD5，**流式**计算 MD5 比对（4 MiB 块，`spawn_blocking`，可取消）：4 GB 文件峰值内存 ≤ 64 MB（测试断言）。MD5 不符：删掉该文件的 `.part` 重下一次，仍不符报 `DL_INTEGRITY` | 第 6 项 |
| Q4 | **选流**（P2 推迟的 `media.stream_options`） | `media.stream_options(session, node_ids)`：对传入的节点（GUI 传"代表条目"：每种内容类型取第一个选中的节点，最多 4 个）逐个取流，返回各自的 `StreamInfo` 和预计大小，结果在会话内缓存 10 分钟。**任务只固化偏好**（画质 / 编码 / 音质的优先级列表，或用户在代表条目上点选的具体值转成的优先级），不固化具体 `qn`；实际选流在每个任务的 `Resolving` 阶段按 2.x 的语义做（`video_info.py:143-169`、`audio_info.py`）：画质取优先级中第一个可用的，同画质内按编码优先级，音质同理。必须等价：用 P2 的 13 个 `streams` 黄金样例加 2.x 的选流函数导出新样例比对 | 第 5 项 |
| Q5 | **CDN 候选与回退**（#486，R6 §2.5，E4 未到） | 完全按 R6 §2.5 落地：① 地区只决定顺序：候选 = 过滤后的原始 URL + 首选地区镜像 + 另一地区镜像（末尾）；镜像表与黑名单移植 2.x（`config.py:255-309`、`cdn.py:123-155`），会员购课程不改写。② 回退链：首选地区 → 另一地区 → 重新请求一次 playurl → 同画质其他编码（配置 `download.fallback_other_codec`，默认开）→ `DL_ALL_CDN_FAILED`。**不自动降画质**。③ 失败分节点级 / 对象级 / 无结论三类，只有节点级计入 HostHealth（进程内存，连续 2 次失败冷却 180 s，只降优先级）。④ 判定放宽：200/206 且有 Content-Length 或 Content-Range 即可，只有明确的 `text/html`、`json` 才拒绝。⑤ 诊断：错误 context 列出全部节点与原因（URL 查询串脱敏）、地区、回退级别；成功时 info 日志记胜出节点。⑥ 探测：滑动窗口并发 4，HEAD，405 或拿不到大小改 `Range: bytes=0-0`。用假 CDN 跑 R6 的用例 A～D | 第 5、6 项 |
| Q6 | **调度、重试与限速** | 下载名额 `download.max_concurrent_tasks`、合并名额 `postprocess.max_concurrent_ffmpeg`（默认 1，#490）分开计数，合并期间不占下载名额。任务级自动重试沿用 2.x：只对网络类错误，退避 30 → 60 → 120 → 240 → 300 s 封顶，最多 `auto_retry_max_attempts` 次（默认 5），有进展时计数归零（`downloader.py:776-814`）；分片级重试 3 次（408/429/5xx、连接类错误）。限速用全局令牌桶，作用于全部点播任务。**`max_concurrent_tasks` 默认值**：P3 先保持 1，第 B10 批实测后在报告中给出建议，改默认值另行请你确认 | 第 7 项 |
| Q7 | **FFmpeg 运行** | media 新增 `runner`：`tokio::process` 启动，参数加 `-nostdin -progress pipe:1 -nostats`，按 `out_time_us` 报合并进度；看门狗：**连续 300 秒没有进度输出**判 `MEDIA_WATCHDOG`（沿用 2.x 的阈值，但以 progress 心跳为准）；取消时先发 `q`，2 秒后强杀；stderr 末尾 64 KB 进日志。FFmpeg 来源 BUNDLED / SYSTEM / CUSTOM（ADR-005 §3）：BUNDLED 在可执行文件同目录找 `ffmpeg[.exe]`（Tauri sidecar 安装后去掉 triple 后缀；便携版、CLI 压缩包同目录），开发与测试时用环境变量 `BILI23_FFMPEG_DIR` 或 `cargo xtask ffmpeg fetch` 下载到 `.cache/ffmpeg/<tag>/<target>/`。`system.doctor` 按"FFmpeg 组件需求清单"跑 `-hide_banner -muxers/-demuxers/-bsfs` 核对（#476 教训） | 第 2、3 项 |
| Q8 | **FFmpeg 组件需求清单** | 新建 `docs/ffmpeg-components.md`，内容与 ffmpeg-build 的 `components.txt` 一致，并约定双向同步；`cargo xtask ffmpeg check` 用随包 ffmpeg 核对清单，进 CI。不改 ffmpeg-build 仓库 | 第 2 项 |
| Q9 | **FFmpeg 产物比对进 CI**（F2） | 新增 CI job `ffmpeg-products`（三平台）：① 输入改为**入库的小文件**：用 FFmpeg 7.1.1 按现有 `make_inputs` 生成一次，放 `fixtures/ffmpeg-inputs/`（预计 < 1.5 MB，体积超 2 MB 时缩短时长）；② 用随包 ffmpeg 9.0.1（按锁定文件下载并校验 SHA-256，Actions 缓存）执行 3.x 的 argv；③ 用随包 ffprobe 读产物，规范化后与 `fixtures/golden/ffmpeg/` 比对。7.1.1 与 9.0.1 之间如有字段差异，逐条登记到 `fixtures/golden/ffmpeg-diffs.toml`（只允许"版本带来的字段表述差异"，编码、轨道数、封面附件、章节数、DV 配置不允许差异），并写进报告。原来的本机 7.1.1 测试保留。**这个 job 不设为 `next` 的必需检查**，跑稳两周后再提议加入 | 第 2 项 |
| Q10 | **元数据产物的格式**（ledger 第 6、11、14 行；R6 §1.5） | JSON：顶层 `schema_version`、`source_key`，`tags: string[]`、`tag_details[]`、`tags_status: ok/empty/unavailable`、`category{id, name?, id_v2?, name_v2?}`、`description`（缺失时输出空串）。NFO 按 Kodi / Jellyfin 规范（ADR-001 仅参考）：`<uniqueid type="bili23" default="false">{source_key}</uniqueid>` + bvid / ep_id / season_id；文本一律 XML 转义，测试用 XML 解析器校验含 `<`、`&` 的简介与标签。元数据从 `node_detail` 的按来源快照取（P2 提示），不走全局表。任何附加内容（弹幕、字幕、封面、NFO、JSON、章节）失败都只降级为 `CompletedWithWarnings`，`RISK_*` 不重试，同类提示 60 秒内只发一次；代码自身的 panic / 内部错误不吞掉（ledger 第 11 行） | 第 8 项 |
| Q11 | **最终路径与产物组**（草案 02 §6、§7） | 建任务时渲染预览路径；`Resolving` 阶段选定码流后渲染最终路径，通过 library 的"预留"做产物组冲突检测（不同 SourceKey 冲突 → 整组 `stem (1)`），此后不再改名，合并后不二次格式化。附加文件限定词取配置（W4、#505：留空为 `stem.ass`）。不同条目之间不覆盖（D4）。临时文件放在目标目录下的 `.bili23-tmp/<task_id>/`（同卷，最后原子重命名），任务删除时清理 | 第 7、8、9 项 |
| Q12 | **查重**（草案 03 §6） | 两个检查点照草案实现；默认策略按草案 §11（相同变体询问、其他变体询问、缺失时重新下载、根目录不可达时询问）。"询问"的任务进 `AwaitingDecision`，同批汇总，经 `task.resolve_conflicts(decisions[])` 一次回答；`--non-interactive` 时按跳过处理。"覆盖"= 先把旧文件移入回收站再写；**回收站失败就报错，不降级为永久删除**（D2 的延伸）。"重新下载"从不删除现有文件（D2） | 第 9 项 |
| Q13 | **媒体库 L1 在 P3 的实现范围**（F9、F10） | 实现：`library.lookup / item / list / check / verify_full / roots.list / roots.rename / relocate_root（两阶段）/ undo_relocate / find_moved / accept_changed / remove_records / reveal / adopt`，事件 `LibraryItemChanged`、`FileStateChanged`、`RootReachabilityChanged`。**文件监听（`notify`）与后台定期检查推迟到 P6**（L2 界面需要时再做），L1 只做按需检查与手动全量检查。快速哈希 xxh3-128（大小 + 首 / 中 / 尾各 1 MiB），完整哈希 BLAKE3。根目录检查超时 3 秒，在阻塞线程中做，超时即整根 Unreachable | 第 9 项 |
| Q14 | **`cache.db`**（STATUS 第 6 节第 3 项"一并考虑"） | **P3 不建**。P3 没有需要它的数据：封面缓存已用文件目录（P2 Q13），HostHealth 只放内存，`stream_options` 只在会话内缓存。等 P5 有了缩略图索引或界面状态缓存的需求再建 | 第 1 项 |
| Q15 | **验收用的驱动程序**（F4） | `bili23 dev download <链接…> [--select 表达式] [--quality …] [--proxy …] [--dir …]`、`bili23 dev task list/pause/resume/cancel`、`bili23 dev library lookup/check/reveal`，只在 feature `dev` 下编译（P2 已有"发布产物不含 `dev`"的测试）。`--jsonl` 逐行输出事件封套，供长测统计。正式的 `bili23 download` 等命令留在 P4 | 第 10 项 |
| Q16 | **性能对照的方法**（F5、F6；R7 §4） | ① **1600+ 任务 2 小时**：选一个投稿数 ≥ 2500 的公开 UP 主空间（或两个空间合并），画质最低档、并发 3、经你的本机 HTTP 代理，由我在本机用 `bili23 dev download` 连续跑满 2 小时以上（跑不满就继续加任务），`perf.py monitor` 每 2 秒采样 3.x 进程的工作集、句柄、线程、CPU；判定：不停摆（任意 5 分钟窗口内都有任务完成或有字节进账）、峰值工作集 ≤ 457.6 MB、ADR-006 的事件总频率不超上限且每个任务的最终状态都送达。下载的文件放 `.cache/`，结束后删除（预计需要 30～60 GB 空间，开跑前核对磁盘）。② **吞吐**：U4，交替各 3 次，比较中位数吞吐（不低于 2.22）与进程 CPU（不高于 2.22）；3.x 峰值工作集与 2.22 的 268.6 MB 比较。③ 口径：比较"完成同一件事的整个进程"，报告中写明 3.x 在 P3 没有 GUI，P5 加上 WebView 后重测（与 R7 §5.1 相同的处理） | 第 12 项 |
| Q17 | **真实产物比对**（"产物的流信息与 2.22 一致"） | 清单约 10 条，覆盖：AVC + AAC、HEVC + FLAC（Hi-Res）、AV1、杜比全景声（E-AC-3）、HDR、DV（U2）、只有 FLV 的老视频、音频区 m4a、番剧免费集、带章节的投稿，各按 MP4 与 MKV 两种容器（DV 两种都测，#499）。两边产物经 `cargo xtask probe-diff` 规范化（字段与 `ffmpeg_products.rs` 相同，外加 DOVI 配置与封面 disposition）后比对，差异逐条归类（有意差异 / 2.x 缺陷 / 3.x 缺陷 / 环境）。产物与 ffprobe 原始输出只放 `.cache/probe-<日期>/`，报告只写统计与差异类别 | 第 12 项 |
| Q18 | **覆盖率门槛** | `bili23-download`、`bili23-library` 设 80% 门槛（逻辑密集、可以用假 CDN 与假卷测）；media 新增的 runner 用随包 ffmpeg 在 CI 中测，media 的 80% 门槛不放松；store 的 SQLite 部分仍"只统计" | 第 1 项 |
| Q19 | **对外操作的授权方式** | 与 P2 相同：你在确认本清单时，一并授权本阶段代码与文档 PR 的"推送功能分支 + 建 PR + CI 全绿后合并"不再逐个询问；以下仍**逐项**问你：联网录制与下载（第 4、12 项）、推送测试 tag 触发发布工作流（第 3 项，需要你在 GitHub 上批准签名环境）、对 `next` 分支保护规则的任何修改 | 全部 |

---

## 3. 本阶段要定的事项

### 3.1 W8（草案 03 待定第 2、4、5 项）

| # | 事项 | 建议 |
|---|---|---|
| W8-1 | 媒体容器中 SourceKey 的标签名与写法 | 统一键名 `BILI23_SOURCE_KEY`，值为 SourceKey 的规范字符串。**MKV**：全局 SimpleTag（`-metadata BILI23_SOURCE_KEY=…`）。**MP4 / M4A**：`-movflags +use_metadata_tags` 写成 `mdta` 自由键；同时**不**占用 `comment`（留给用户与其他工具）。**MP3**：ID3 `TXXX:BILI23_SOURCE_KEY`。验证：随包 ffprobe 9.0.1 能读回（进 CI 的产物比对）；本机用 mpv、VLC、PotPlayer 打开不报错，Jellyfin / Kodi 刮削不受影响（我在本机能装的做，装不了的列为你可选的核对）。`use_metadata_tags` 如果在某个播放器上出问题，退回到只在 MKV 写标签、MP4 依靠 NFO / JSON，并在报告中说明 |
| W8-2 | Linux 回收站 | 用 `trash` crate（MIT，三平台：Windows 回收站、macOS 废纸篓、Linux freedesktop Trash 规范，含挂载点上的 `.Trash-$uid`），封装在 platform 的 `trash` 模块。不支持回收站的位置（多数网络盘、无 `.Trash` 权限的挂载点）返回 `IO_TRASH_UNSUPPORTED`，由调用方提示"改为永久删除 / 取消"，**不自动降级** |
| W8-3 | 媒体库数据库的备份 | 用 SQLite 在线备份 API（rusqlite `backup` feature）：每次 schema 迁移前自动备份 `library.db.v{旧版本}.{时间}.bak`；另外每周首次启动时滚动备份一份，保留最近 4 份，放数据目录 `backups/`。`tasks.db` 只做迁移前备份（过程数据，丢了可接受）。备份失败不阻止启动，只发 sticky 通知 |

### 3.2 parser 中发现的 2.x 缺陷 10 条（P2 报告第 5 节）

原则：**影响文件名或元数据的，改为正确行为并登记为有意差异**；2.x 会崩溃、没有产物可比的，3.x 保持宽松，只在报告中说明，不登记。改动后更新对应的回放测试与 `golden-diffs` 登记。

| # | 2.x 行为 | 建议 | 登记 |
|---|---|---|---|
| 1 | 课堂条目地址少 `ep`（`episode/cheese.py:69`） | 改为 `/cheese/play/ep{ep_id}` | D14 |
| 2 | 番剧首播时间按本机时区解释 `pub_time`（`format/time.py:47-48`） | 保持 P2 的做法：按 UTC+8 解释成时刻，命名时再按 W3 转为系统本地时区显示 | D15 |
| 3 | 课堂首播时间取序列化文本中第一处 `release_date`，依赖键顺序（`cheese.py:113-122`） | 改为第一个章节第一个课时的 `release_date` | D16 |
| 4 | 未知番剧 type：分类 `None`、风格 `"Bilibili None"` | 分类与风格都为 None（命名中的可选段整段丢弃，NFO 不写 `<genre>`） | D17 |
| 5 | 格式不对的数据导致 2.x 崩溃 | 3.x 宽松处理（缺字段按 None） | 不登记，报告说明 |
| 6 | 空间条目的 `ep_id` 放合集 season_id（`space.py:30`） | 投稿条目的 `ep_id` 为 None；合集 ID 放 `collection_id` | D18 |
| 7 | 收藏夹条目 aid 为 0、`ep_id` 放资源 id（`favlist.py:24-36`） | aid = 资源 id（视频类资源），`ep_id` 为 None | D19 |
| 8 | 历史记录不填 aid | 投稿取 `history.oid` 作为 aid | D20 |
| 9 | `space_owner_id` 是字符串（`space.py:84-87`） | DTO 中统一为整数；渲染到文件名时数字相同，用户看不到差别 | D21 |
| 10 | 缺少列表字段时 2.x 报 KeyError | 3.x 按空列表处理 | 不登记，报告说明 |

### 3.3 其余在本阶段落地的细节（写进 ADR / 草案的"P3 落地的细节"一节）

| 事项 | 建议 | 落点 |
|---|---|---|
| `task.*` / `media.*` / `library.*` 的用例名与 `App` 方法 | 按 ADR-006 §2 与草案 03 §10，实现后追加"P3 落地的细节"表（不改已接受的结论，先例 ADR-004 §5、ADR-006 P2 节） | ADR-006 |
| 新增错误码 | `DL_ALL_CDN_FAILED`、`DL_INTEGRITY`、`DL_DISK_FULL`、`DL_RANGE_UNSUPPORTED`、`DL_STALLED`；`MEDIA_FFMPEG_MISSING`、`MEDIA_FFMPEG_FAILED`、`MEDIA_WATCHDOG`、`MEDIA_COMPONENT_MISSING`；`LIB_ROOT_UNREACHABLE`、`LIB_DUPLICATE`、`LIB_RELOCATE_MISMATCH`；`IO_TRASH_UNSUPPORTED`、`IO_PERMISSION`。契约快照随之更新 | domain |
| 随包 FFmpeg 的接入细节 | 写进 ADR-005 新增的"P3 落地"一节 | ADR-005 |
| W8 结论 | 草案 03 升 v0.3 | 草案 03 |

---

## 4. PR 批次与顺序

每一批都是一个可以独立合并的 PR（或很小的一组），合并后 `next` 保持全绿。箭头表示"依赖于"。

| 批次 | 内容 | 对应清单项 | 依赖 | 可并行 |
|---|---|---|---|---|
| **B0** | 本清单 + STATUS 改"进行中" | 第 0 项 | — | — |
| **B1** | SQLite 基础设施、`tasks.db` v1 与 `task.list` 的键集分页；新 crate 骨架与依赖规则 | 第 1 项 | B0 | 与 B2、B4 并行 |
| **B2** | FFmpeg 获取 / 校验工具、组件需求清单、media runner 与 ffprobe、FFmpeg 产物比对进 CI | 第 2 项 | B0 | 与 B1、B4 并行 |
| **B3** | release.yml 随包 FFmpeg（sidecar、便携 zip、CLI 压缩包、许可与源码说明）+ 测试 tag 实跑 | 第 3 项 | B2 | 与 B5 起各批并行 |
| **B4** | api：候选地址与 CDN 表；互动视频增量探查（联网补录 U1）；app：`media.stream_options` 与选流 | 第 4、5 项 | B0 | 与 B1、B2 并行 |
| **B5** | download 引擎：Source trait、分片 / 续传 / 完整性、CDN 探测与回退、假 CDN 与故障注入 | 第 6 项 | B1、B4 | — |
| **B6** | 任务状态机、调度器、重试、持久化与恢复、退出协议、进度事件；app 的 `task.*` | 第 7 项 | B5 | — |
| **B7** | 后处理：合并（#493 / #499）、SourceKey 标签（W8-1）、附加内容（弹幕 / 字幕 / 章节 / 封面 / NFO / JSON）、降级（#488）、最终路径与产物组、2.x 缺陷 10 条 | 第 8 项 | B2、B6 | 与 B8 并行 |
| **B8** | library L1：`library.db`、实体、文件状态、根目录与卷、回收站、打开文件位置（#507）、查重与 `resolve_conflicts`、重定位、`find_moved`、`adopt`、幂等登记 | 第 9 项 | B1（核心）；与任务的衔接依赖 B6 | 核心部分可与 B5、B6 并行 |
| **B9** | `bili23 dev download / task / library`；端到端离线测试（假 CDN + 随包 FFmpeg） | 第 10、11 项 | B6、B7、B8 | — |
| **B10** | 联网验收：真实产物比对、DV、1600+ 任务 2 小时、吞吐对照；结果写入 R7 §5.2 | 第 12 项 | B9（B3 不必等） | — |
| **B11** | 收尾：P3 报告、STATUS、ledger、ADR-005 / 006 的"P3 落地"一节、草案 03 v0.3 | 第 13 项 | 全部 | — |

建议顺序：B0 → {B1, B2, B4} → {B3, B5} → B6 → {B7, B8} → B9 → B10 → B11。B1 / B2 / B4 互不触碰文件，必要时可以用子代理并行起草，由我合并核对（P2 的做法）。

---

## 5. 对外操作一览（授权方式见 Q19）

| # | 操作 | 批次 | 默认 |
|---|---|---|---|
| X1 | 推送功能分支、建 PR、CI 全绿后合并（B0～B11 每批一次） | 全部 | 确认清单时一并授权（Q19） |
| X2 | 联网补录互动视频（anon，golden-export `fetch`，间隔 ≥ 3 秒，风控即停） | B4 | 逐项问你 |
| X3 | 推送测试 tag（建议 `v3.0.0-alpha.1`，版本号需同步改 `Cargo.toml` 与 `tauri.conf.json`）触发 release.yml；你在 GitHub 上批准签名环境；验证后删除 tag，不建 Release | B3 | 逐项问你 |
| X4 | 用大会员测试账号取 DV 流并在本机合成（U2） | B10 | 逐项问你 |
| X5 | 真实产物比对的 3.x 一侧下载（约 10 条，测试账号） | B10 | 逐项问你 |
| X6 | 1600+ 任务经代理 2 小时（公开内容，anon 或普通测试账号） | B10 | 逐项问你 |
| X7 | 吞吐对照的 3.x 一侧（大会员测试账号） | B10 | 逐项问你 |

不做：在 GitHub 上评论 issue（包括 #486）、修改 ffmpeg-build 仓库、修改 2.x 仓库、修改分支保护。

---

## 6. 逐项清单

每项列出：改动范围 / 对外操作点 / 验收 / 风险与回滚。所有批次的回滚方式默认都是"revert 该批的合并提交"，下面只写额外需要注意的。

### 第 0 项　开工准备（B0，不写代码）

- **改动**：本清单定稿（写入确认结果）；STATUS 第 1、2 节把 P3 改为"🔄 进行中"，填会话链接与开始日期 2026-11-30；第 8 节记一笔。
- **对外**：X1。
- **验收**：文档 PR 合并。
- **风险**：无。

### 第 1 项　SQLite 基础设施与任务库（B1）

- **改动**：
  - `bili23-store` 新增 `sqlite` 模块：rusqlite（`bundled`、`backup`），WAL，**单写者 actor**（写操作经通道串行提交到专用线程，读用独立连接池），`rusqlite_migration` 只向前迁移，迁移前在线备份（W8-3），每周滚动备份的通用函数。
  - 新建 `bili23-download`（只含 `tasks.db` 的 schema v1 与仓储：任务、文件、分片偏移、固化的命名规则快照、偏好、状态历史）与 `bili23-library` 骨架。
  - `task.list(filter, sort, page)` 在 SQL 中完成排序与筛选，建索引，**键集分页**（ledger 第 4、5 行）。
  - `deps-rules.toml` 登记 Q1 的三条 `allowed_edges`；`coverage-rules.toml` 加 download、library（Q18）。
- **对外**：X1。
- **验收**：单写者在 8 个并发提交者下没有 `SQLITE_BUSY`；迁移失败时库保持旧版本且备份存在；1 万条已完成任务时首批 100 条 ≤ 5 ms（对照 R7 §2.3 的 2.4 ms，"同量级"）、首屏时间与总量无关（1 万 / 10 万两档对比）；`check-deps` 通过。
- **风险**：rusqlite 与 `rusqlite_migration` 的版本冲突（R4 已知 `refinery` 有冲突）→ 先在 PR 中锁定组合并跑 `cargo deny`。

### 第 2 项　FFmpeg 获取、运行与产物比对进 CI（B2）

- **改动**：
  - `cargo xtask ffmpeg fetch [--target …]`：按 `tools/ffmpeg.lock.toml` 下载归档，校验 SHA-256（不一致即失败），解压到 `.cache/ffmpeg/<tag>/<target>/`；`cargo xtask ffmpeg check`：按组件需求清单核对（Q8）。
  - `docs/ffmpeg-components.md`（Q8）。
  - `bili23-media` 新增 `runner`（Q7：进度、看门狗、取消、stderr 截断）与 `probe`（ffprobe JSON 规范化，与产物比对共用）、FFmpeg 定位（BUNDLED / SYSTEM / CUSTOM）。
  - `fixtures/ffmpeg-inputs/`（Q9）；`ffmpeg_products.rs` 拆成两种模式：本机 7.1.1（原样）与随包 9.0.1（读入库输入）；`ffmpeg-diffs.toml`。
  - `ci.yml` 新增 `ffmpeg-products` job（三平台，Actions 缓存随包 FFmpeg），media 的 runner 测试也在这里跑。
- **对外**：X1；CI 从 GitHub Release 下载 ffmpeg-build 产物（公开仓库的公开资源，不需要凭据）。
- **验收**：三平台 `ffmpeg-products` 绿；19 个场景与黄金样例一致，或差异全部登记且属于允许的类别（Q9）；看门狗、取消、FFmpeg 缺失（`MEDIA_FFMPEG_MISSING`）、组件缺失（`MEDIA_COMPONENT_MISSING`）都有测试；media 覆盖率 ≥ 80%。
- **风险**：①9.0.1 与 7.1.1 的 ffprobe 输出在编码层面出现差异（例如 `hvc1` 标签、封面 disposition）→ 这是真实的行为变化，不登记为"版本表述差异"，而是作为 3.x 缺陷修 argv 或回报 ffmpeg-build；②macOS / Windows runner 下载 Release 偶发失败 → fetch 带重试，缓存命中时不下载。

### 第 3 项　发布流程随包 FFmpeg（B3）

- **改动**：`release.yml` 各平台 job 在构建前运行 `cargo xtask ffmpeg fetch`；把 `ffmpeg`、`ffprobe` 按 sidecar 命名放进 `apps/gui/src-tauri/binaries/`，`tauri.release.conf.json` 的 `externalBin` 加上两项；便携 zip 与五个 CLI 压缩包放入 `ffmpeg`、`ffprobe`；每个分发渠道附 `COPYING.GPLv2` 与 `THIRD-PARTY-NOTICES`（写明 FFmpeg 版本、GPL-2.0-or-later、ffmpeg-build 的 Release 链接与源码包位置，R4 §3.3）；签名：Windows 用 Certum 签 `ffmpeg.exe` / `ffprobe.exe`，macOS 对两者开 Hardened Runtime 并随公证；产物清单脚本增加"FFmpeg 存在、SHA-256 与锁定文件中的归档内文件一致、已签名"的检查。删除第 101～102 行的旧注释。
- **对外**：X1、X3。
- **验收**：测试 tag 构建出全部产物；12 类产物中应含 FFmpeg 的都含，签名 / 公证状态正确，macOS 模拟 Gatekeeper 首次打开通过；从便携 zip 与 Linux CLI 压缩包中取出 ffmpeg 跑 `-version` 成功（在 runner 上）。之后删除测试 tag。
- **风险**：①公证拒绝静态链接的 ffmpeg（未见先例，但要预案）→ 拉取公证日志逐项处理，必要时请 ffmpeg-build 调整链接参数（另开 issue，由你决定）；②安装包体积增大约 2 × 50～80 MB → 报告中记录各产物体积；③Windows 签名配额 → 签名前确认 SimplySign 的可用次数。回滚：revert 本批即回到无 FFmpeg 的产物。

### 第 4 项　互动视频的增量探查（B4，P2 推迟项）

- **改动**：api 的 `interactive` 模块：P02（`player/wbi/v2` 的 `interaction.graph_version`）+ D02（节点 / 分支接口）；app 的 `parse.explore_interactive(session, node)`（长操作，可取消，按 Q6 节流）；联网补录一个互动视频样例（U1、X2）。
- **对外**：X1、X2。
- **验收**：回放测试覆盖"标为可探查 → 探查出全部分支节点 → 节点 NodeId 稳定"；探查结果的规范化树与 2.22 对同一视频的解析一致（golden-export 新增该样例）。
- **风险**：互动视频的分支可能很多 → 探查有上限（默认 500 个节点）并报告"未探查完"。

### 第 5 项　候选地址、CDN 表与 `media.stream_options`（B4）

- **改动**：api `playurl` 新增"取候选地址"（base / backup / url，含会员购课程直链），CDN 黑名单与镜像改写表（移植 2.x，作为数据表放 api，供 download 使用）；app `media.stream_options`（Q4）；选流函数（Q4，放 download 或 domain 的纯函数，倾向 domain，D1 允许）。
- **对外**：X1。
- **验收**：选流结果与 2.x 黄金样例一致（golden-export 新增 `stream_select` 类别：用 P2 的 13 个 `streams` 样例 × 若干组偏好导出 2.x 的选择结果）；候选地址的过滤与改写与 2.x 对同一 playurl 响应的结果一致（同样导出样例）；`stream_options` 的会话缓存与失效有测试。
- **风险**：选流黄金样例需要扩展 golden-export（Python，只读调用 2.22）→ 与 P2 相同的做法，不碰 2.x 仓库。

### 第 6 项　下载引擎（B5）

- **改动**：`bili23-download`：
  - `Source` trait（R3 §6.4 的 L1～L14 留出扩展点，P3 只实现 `HttpRangeSource`）；
  - 分片、续传、Content-Range / ETag 校验、流式 MD5（Q3）；令牌桶限速；
  - CDN 候选排序、探测、回退链、失败分类、HostHealth（Q5）；
  - 磁盘写入经 `Sink` trait（便于故障注入：磁盘满 → `DL_DISK_FULL`，写入失败 → `IO_*`）；
  - testkit 新增**假 CDN**（本地 HTTP 服务，可配置每个"节点"对每个对象的响应：206、403、404、416、断流、错误 Content-Range、无 Content-Type、慢速）。
- **对外**：X1。
- **验收（故障注入套件）**：R6 §2.5 用例 A～D；断点续传（中途取消再恢复，字节逐一相等）；节点返回错误区间时不写入；ETag MD5 不符时重下一次后报 `DL_INTEGRITY`；4 GB 稀疏文件的流式 MD5 峰值内存 ≤ 64 MB（ledger 第 7 行）；读停滞超过读超时后换节点；磁盘满；#509 的假代理场景下 1000 个分片请求后连接全部释放（复用 P2 的假代理）。
- **风险**：①Range 并发写同一文件的偏移，在 Windows 上需要共享写 → 用 `FileExt::seek_write` / `write_at`（std 提供，不需要平台条件编译）；②假 CDN 测试在 CI 上不稳定 → 全部用本机回环、显式超时，不依赖时钟精度。

### 第 7 项　任务状态机、调度器与持久化（B6）

- **改动**：
  - 状态机（Q2）与迁移表、`generation`；调度器（Q6：下载名额、合并名额、限速、自动重试）；
  - 持久化：状态迁移立即写库，进度按 Q3 合并后写；**启动恢复**：`Downloading` → `Queued`（按偏移续传），`PostProcessing` → 重做后处理，`Registering` / 已完成未入库 → 补登记（草案 03 §7）；
  - **退出协议**（ADR-003 §1）：停止接新任务 → 取消令牌 → 有界等待（默认 5 秒）→ 持久化快照 → 关闭连接池；
  - app：`task.create / pause / resume / cancel / retry / remove / redownload / resolve_conflicts`、`task.list / get / counts`；事件：状态迁移类不丢（批量合并）、进度类每任务 4 Hz + 全局上限、`task.counts` 聚合值、`TaskQueueDrained`（ADR-006 §4）。
- **对外**：X1。
- **验收**：状态迁移表的穷举测试；随机故障注入（取消 / 暂停 / 断网 / 进程"崩溃"即直接丢弃 App 句柄后重开）下 200 轮任务最终状态一致、没有残留临时文件以外的副作用；**1600 个任务同时创建与运行（假 CDN）时事件总频率不超上限、每个任务的最终状态都送达**（ADR-006 验证方式）；`redownload` 不删除任何文件（D2）；合并并行数默认 1、可调（ledger 第 12 行）。
- **风险**：状态机竞态（Plan 列出的 P3 主要风险）→ 状态只由一个任务 actor 修改，外部操作都是发给 actor 的消息；用 `tokio::time::pause` 做确定性测试。

### 第 8 项　后处理与附加内容（B7）

- **改动**：
  - 合并：沿用 P1 的 argv（MKV 封面以附件嵌入 #493；DV 输出 MKV 与 MP4 #499）；写入 `BILI23_SOURCE_KEY`（W8-1）；纯音频重封装 / m4a → mp3；保留原始流；
  - 附加内容：弹幕 XML / JSON / **ASS**（参照 2.x `danmaku_ass.py` 移植布局，F8）、字幕各格式（MKV 可嵌入）、章节、封面、NFO、JSON 元数据（Q10）；
  - 降级（#488、ledger 第 11、14 行）；限定词（#505、ledger 第 20 行，D5）；最终路径与产物组（Q11、D4）；
  - 3.2 节的 2.x 缺陷 10 条。
- **对外**：X1。
- **验收**：Plan 6.1 的 #493、#494、#498、#488、#490、`61d244d5`、时间变量冒号逐项有测试；NFO 用 XML 解析器校验（含 `<`、`&`）；合集批量下载时每个条目的简介与标签与目标 bvid 一致；附加内容任一失败 → `CompletedWithWarnings`，主产物完好；`RISK_*` 不重试、60 秒内同类提示只发一次；产物组冲突整组改名；切换界面语言后新任务文件名不变；SourceKey 标签可被随包 ffprobe 读回。
- **风险**：`use_metadata_tags` 的兼容性（W8-1 的退路）。

### 第 9 项　媒体库 L1（B8）

- **改动**：
  - `bili23-library`：`library.db` 与实体（草案 03 §2）、文件状态机（§3）、检查策略（§4，Q13）、根目录与重定位（§5）、查重（§6，Q12）、与任务的幂等登记（§7）、文件操作安全原则（§8）、接管已有文件的识别与登记（§9，F10）、API 与事件（§10）；
  - 端口 trait `VolumeProbe`、`Trash`、`Reveal`（Q1）；
  - platform 新增 `volume`（Windows 卷 GUID / 序列号、macOS 卷 UUID、Linux mountinfo 的 UUID 与挂载点）、`trash`（W8-2）、`reveal`（Windows `explorer /select,`、macOS `open -R`、Linux 依次尝试 DBus `org.freedesktop.FileManager1.ShowItems` 与 `xdg-open` 打开所在目录）；
  - app 接线：`library.*` 用例；解析会话按 SourceKey 批量查库内状态，订阅 `LibraryItemChanged` 更新节点（草案 01 的 `NodesUpdated`）。
- **对外**：X1。
- **验收**（草案 03 §12 的 11 条全部有测试；"三平台都正确"的口径）：
  - 假卷：Present / Changed / Missing / Unreachable 与汇总状态的全部转换；网络盘卡住 → 3 秒超时判 Unreachable，不阻塞调用方；
  - **CI 三平台真实文件系统**：Windows 用 `subst` 建再删虚拟盘符；macOS 用 `hdiutil` 挂载再卸载一个小 dmg；Linux 用 `sudo mount -t tmpfs`（GitHub runner 有免密 sudo）挂载再卸载。卸载后状态为 Unreachable 而不是 Missing，重新挂载后恢复；同一卷上删除文件为 Missing；改写内容为 Changed；
  - #507：`attachments_only` 变体能定位到附加文件；`reveal` 只交出 Present 的文件（`Reveal` 用假实现断言参数，真实调用只在本机冒烟）；
  - `lookup` 1000 个键 ≤ 50 ms，1 万条目 / 5 万文件规模下测一次（§12 第 11 条）。
- **风险**：①`trash` crate 在 CI 的 Linux runner 上没有桌面环境 → 测试用 `XDG_DATA_HOME` 指向临时目录；②macOS runner 上 `hdiutil` 需要时间 → 只建 1 MB 的 dmg。

### 第 10 项　`bili23 dev` 驱动（B9）

- **改动**：Q15 的子命令；`--jsonl` 事件输出；`perf.py monitor` 增加按进程名跟踪 3.x 进程（`bili23`）。
- **对外**：X1。
- **验收**：CI（不开 `dev`）中 `--help` 不出现 `dev`（沿用 P2 的测试）；开 `dev` 的 clippy 通过。

### 第 11 项　端到端离线测试（B9）

- **改动**：app 层集成测试：录制回放的取流 + 假 CDN 提供合成媒体（用 `fixtures/ffmpeg-inputs/` 切成 m4s 形态）+ 随包 FFmpeg 合并 + 入库 + 查重 + `reveal` 定位；放进 `ffmpeg-products` job 同一套环境运行。
- **对外**：X1。
- **验收**：Plan 6.1 每一个回归项都能指向至少一个自动化测试（报告中列对照表）；"解析 → 建任务 → 下载 → 合并 → 附加内容 → 入库 → 再次下载命中查重"一条龙在三平台通过。

### 第 12 项　联网验收（B10，本机手动，不进 CI）

- **改动**：只有文档与工具（`cargo xtask probe-diff`、`tools/perf-baseline/README.md` 的 3.x 步骤）；结果写入 R7 §5.2 与 P3 报告。
- **对外**：X4～X7，各自单独问你。
- **验收**：Q16、Q17 的判定；DV 样例的 ffprobe 规范化结果入库（`fixtures/golden/ffmpeg/dv_*.json`，不含原始媒体）。
- **风险**：①风控：批量下载撞 412 → 按 ADR-003 全局暂停并提示，长测计时扣除暂停时间并如实记录；②代理或网络波动导致吞吐失真 → 交替测量、各 3 次取中位数，不满足时补测一轮再下结论；③1600 任务长测期间磁盘不足 → 开跑前核对剩余空间，低于预计值的 1.5 倍不开跑。

### 第 13 项　收尾（B11）

- **改动**：`docs/phases/P3-report.md`；STATUS 第 1、2、3、4、6（改写为 P4 下一步）、8 节；porting-ledger 第 4～9、11、12、14、18～20 行改状态并附测试路径，有意差异新增 D14～D21；ADR-005、ADR-006 的"P3 落地的细节"；草案 03 v0.3（W8）；`docs/ffmpeg-components.md`。
- **对外**：X1。
- **验收**：第 7 节的验收对照全部有结论；没通过的项目经你同意记入 STATUS 第 4 节。

---

## 7. 验收对照（Plan 8.1 P3 行与本阶段的完成标准）

| 验收项 | 证据 | 批次 |
|---|---|---|
| Plan 6.1 回归项全部通过：#509 | 第 6 项假代理 + 第 12 项 1600+ 任务 2 小时 | B5、B10 |
| #507 | 第 9 项 `reveal` 与 `attachments_only` | B8 |
| #499 | DV 样例 MKV / MP4（第 12 项）+ 产物比对 | B7、B10 |
| #498 | 第 8 项元数据隔离与 XML 校验 | B7 |
| #497 | P2 已覆盖（ledger 第 10 行），P3 端到端再走一遍批量下载 | B9 |
| #494 | JSON `tags` / `tag_details` / `tags_status` | B7 |
| #493 | 产物比对中 MKV 没有多余视频流、封面为附件 | B2、B7 |
| #490 | 合并名额默认 1、可调 | B6 |
| #488 | 附加内容降级、`RISK_*` 不重试、提示节流 | B7 |
| 时间变量冒号 / 收藏夹封面 | P1 / P2 已覆盖（ledger 第 1、15 行），P3 端到端确认文件名 | B9 |
| 产物的流信息与 2.22 一致 | CI `ffmpeg-products`（随包 9.0.1）+ 第 12 项真实产物比对 | B2、B10 |
| 去重和"存在 / 缺失 / 无法访问"三平台都正确 | 第 9 项的 CI 三平台真实文件系统测试 | B8 |
| 1600 任务连续 2 小时以上不卡 | 第 12 项（Q16 ①） | B10 |
| 峰值内存不高于 2.22 | 第 12 项：长测 ≤ 457.6 MB，吞吐测试 ≤ 268.6 MB | B10 |
| 吞吐不低于 2.22、CPU 不高于 2.22（R7 §4） | 第 12 项（Q16 ②） | B10 |
| 已完成列表首批同量级（R7 §4） | 第 1 项 | B1 |
| 随包 FFmpeg 进发布流程 | 第 3 项测试 tag 实跑 | B3 |
| FFmpeg 产物比对进 CI | 第 2 项 | B2 |
| ADR-006：1600 任务的事件频率与最终状态送达 | 第 7 项 | B6 |
| P2 推迟的两项 | 第 4、5 项 | B4 |

---

## 8. 本阶段计划新增的依赖（每项在对应 PR 中跑 `cargo deny`）

| crate | 用途 | 许可证 | 所在 crate |
|---|---|---|---|
| `rusqlite`（`bundled`、`backup`） | SQLite（ADR-003） | MIT | store |
| `rusqlite_migration` | 迁移（ADR-003，R4） | Apache-2.0 | store |
| `xxhash-rust`（`xxh3`） | 快速哈希（草案 03 §4） | BSL-1.0 | library |
| `blake3` | 完整哈希 | CC0-1.0 / Apache-2.0 | library |
| `md-5`（已有） | 流式 MD5 与 ETag 比对 | MIT / Apache-2.0 | download |
| `trash` | 回收站（W8-2） | MIT | platform |
| `tokio` 的 `process`、`fs`、`io-util` feature | FFmpeg 子进程、文件写入 | MIT | media、download |
| `quick-xml` | NFO 生成与测试中的 XML 校验 | MIT | media |
| `tempfile`（dev） | 测试 | MIT / Apache-2.0 | download、library |

以上许可证都已在 `deny.toml` 白名单中（`BSL-1.0`、`CC0-1.0` 也在）。卷识别优先用 std 与已有的 `windows-sys` 实现，不新增依赖。
