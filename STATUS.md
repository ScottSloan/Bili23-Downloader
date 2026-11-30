# Bili23 Downloader 3.x（代号 Next）重构进度看板

> 这份看板是整个重构工程的**唯一进度入口**：当前在哪个阶段、哪些事项等你决定、哪些事项已推迟、下一步做什么，都以这里为准。
> 每个阶段会话**开始时先读**这份文件，**结束时必须更新**这份文件（见第 7 节的约定）。
>
> 最后更新：2026-11-30（P3 完成）

---

## 1. 当前状态

| 项 | 内容 |
|---|---|
| 当前阶段 | **P3 下载、后处理与媒体库 L1**：✅ 已完成（报告见 [P3-report](docs/phases/P3-report.md)）；**P4 CLI alpha**：⏳ 下一步 |
| 最近一个阶段的会话 | [P3：下载、后处理与媒体库 L1（Bili23 3.x）](claude://claude.ai/epitaxy/local_69d4b679-2fe8-4644-b469-686f6d256672)（P3） |
| 下一步 | 在新会话中开始 P4，先给出 P4 执行清单（见第 6 节） |
| 是否有阻塞 | 没有。P3 有两项验收没有在 3.x 上实测（1600+ 任务经代理 2 小时长测、对应场景的峰值内存），你决定不跑，记在第 4 节 |
| 代码状态 | `next` 受保护（必须 PR，lint 与三平台 test 四项检查通过才能合并；2026-11-30 起这四项都是静态检查，CI 与发布流程都不运行测试，测试在本机运行，发布前跑 `cargo xtask pre-release`，见 ADR-009）。P1 完成了 core 的纯逻辑与基础设施，P2 完成了网络层与多会话解析。P3 加入了：`bili23-store::sqlite`（单写者、迁移、备份）；新 crate `bili23-download`（任务库、下载引擎：分片 / 续传 / 完整性校验 / CDN 回退 / 节点健康度，调度器：名额 / 自动重试 / 启动恢复 / 退出协议）与 `bili23-library`（媒体库 L1：文件状态、查重、产物组预留、幂等登记、重定位、接管已有文件）；media 的 FFmpeg 运行、ffprobe、SourceKey 标签、弹幕 ASS、NFO 与 JSON 元数据；api 的下载地址、CDN 表、附加内容获取；app 的 `task.*`、`library.*`、`media.stream_options`、正式的任务流水线；`bili23 dev download / tasks`；随包 FFmpeg 进发布流程。还没有正式的 CLI 命令（P4）与界面（P5） |

---

## 2. 阶段总览

> 工期都是估算，假设 1–2 名开发者（见 Plan 第 8 节）。3.0 预计需要 10–13 个月。

### 2.1 工程轨道

| 阶段 | 内容 | 状态 | 会话 | 开始 | 结束 | 阶段报告 |
|---|---|---|---|---|---|---|
| 规划 | 调研、Plan、ADR、设计草案、调研产出物 | ✅ 已完成 | [Bili23 Rust 重构调研规划](claude://claude.ai/epitaxy/local_17c6996e-f3f9-4da0-b94e-afad8597cc7f) | 2026-11-28 | 2026-11-28 | 本看板 + [Plan v0.6](docs/00-refactor-research-plan.md) |
| P0 | 基线与准备：建 `next` 分支、搭 workspace 与 CI 骨架、写黄金样例导出工具、做性能基线 | ✅ 已完成 | [P0：基线与准备（Bili23 3.x）](claude://claude.ai/epitaxy/local_b5fee55f-cb55-4cc8-9866-9fbf63220d43) | 2026-11-28 | 2026-11-29 | [P0-report](docs/phases/P0-report.md)（清单：[P0-checklist](docs/phases/P0-checklist.md)） |
| P1 | core 基础：domain、naming、store、platform 和 media 中的纯函数部分 | ✅ 已完成 | [P1：core 基础（Bili23 3.x）](claude://claude.ai/epitaxy/local_19a0c215-544d-4f18-a832-0843fb11ee36) | 2026-11-29 | 2026-11-29 | [P1-report](docs/phases/P1-report.md)（清单：[P1-checklist](docs/phases/P1-checklist.md)） |
| P2 | 网络与多会话解析 | ✅ 已完成 | [P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0) | 2026-11-29 | 2026-11-30 | [P2-report](docs/phases/P2-report.md)（清单：[P2-checklist](docs/phases/P2-checklist.md)） |
| P3 | 下载、后处理与媒体库 L1 | ✅ 已完成 | [P3：下载、后处理与媒体库 L1（Bili23 3.x）](claude://claude.ai/epitaxy/local_69d4b679-2fe8-4644-b469-686f6d256672) | 2026-11-30 | 2026-11-30 | [P3-report](docs/phases/P3-report.md)（清单：[P3-checklist](docs/phases/P3-checklist.md)） |
| P4 | CLI alpha | ⏳ 下一步 | — | — | — | — |
| P5 | Tauri GUI，产出 3.0 beta | 未开始 | — | — | — | — |
| P6 | 媒体库 L2，产出 **3.0 正式版** | 未开始 | — | — | — | — |
| 3.1 | TMDB 刮削（L3）和第一批 backlog | 3.0 之后 | — | — | — | — |
| P7 | daemon、Docker、MCP、订阅 | 3.0 之后 | — | — | — | — |
| 后续 | 直播录制及其余 backlog | 3.0 之后 | — | — | — | — |

### 2.2 UX 轨道（与工程轨道并行）

| 阶段 | 内容 | 状态 | 前置条件 |
|---|---|---|---|
| U0 | 2.x 痛点清单、竞品参考、设计原则 | 未开始 | 需要你先列出"PySide6 下绕了远路的 UI 点" |
| U1 | 信息架构与关键流程线框图 | 未开始 | U0 |
| U2 | 高保真原型、设计系统（Fluent UI）、Tauri 技术验证 | 未开始 | U1 |
| U3 | 可用性验证 | 未开始 | P5 期间 |

状态图例：✅ 已完成 · 🔄 进行中 · ⏳ 下一步 · ⏸ 暂停 · ❌ 已取消

---

## 3. 等待决定的事项

> 下表在"截止"一栏所列的时间点之前决定即可。决定之后，从这里移走，写进对应的文档，并在第 8 节的变更记录中记一笔。

| # | 事项 | 出处 | 建议 | 截止 |
|---|---|---|---|---|
| W10 | 进度事件的默认推送频率（暂定每个任务 4 Hz）；`config.schema` 驱动设置页生成的程度 | ADR-006 | P5 实测后定 | P5 |
| W11 | 前端代码规范工具（ESLint + Prettier，或 Biome）；i18n 方案（i18next 或 FormatJS） | ADR-008、Plan P2-13 | P5 前定 | P5 |
| W12 | 对社区的回复：#462 以合规理由关闭；#471 在 2.x 中不合并；PR #492 关闭，需求转入 3.x 媒体库；#266 的承诺已逾期，需要重新说明 | Plan P2-14、6.2 | 按建议处理 | 由你安排 |
| W14 | TMDB 的接入方式（内置 API Key 还是由用户填写）与署名要求 | Plan P1-10 | 由用户自行填写 | 3.1 前 |
| W17 | issue 标签 `next`、`v2`，里程碑 `3.0`、`3.1`（ADR-007 第 5 条）；issue 模板的"版本"下拉框（在 `main` 上，属于 2.x 内容） | ADR-007、P0 清单 X6 | 标签和里程碑随时可建；issue 模板留到 3.0 切换默认分支时 | 由你安排 |

---

## 4. 已推迟或明确不做的事项

| 事项 | 结论 | 依据 |
|---|---|---|
| 直播录制 | 推迟到 3.0 正式版之后。下载引擎的 Source 抽象中预留了对应能力 | 补充 8、R3 |
| daemon、Docker（#487）、MCP、订阅（#495） | 推迟到 3.0 之后（P7）；core 从一开始就按服务化 API 设计 | P0-4 |
| TMDB 刮削（媒体库 L3） | 推迟到 3.1 | P0-5 |
| backlog：动态/专栏/文集（#266/#300）、收藏夹展开合集（#501）、多音轨（#419）、列表筛选与排序参数 | 3.1 及以后 | Plan 6.2 |
| SOCKS5 代理 | 不做，只支持 HTTP 代理 | ADR-003 |
| 自动更新 | 不做，只检查更新并给出下载链接 | ADR-005 |
| CI 夜间冒烟、在 `main` 上放转发工作流 | 不做。真实接口冒烟改为在本地手动运行 | ADR-007 |
| TV 端接口 / TV 源（#462） | **永久不做**（合规红线 R1） | ADR-000 |
| Win7、Windows arm64、Flatpak | 不做 | P0-3 |
| 迁移 2.x 的配置、任务库、下载记录 | 不做。改为提供"接管已有文件"（3.0） | ADR-002、草案 03 |
| 黄金样例：课堂取流的成功样例 | P2 继续推迟（你在 P2 中确认暂时没有可用课程）。测试账号已购的课程是 DRM 内容，2.x 按 R3 拒绝；有不带 DRM 的课堂时补录 | P0 报告第 4 节；P2 报告第 4 节 |
| 黄金样例：会员购课程的解析与取流 | P2 继续推迟（同上）。未购买时 2.x 返回"通用错误"；有已购或免费的课程时补录；P06 / S05 是否属于 Web 端也随这份录制核实 | P0 报告第 4 节；P2 报告第 4 节 |
| 性能基线：解析列表的 GUI 渲染；macOS / Linux 基线 | 推迟到 P5 | R7 第 3 节 |
| NSIS 卸载程序签名 | 推迟到 P5，需要 `bundle.windows.signCommand` 钩子 | ADR-005"P0 实测与回填" |
| "数据根目录与 Tauri path API 一致"的断言 | 推迟到 P5（需要 Tauri） | P1 清单第 8 项 |
| Linux 上 Secret Service 的真实往返测试 | CI runner 没有 Secret Service，测试标为 `#[ignore]`；由你在 Linux 本机运行一次 `cargo nextest run -p bili23-platform --run-ignored all` | P1 报告第 4 节 |
| `must_use_candidate` 是否收紧 | P1 复审后继续放行，3.0 发布前再复审 | P1 报告第 3.1 节 |
| `parse.replace_source`（修改关键词或筛选条件后替换来源） | 随"列表筛选与排序参数"的 backlog 推迟到 3.1 及以后（同上） | P2 报告第 3 节 |
| 补录：超过 30 条的系列（第 2 页）、收藏夹第 2 页、超过 100 首的公开歌单 | P2 没找到合适的链接（测试账号收藏夹只有 7 条；扫过的热门歌单最多 47 首）。有合适链接时补录；对应逻辑已有模拟传输层的测试 | P2 报告第 4 节 |
| macOS / Linux 的系统代理实测（ADR-003） | 推迟。由你在 macOS / Linux 本机运行一次 `bili23 dev net-probe`，与 Python `urllib.request.getproxies()` 对比（P2 清单第 1 项、U2） | P2 报告第 2.5 节 |
| 短信登录的真实流程 | 推迟到 P5：需要在 WebView 中完成极验；core 接口已用模拟服务器测试 | P2 清单 Q12 |
| 多账号切换 | 3.0 之后的 backlog。3.0 只有一个活跃账号，存储按 uid 区分 | P2 清单 Q2 |
| Web 端 Cookie 自动刷新 | backlog（2.x 也没有实现） | P2 清单 Q12 |

| P3 验收：3.x 的 1600+ 任务经代理连续 2 小时、该场景的峰值内存不高于 2.22（457.6 MB） | **没有实测**：你在 2026-11-30 决定不跑。已有的是 2.22 基线（R7 §2.5）、3.x 调度器的 1600 任务测试（假 CDN）与单任务下载的峰值（约 36 MB）。要测时按 `tools/perf-baseline/README.md`"3.x 一侧"运行，先 `--dry-run` 确认条目；ledger 第 19 行保持部分覆盖 | P3 报告第 2.4、4 节 |
| 发布流程：#555（改写过的 FFmpeg 文件改为比较 `-version` 完整输出）的修复没有再跑测试 tag | 你决定不测。下一次推 `v3.*` tag（P5 或第一个 alpha）时验证 macOS 两种架构与 Linux AppImage 的 FFmpeg 核对 | P3 报告第 2.5 节；ADR-005"P3 落地的细节" |
| 附加内容的标签接口 D05 的录制 | 只有脚本化测试；联网补录需要你同意 | P3 报告第 4 节 |
| 媒体库：文件监听、后台定期检查、盘符变化时提示更新根目录、接管文件的变体由 ffprobe 补全 | 推迟到 P6（L2 界面需要时再做） | 草案 03 v0.3；P3 清单 Q13 |
| `library_remove_records` / `library_reveal` / `library_adopt` 的返回类型移到 domain | P4 纳入 CLI 契约前完成 | P3 报告第 7 节 |
| 自定义命名规则的存储（`naming.bindings` 指向的规则库） | P5；P3 一律使用内置默认规则 | P3 报告第 3 节 |
| 过程文档（STATUS.md、`docs/phases/`、`docs/research/`、`docs/design/`、Plan、`porting-ledger.md`） | 开发期照常入库；**3.0 正式版发布前停止跟踪**，只留在本地。ADR 与 `docs/ffmpeg-components.md`（被 `bili23-media` 用 `include_str!` 编译进程序）继续入库。届时同步修改 CLAUDE.md 中依赖这些文件的约定 | [半期审计](docs/audits/2026-11-30-midterm-repo-audit.md) F 节 |
---

## 5. 外部待办（不属于 3.x 本身的工作，但会影响 3.x）

| # | 事项 | 由谁处理 | 影响 |
|---|---|---|---|
| E1 | 2.22.0 发布（日期未定）。发布后把对照基准的冻结点从 `492b87eb` 切换为 v2.22.0 tag，并补登 tag 之前新增的提交 | 你 | ADR-001、porting-ledger |
| E2 | 2.22 发布前：把 PR #503 的正文与 CHANGELOG 对齐（日期、遗漏的条目）；`pyproject.toml` 的 version 还写着 2.20.0 | 你 | — |
| E3 | 2.22 发布后：核对 #494、#507、#509 是否已自动关闭 | 你 | R6 第 3.4 节 |
| E4 | #486：向报告者要一个 BV 号和对应的日志 | 你 | P3 的 CDN 回退设计 |

---

## 6. 下一步：P4 CLI alpha

**在新会话中进行。** P3 已完成（报告见 [P3-report](docs/phases/P3-report.md)）。P4 会话开始时，先给出 **P4 执行清单**，你确认后再动手。范围与验收标准以 Plan 8.1 的 P4 行为准，草案如下：

0. **开始前**：
   - 半期审计与 ADR-009 已单独合入 `next`，P4 从最新的 `next` 开分支即可；
   - 通读 P3 报告第 7 节"给 P4 的提示"；第 4 节中与 P4 有关的推迟项（媒体库返回类型移到 domain）；
   - 读 [ADR-009](docs/adr/ADR-009-local-tests-and-fixtures.md)：CI 不运行测试，黄金样例与接口录制只在主检出目录中，新测试读它们要加 `require_fixtures!`。
1. **命令**：`parse / download / task / login / config / library / doctor`（Plan 9.3）。`download` 复用 `bili23 dev download` 的流程（会话 → 选择 → `task_create` → 订阅事件），去掉测试身份与临时数据目录；`--non-interactive` 时查重的"询问"按跳过处理（草案 03 §6.2）；`library` 覆盖 `lookup / check / relocate / find-moved / reveal / adopt`。
2. **JSON 契约**：`--json` 输出结果 DTO 或 `CoreError`，`--jsonl` 输出事件封套（ADR-006 §7）；用 `schemars` 导出 schema、`insta` 快照守护；`library.*` 的返回类型先移到 domain。
3. **退出码**（Plan 9.3、ADR-006 §6）：批量部分失败 6、去重命中且未指定处理方式 9 等，逐项测试。
4. **`doctor`**：FFmpeg 来源与组件核对（`bili23_media::components`）、数据目录、凭据库、代理探测、检查更新（ADR-005 §4）。
5. **验收**（Plan 8.1）：端到端全绿；干净环境完成"登录 → 解析 → 下载 → 合并 → 入库"全流程（假 CDN 与录制回放、真实联网都在本机运行，ADR-009：CI 不运行测试；本机没有的平台记入第 4 节）。
6. **结束时**：写阶段报告 `docs/phases/P4-report.md`，更新本看板。

## 7. 阶段会话约定

1. **每个 P 阶段在一个新会话中进行**。U 阶段同样各开一个会话。阶段内的子任务可以使用子代理，但阶段本身不跨会话。
2. **会话开始时**：
   - 先读 `CLAUDE.md`、本看板、Plan 中对应阶段的那一行，以及相关的 ADR 和设计草案；
   - 给出本阶段的执行清单，你确认后才动手；
   - 在第 2 节中把该阶段改为"🔄 进行中"，填上会话链接和开始日期。
3. **会话进行中**：
   - 出现新的待定事项，记到第 3 节；
   - 决定推迟某件事，记到第 4 节；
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
   - 测试都在本机运行：阶段收尾跑全量测试（`BILI23_REQUIRE_FIXTURES=1`）；打 `v3.*` tag 之前运行 `cargo xtask pre-release`，全部通过才推送 tag。它只覆盖本机平台。
6. **阶段验收**以 Plan 第 8 节中该阶段的"验收标准"为准。没有通过的项目，要么在本阶段内补上，要么经你同意后写进第 4 节，作为推迟事项。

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
