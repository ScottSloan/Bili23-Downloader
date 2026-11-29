# Bili23 Downloader 3.x（代号 Next）重构进度看板

> 这份看板是整个重构工程的**唯一进度入口**：当前在哪个阶段、哪些事项等你决定、哪些事项已推迟、下一步做什么，都以这里为准。
> 每个阶段会话**开始时先读**这份文件，**结束时必须更新**这份文件（见第 7 节的约定）。
>
> 最后更新：2026-11-29（P2 开始）

---

## 1. 当前状态

| 项 | 内容 |
|---|---|
| 当前阶段 | **P2 网络与多会话解析**：🔄 进行中 |
| 最近一个阶段的会话 | [P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0)（P2） |
| 下一步 | 按 [P2-checklist](docs/phases/P2-checklist.md) 执行（2026-11-29 确认） |
| 是否有阻塞 | 没有。W16（合规门禁 A2 的摘要表）已填好（PR #520），P2 可以给 `bili23-api` 加入网络层 |
| 代码状态 | `next` 受保护（必须 PR，lint、三平台 test、coverage 五项检查通过才能合并）。P1 完成了 core 的纯逻辑与基础设施：`bili23-domain`、`bili23-naming`、`bili23-api`（仅 URL 识别与 wbi）、`bili23-media`（弹幕、字幕、章节、FFmpeg argv）、`bili23-store`（配置 v1 与迁移）、`bili23-platform`（路径、凭据、时区），以及测试辅助 `bili23-testkit`。黄金样例 351 个。还没有网络层、下载、任务库与界面 |

---

## 2. 阶段总览

> 工期都是估算，假设 1–2 名开发者（见 Plan 第 8 节）。3.0 预计需要 10–13 个月。

### 2.1 工程轨道

| 阶段 | 内容 | 状态 | 会话 | 开始 | 结束 | 阶段报告 |
|---|---|---|---|---|---|---|
| 规划 | 调研、Plan、ADR、设计草案、调研产出物 | ✅ 已完成 | [Bili23 Rust 重构调研规划](claude://claude.ai/epitaxy/local_17c6996e-f3f9-4da0-b94e-afad8597cc7f) | 2026-11-28 | 2026-11-28 | 本看板 + [Plan v0.6](docs/00-refactor-research-plan.md) |
| P0 | 基线与准备：建 `next` 分支、搭 workspace 与 CI 骨架、写黄金样例导出工具、做性能基线 | ✅ 已完成 | [P0：基线与准备（Bili23 3.x）](claude://claude.ai/epitaxy/local_b5fee55f-cb55-4cc8-9866-9fbf63220d43) | 2026-11-28 | 2026-11-29 | [P0-report](docs/phases/P0-report.md)（清单：[P0-checklist](docs/phases/P0-checklist.md)） |
| P1 | core 基础：domain、naming、store、platform 和 media 中的纯函数部分 | ✅ 已完成 | [P1：core 基础（Bili23 3.x）](claude://claude.ai/epitaxy/local_19a0c215-544d-4f18-a832-0843fb11ee36) | 2026-11-29 | 2026-11-29 | [P1-report](docs/phases/P1-report.md)（清单：[P1-checklist](docs/phases/P1-checklist.md)） |
| P2 | 网络与多会话解析 | 🔄 进行中 | [P2：网络与多会话解析（Bili23 3.x）](claude://claude.ai/epitaxy/local_3a33c0d3-cd50-483e-be84-fda593576de0) | 2026-11-29 | — | 清单：[P2-checklist](docs/phases/P2-checklist.md) |
| P3 | 下载、后处理与媒体库 L1 | 未开始 | — | — | — | — |
| P4 | CLI alpha | 未开始 | — | — | — | — |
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
| W6 | 重启后是否恢复解析会话；标签页数量是否设上限 | Plan P2-12、草案 01 待定第 2 项 | 默认不恢复，可以选择开启；不设硬性上限 | P2 |
| W7 | 能否直接加载目标条目所在的页；`order` 的编号口径；会员购课程是否加入 `lesson_id`；后台是否自动展开条目 | 草案 01 待定第 3–6 项 | 见草案 01 | P2（随接口调研一起确认） |
| W8 | 媒体容器中写入 SourceKey 的标签名；Linux 回收站的实现；媒体库的备份策略 | 草案 03 待定第 2、4、5 项 | 见草案 03 | P3 |
| W10 | 进度事件的默认推送频率（暂定每个任务 4 Hz）；`config.schema` 驱动设置页生成的程度 | ADR-006 | P5 实测后定 | P5 |
| W11 | 前端代码规范工具（ESLint + Prettier，或 Biome）；i18n 方案（i18next 或 FormatJS） | ADR-008、Plan P2-13 | P5 前定 | P5 |
| W12 | 对社区的回复：#462 以合规理由关闭；#471 在 2.x 中不合并；PR #492 关闭，需求转入 3.x 媒体库；#266 的承诺已逾期，需要重新说明 | Plan P2-14、6.2 | 按建议处理 | 由你安排 |
| W13 | FFmpeg 产物的许可证是否为 GPL-2.0-or-later | ADR-005、R4 | 需要维护者确认 | P3 前 |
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
| 黄金样例：课堂取流的成功样例 | 推迟到 P2。测试账号已购的课程是 DRM 内容，2.x 按 R3 拒绝；需要找一门不带 DRM 的课堂补录 | P0 报告第 4 节 |
| 黄金样例：会员购课程的解析与取流 | 推迟到 P2。未购买时 2.x 返回"通用错误"；需要一门已购或免费的课程 | P0 报告第 4 节 |
| 黄金样例：Dolby Vision 产物 | 推迟到 P3。用大会员账号取得 DV 流后在本地合成，原始媒体不入库 | P0 报告第 4 节 |
| 性能基线：1600 任务连续 2 小时（#509）、下载吞吐 | 推迟到 P3 开始前。由你用 `tools/perf-baseline`（`gui` 与 `monitor` 子命令）手动测量，结果汇总进 R7 | R7 第 3 节 |
| 性能基线：解析列表的 GUI 渲染；macOS / Linux 基线 | 推迟到 P5 | R7 第 3 节 |
| NSIS 卸载程序签名 | 推迟到 P5，需要 `bundle.windows.signCommand` 钩子 | ADR-005"P0 实测与回填" |
| 安装包与便携版随附 FFmpeg | 推迟到 P3 前，取决于 E5（ffmpeg-build 发布 Release） | ADR-005"P0 实测与回填" |
| 风控纯函数（buvid_fp、bili_ticket 的 HMAC、ExClimbWuzhi，14 个黄金样例） | 推迟到 P2，与网络层一起实现，并按 R5 §7.3 登记合规豁免 | P1 清单 Q10 |
| 弹幕 ASS | 推迟到 P3，与附加内容一起实现（ADR-001 中属于"仅参考"） | P1 清单 Q9 |
| "数据根目录与 Tauri path API 一致"的断言 | 推迟到 P5（需要 Tauri） | P1 清单第 8 项 |
| Linux 上 Secret Service 的真实往返测试 | CI runner 没有 Secret Service，测试标为 `#[ignore]`；由你在 Linux 本机运行一次 `cargo nextest run -p bili23-platform --run-ignored all` | P1 报告第 4 节 |
| FFmpeg 产物比对进入 CI | 推迟到随包 FFmpeg 就绪（E5）之后；在此之前在本机手动运行 `tests/ffmpeg_products.rs` | P1 报告第 2.1 节 |
| `must_use_candidate` 是否收紧 | P1 复审后继续放行，3.0 发布前再复审 | P1 报告第 3.1 节 |

---

## 5. 外部待办（不属于 3.x 本身的工作，但会影响 3.x）

| # | 事项 | 由谁处理 | 影响 |
|---|---|---|---|
| E1 | 2.22.0 发布（日期未定）。发布后把对照基准的冻结点从 `492b87eb` 切换为 v2.22.0 tag，并补登 tag 之前新增的提交 | 你 | ADR-001、porting-ledger |
| E2 | 2.22 发布前：把 PR #503 的正文与 CHANGELOG 对齐（日期、遗漏的条目）；`pyproject.toml` 的 version 还写着 2.20.0 | 你 | — |
| E3 | 2.22 发布后：核对 #494、#507、#509 是否已自动关闭 | 你 | R6 第 3.4 节 |
| E4 | #486：向报告者要一个 BV 号和对应的日志 | 你 | P3 的 CDN 回退设计 |
| E5 | ffmpeg-build 仓库：发布 Release 并附带 `SHA256SUMS`；把 Linux x64/arm64 的构建放进 CI；校验源码包；补充 GPL 许可与源码获取说明；开启 `--enable-ffprobe` | 你 | P3 之前必须完成（ADR-005） |

---

## 6. 下一步：P2 网络与多会话解析

**在新会话中进行。** P1 已完成（报告见 [P1-report](docs/phases/P1-report.md)）。P2 会话开始时，先给出 **P2 执行清单**，你确认后再动手。范围与验收标准以 Plan 8.1 的 P2 行为准，草案如下：

0. **开始前**：W16（合规门禁 A2 的摘要表）已在 PR #520 填好；按 P1 报告第 7 节的提示通读 `bili23-api`、`bili23-domain` 的现有接口。
1. **api 网络层**：reqwest + rustls（平台证书库）；API / 下载 / 探测三个客户端连接池隔离（ADR-003 §2）；超时与按错误码区分的重试（ADR-003 的表，有意差异 D1）；代理（禁用 / 跟随系统 / 手动 HTTP，P2 前三平台实测系统代理探测）；自己实现的 CookieStore（凭据走 `bili23-platform::secret`）；假 CONNECT 代理的连接泄漏回归测试（#509）。
2. **风控**：buvid_fp、bili_ticket、ExClimbWuzhi、`_uuid` / `b_lsid`，对齐 `fixtures/golden/risk/`；wbi 密钥从 nav 获取、按 R5 §8.1 刷新（不落盘）。
3. **登录状态机**：二维码、短信（geetest 的 challenge 由 core 获取）、Cookie 导入、登出（ADR-006 的 `login.*`）。
4. **全部 parser 与取流**：13 类链接（短链展开、`md` 换 season、活动页、列表播放页的 sid 判定），5 种取流接口；对齐 `fixtures/golden/parse/`、`streams/` 的录制回放；补录课堂与会员购课程的成功样例（第 4 节推迟项）。
5. **`bili23-app`**：多 ParseSession（增量与分页推送、事件快照 + seq、封面缓存）；把 `paths::resolve`、`ConfigStore`、`tz::local_time_zone` 组合起来；UUIDv7 的 ID 生成。
6. **`bili23 dev parse`**：开发用 CLI 子命令；规范化树 JSON 与 2.22 的差分工具。
7. **期间要定**：W6（会话恢复与标签上限）、W7（草案 01 待定 3～6 项）；`parse.add_urls` / `parse.add_sources` 的命名；SourceKey 中只有 bvid 的未展开条目（R1 C10）；`NET_*` 错误码细分。
8. **结束时**：写阶段报告 `docs/phases/P2-report.md`，更新本看板。

验收（Plan 8.1）：
- 录制回放全绿；
- 本地手动运行的真实接口冒烟中，95% 以上与 2.22 一致，差异逐条登记（不在 CI 中运行，ADR-007）；
- 多会话并发解析互不干扰；
- #509 场景不泄漏连接。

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
5. **阶段验收**以 Plan 第 8 节中该阶段的"验收标准"为准。没有通过的项目，要么在本阶段内补上，要么经你同意后写进第 4 节，作为推迟事项。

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
