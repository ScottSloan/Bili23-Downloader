# P3 阶段报告：下载、后处理与媒体库 L1

| 项 | 内容 |
|---|---|
| 阶段 | P3 下载、后处理与媒体库 L1 |
| 会话 | [P3：下载、后处理与媒体库 L1（Bili23 3.x）](claude://claude.ai/epitaxy/local_69d4b679-2fe8-4644-b469-686f6d256672) |
| 起止 | 2026-11-30 ～ 2026-11-30 |
| 执行清单 | [P3-checklist.md](P3-checklist.md)（2026-11-30 确认：Q1～Q19、W8、2.x 缺陷 10 条全部按建议；本阶段代码与文档 PR 的推送、建 PR、CI 绿后合并已授权；联网下载 X2、X4、X5、X7 与测试 tag X3 逐项获得同意；X6 长测与第三次测试 tag 你决定不做） |
| 结论 | **P3 完成**。Plan 8.1 的五条验收："产物的流信息与 2.22 一致""去重和存在 / 缺失 / 无法访问三平台都正确"通过；6.1 节的回归项除 #509 的长测外都通过；"1600 任务连续 2 小时以上不卡"没有在 3.x 上实测（你决定不跑）；"峰值内存不高于 2.22"只在单任务下载中测了（约 36 MB 对 268.6 MB）。未通过的两项经你同意记入 STATUS 第 4 节（第 2、4 节） |

## 1. 完成了什么

| 批次 | 清单项 | PR | 结果 |
|---|---|---|---|
| B0 | 第 0 项 | [#539](https://github.com/ScottSloan/Bili23-Downloader/pull/539) | 执行清单定稿，STATUS 改为进行中 |
| B1 | 第 1 项 | [#540](https://github.com/ScottSloan/Bili23-Downloader/pull/540) | `bili23-store::sqlite`（单写者 actor、只读连接池、WAL、`rusqlite_migration` 只向前迁移、迁移前在线备份、滚动备份）；新 crate `bili23-download`（`tasks.db` v1、`task.list` 键集分页）与 `bili23-library` 骨架；`allowed_edges` 登记三条（Q1） |
| B2 | 第 2 项 | [#541](https://github.com/ScottSloan/Bili23-Downloader/pull/541) | `cargo xtask ffmpeg fetch / check / dir`；组件需求清单 `docs/ffmpeg-components.md`；media 的 `runner`（progress 心跳看门狗 300 s、取消先写 `q`）、`probe`、`locate`；FFmpeg 产物比对进 CI（`ffmpeg-products` 三平台，随包 9.0.1，入库输入 765 KB） |
| B3 | 第 3 项 | [#545](https://github.com/ScottSloan/Bili23-Downloader/pull/545)、[#551](https://github.com/ScottSloan/Bili23-Downloader/pull/551)、[#555](https://github.com/ScottSloan/Bili23-Downloader/pull/555) | release.yml 随包 FFmpeg（sidecar、便携 zip、CLI 压缩包、许可与源码说明、签名、产物清单核对）；Linux 装到 `/usr/lib/bili23/`（偏离，见第 3 节）；两次测试 tag 暴露的核对问题已修 |
| B4 | 第 4、5 项 | [#542](https://github.com/ScottSloan/Bili23-Downloader/pull/542) | 下载地址提取、CDN 黑名单与镜像改写（D22）、选流纯函数、`media.stream_options`、互动视频增量探查（`BV1fY4y197js`）；新增黄金样例 28 个，与 2.22 全部一致 |
| B5 | 第 6 项 | [#543](https://github.com/ScottSloan/Bili23-Downloader/pull/543) | 下载引擎：Source 抽象（为直播预留）、分片 / 续传 / Content-Range 与 ETag 校验 / 流式 MD5、全局限速、CDN 探测、失败三分类与节点健康度、回退链；testkit 的假 CDN |
| B6 | 第 7 项 | [#546](https://github.com/ScottSloan/Bili23-Downloader/pull/546)、[#548](https://github.com/ScottSloan/Bili23-Downloader/pull/548) | 状态迁移表、调度器 actor（名额、代际、按 tick 合并落盘与事件、自动重试、启动恢复、退出协议）；app 的 `task.*` 与任务事件 |
| B7 | 第 8 项 | [#553](https://github.com/ScottSloan/Bili23-Downloader/pull/553) | SourceKey 标签（W8-1）、弹幕 ASS、NFO 与 JSON 元数据、附加内容获取（只降级）、产物组文件名；2.x 缺陷 10 条按清单 3.2 节处理（D14～D21） |
| B8 | 第 9 项 | [#549](https://github.com/ScottSloan/Bili23-Downloader/pull/549) | 媒体库 L1：`library.db`、文件状态、根目录与卷、查重判定、产物组预留、幂等登记、重定位与撤销、`find_moved`、`adopt`、回收站（W8-2）、滚动备份（W8-3）；`library-realfs` 三平台 CI |
| B9 | 第 10、11 项 | [#550](https://github.com/ScottSloan/Bili23-Downloader/pull/550)、[#552](https://github.com/ScottSloan/Bili23-Downloader/pull/552)、[#554](https://github.com/ScottSloan/Bili23-Downloader/pull/554)、[#556](https://github.com/ScottSloan/Bili23-Downloader/pull/556) | 命名变量的取值与分派；正式的任务流水线（`task.create`、取流 / 选流 / 最终路径、回退链解析器、合并、查重两个检查点、预留、登记、附加内容、SourceKey 标签）；`bili23 dev download / tasks`；端到端测试进 CI |
| B10 | 第 12 项 | [#547](https://github.com/ScottSloan/Bili23-Downloader/pull/547)、[#557](https://github.com/ScottSloan/Bili23-Downloader/pull/557) | `cargo xtask probe-diff`、`perf.py monitor-name`、驱动的 `--select auto` / `--dry-run` / `--codec` / `--container`；DV 真实产物快照；吞吐对照的 3.x 一侧（第 2.5 节、R7 §5.2） |
| B11 | 第 13 项 | 本 PR | 本报告、STATUS、porting-ledger、ADR-005 / ADR-006 的"P3 落地的细节"、草案 03 v0.3、R7 §5.2；按 2026-11-30 的新规则调整 CI（见第 3 节）并写入 CLAUDE.md 与 STATUS 第 7 节 |

## 2. 验收结果（Plan 8.1 P3 行）

### 2.1 Plan 6.1 的回归项

| # | 3.x 验收要点 | 结果 | 证据 |
|---|---|---|---|
| #509 | 假代理下连接必须释放；1600 任务经代理连续 2 小时不停摆 | **部分**：连接释放通过；长测没有在 3.x 上跑 | P2 的 `crates/api/tests/net.rs`（含本机 2 小时）；P3 的 `crates/download/tests/fetch.rs` 的 `connections_are_released`（1000+ 分片请求与停滞节点后，假 CDN 一侧连接全部关闭）；调度器的 1600 任务测试（第 2.4 节）。长测见第 4 节 |
| #507 | 每种产物都能定位，按文件记录定位 | 通过 | `crates/library/tests/library.rs` 的 `attachments_only_reveal_and_embedded` |
| #499 | DV 输出 MKV 和 MP4 都成功，保留 DV 元数据 | 通过 | 真实样本 `BV1toByBiEaM`（Profile 5 + 全景声）经 3.x 流水线输出 MKV 与 MP4，都有 DOVI 配置（profile 5、level 6、RPU），MP4 为 `dvh1`：`fixtures/products/dv_{mkv,mp4}.json` |
| #498 | 元数据各自独立；含 `<`、`&` 时 NFO 合法 | 通过 | `crates/media/src/metadata.rs` 的 `ugc_json_and_nfo_escape_and_tags`；`crates/api/src/extras.rs` 的 `failures_only_degrade`（合集条目按当前 bvid 重查简介）；元数据快照随任务固化 |
| #497 | 批量只保留目标稿件 | 通过（P2） | ledger 第 10 行 |
| #494 | 元数据包含 tags | 通过 | JSON 含 `tags`、`tag_details`、`tags_status`（`crates/media/src/metadata.rs`） |
| #493 | 封面以附件嵌入，没有多余的视频流 | 通过 | `ffmpeg-products`（CI 三平台，随包 9.0.1）的 `cover_png_mkv`、`all_in_mkv`、`flv_parts_cover_mkv` |
| #490 | 合并并行数默认 1，可调 | 通过（core） | `crates/download/tests/engine.rs` 的 `happy_path_slots_events_and_persistence`；`task_apply_limits` 运行中可调 |
| #488 | 附加内容失败只降级，提示节流 | 通过 | `crates/api/src/extras.rs` 的 `failures_only_degrade`、`throttle`、`internal_errors_propagate`；端到端 `crates/app/tests/pipeline.rs` 的 `extras_tags_and_registration`（封面取不到 → `completed_with_warnings`，主产物照常） |
| — | 时间变量冒号 / 收藏夹封面 | 通过（P1 / P2） | ledger 第 1、15 行 |

### 2.2 产物的流信息与 2.22 一致

- FFmpeg 产物比对（ADR-001"必须等价"）：19 个场景用 2.22 的 argv 语义导出的黄金样例，P3 起在 CI 三平台用**随包 FFmpeg 9.0.1** 执行 3.x 的 argv 并比对，**19/19 一致**，`ffmpeg-diffs.toml` 0 条登记；新增"随包 ffprobe 能读回 SourceKey"的场景（MKV、MP4、M4A、MP3、FLAC），原 19 个场景的结果不变。
- 真实产物：DV 样本见 2.1 节 #499。你确认 2.22 一侧不再单独下载比对（黄金样例已覆盖"必须等价"的范围），`cargo xtask probe-diff` 保留供以后使用。

### 2.3 去重与"存在 / 缺失 / 无法访问"，三平台

- 草案 03 §12 的 11 条全部有测试（`crates/library/tests/library.rs`）；`lookup` 1000 个键 11.5 ms（1 万条目 / 5 万文件，目标 ≤ 50 ms）。
- **CI 三平台真实文件系统**（`library-realfs`）：Windows 用 `subst` 盘符、macOS 用 `hdiutil` 挂载 dmg、Linux 用 tmpfs——同卷删文件为 Missing、改内容为 Changed、卸载为 Unreachable（不是 Missing）、重新挂载后恢复；真实回收站三平台都通过。
- 端到端（`crates/app/tests/pipeline.rs`）：下载完成即登记为 `complete`；再次下载相同变体 → 询问 → 跳过；第三次仍然下载 → `stem (1).mp4`，不覆盖；`not-in-library` 去掉已完整的条目。

### 2.4 1600 任务连续 2 小时以上不卡、峰值内存不高于 2.22

| 项 | 结果 |
|---|---|
| 3.x 经代理连续 2 小时的真实长测 | **未测**：你在 2026-11-30 决定不跑。2.22 一侧的基线见 R7 §2.5 |
| 调度器的 1600 任务测试（假 CDN，CI 三平台） | 约 2 秒全部完成，事件 23 条（每个 tick 至多 3 条），每个任务的最终状态都送达，库中 1600 个 `completed`（ADR-006 的 P3 验证方式） |
| 随机 200 次暂停 / 继续 / 取消、退出与重启续传 | 全部到达终态、库与事件一致、文件内容正确（`crates/download/tests/engine.rs`） |
| 峰值内存（单任务下载 3.31 GB） | **约 36 MB**，2.22 为 268.6 MB（R7 §5.2）；1600 任务场景的峰值没有测 |

### 2.5 其他完成标准

| 项 | 结果 |
|---|---|
| 随包 FFmpeg 按锁定文件接入发布流程 | 完成（#545）。两次测试 tag：Windows 全部通过；macOS x86_64 第一次签名与公证通过；暴露的两类核对问题已修（#551、#555）。**#555 的修复没有再跑测试 tag**（你决定不测），见第 4 节 |
| FFmpeg 产物比对进入 CI | 完成（#541，`ffmpeg-products` 三平台）；本 PR 起移到 `release.yml` 构建之前运行（第 3 节） |
| R7 §4 的 P3 项 | 已完成列表首批 0.32 ms（2.22 为 2.38 ms）；吞吐中位数 19.06 MB/s（2.22 为 8.92 MB/s，没有交替测量）、CPU 平均 11～16%（2.22 为 11～19%）；见 R7 §5.2 |
| CI | B0～B10 的全部 PR 的 lint、三平台 test、coverage、`ffmpeg-products`、`library-realfs` 通过；本 PR 只有文档、CI 配置与注释改动，按新规则只跑 lint 与三平台 test |
| 测试数量 | 默认 feature 下 435 个（P2 结束时 296 个），另有 7 个 `#[ignore]`（本机手动的性能与长跑） |
| 覆盖率 | download 约 90%、library 89.2%、api 98%（本机）；门槛 80% 的 crate 全部达标 |
| 合规门禁 | `check-compliance` 错误 0（G2 警告都是 DRM 与地区判断，属于"拒绝"一侧）；`check-endpoints` 0 处违规 |

## 3. 偏离计划的地方

| 偏离 | 原因 | 去向 |
|---|---|---|
| Linux 的 deb / rpm / AppImage 不把 FFmpeg 作为 `externalBin`，而是装到 `/usr/lib/bili23/` | `externalBin` 会装到 `/usr/bin/ffmpeg`，与发行版的 `ffmpeg` 包冲突，并顶替用户的系统 FFmpeg | ADR-005"P3 落地的细节"；`bili23-media::locate` 多查一个目录 |
| 改写过的 FFmpeg 文件不再逐字节比对，改为比较 `-version` 的完整输出 | 测试 tag 实测：linuxdeploy 会 strip / patchelf 包内 ELF；arm64 产物自带临时签名，重新签名后体积可能变小，去签名也还原不了原件 | ADR-005；#551、#555 |
| media runner 没有加 `-nostdin` | 取消时要向 stdin 写 `q` 让 FFmpeg 正常收尾；stdin 是 runner 自己的管道，读不到终端 | B2（#541） |
| 文件监听与后台定期检查不在 P3 | 它们的价值在 L2 界面；L1 的验收只需要按需检查 | 清单 Q13；草案 03 v0.3；P6 |
| `task.redownload` 没有单独的用例 | 对同一节点再次 `task.create`，由查重决定跳过 / 另存 / 新变体，从不删除已有文件（D2），语义更清楚 | ADR-006"P3 落地的细节" |
| 自定义命名规则在 P3 一律使用内置默认规则 | 规则库的存储与编辑器在 P5；`naming.bindings` 已在配置中 | P5 |
| `dev download` 的第一次吞吐实跑下载了整个合集（约 15 GB） | 默认 `--select all`；`BV1R1e4zKEh1` 属于一个合集，"自动"画质选到 8K。已立即停止并删除，未计入任何结果 | #557：默认改为 `auto`（只下链接指向的条目），新增 `--dry-run`；README 写明 `--qn 125` |
| `coverage`、`ffmpeg-products`、`library-realfs` 从 PR 的 CI 移到 `release.yml` 构建之前；`ci.yml` 不再响应 push 到 `next`；`next` 的必需检查去掉 `coverage` | 你在 2026-11-30 要求减少测试、PR 与 CI 的频率（这三项在 PR 上负担太重）；`next` 只能经 PR 合入，合并后再跑一次是重复 | 本 PR；CLAUDE.md、STATUS 第 7 节。覆盖率门槛与产物比对此后在推 `v3.*` tag 时才执行，中途的退化要到发布前才会发现 |
| 状态迁移按 tick（250 ms）合并后落盘，而不是每次迁移立即写库 | 1600 个任务同时运行时写库次数可控；崩溃最多丢失一个 tick 的状态，启动恢复会把进行中的任务改回排队 | ADR-006"P3 落地的细节" |

## 4. 遗留问题

| 事项 | 去向 |
|---|---|
| 3.x 的"1600+ 任务经代理连续 2 小时、峰值内存不高于 457.6 MB"没有实测 | 你决定不跑（2026-11-30），STATUS 第 4 节；ledger 第 19 行保持"部分覆盖"。以后要测时按 `tools/perf-baseline/README.md`"3.x 一侧"运行，先用 `--dry-run` 确认条目 |
| #555（改写过的 FFmpeg 文件比较 `-version`）的修复没有再跑测试 tag | 你决定不测，STATUS 第 4 节；下一次 `v3.*` tag（P5 或第一个 alpha）时验证 |
| 吞吐没有与 2.22 交替测量 | 你确认以 R7 §2.6 的数据为对照；R7 §5.2 写明了限制 |
| `download.max_concurrent_tasks` 的默认值（Q6：实测后给建议） | 保持 1：单任务已能跑满本机带宽（R7 §5.2），没有证据支持改默认值 |
| 附加内容的标签接口 D05 没有录制 | 需要联网补录（你同意后），STATUS 第 4 节 |
| `library_remove_records` / `library_reveal` / `library_adopt` 的返回类型在 `bili23-library` 中 | P4 纳入 CLI 契约前移到 domain |
| 文件监听、后台定期检查、盘符变化时提示更新根目录、接管文件的变体由 ffprobe 补全 | P6（L2） |
| 自定义命名规则的存储（`naming.bindings` 指向的规则库） | P5 |
| E4（#486 的 BV 号与日志） | 仍未拿到；CDN 回退按 R6 §2.5 用假 CDN 验收 |

## 5. 过程中的发现

- 【事实】linuxdeploy（Tauri 的 AppImage 打包）即使设了 `NO_STRIP=true`，仍会用 patchelf 改写包内的 ELF（第二次测试 tag，AppImage 中的 FFmpeg 比原件大约 0.6 MiB）。
- 【事实】`codesign --remove-signature` 不能还原原件的字节；arm64 的 FFmpeg 自带链接器的临时签名。
- 【事实】Windows 的安装包、便携版、CLI 的签名与核对、macOS x86_64 的签名与公证（含静态链接的 FFmpeg）在第一次测试 tag 中通过。
- 【事实】调度器的第一版只在 tick 边界采样"是否还有活动的任务"，同一个 tick 内从等待回答一路跑到完成的任务不会触发 `queue_drained`；app 层的测试发现，已修（#548）。
- 【事实】选择表达式的否定子句处理会把 `!not-in-library` 当成"去掉全部"；已修（#554）。
- 【事实】回放传输层对没有录制的请求报 `Other`（映射为 `INTERNAL`），附加内容获取按设计不吞掉内部错误；端到端测试中改为按接口的"资源不存在"作答。

## 6. 工期

Plan 估算 8～10 周，实际 1 天。B2、B3、B4、B7、B8 分给子代理在独立 worktree 中并行实现，我负责 B1、B5、B6、B9、B10 与各批的接线、核对；时间主要花在下载引擎与调度器的竞态测试、端到端接线，以及发布流程的两次测试 tag。

## 7. 给 P4 的提示

- **CLI 契约**：`library_remove_records` / `library_reveal` / `library_adopt` 目前返回 `bili23-library` 的类型，纳入 `--json` 契约前移到 domain；`task.*` 的批量结果（`TaskRejection`）与事件载荷已经是 domain / app 的 DTO。
- **`bili23 download`**：可以直接复用 `bili23 dev download` 的流程（会话 → 选择 → `task_create` → 订阅事件），去掉测试身份与临时数据目录；`--non-interactive` 时查重的"询问"按跳过处理（`dedup::decide` 的 `interactive = false`）。
- **`bili23 doctor`**：组件核对复用 `bili23_media::components`；FFmpeg 的来源按 `postprocess.ffmpeg_source`。
- **命名规则库**：`naming.bindings` 已在配置中，P3 一律用内置规则；P4 / P5 接入规则的存储与 `naming.import_v2`。
- **附加内容的标签接口 D05** 还没有录制，只有脚本化测试；补录需要联网（你同意后）。
