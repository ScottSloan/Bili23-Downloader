# 推迟事项总表

> 状态：**v1.6（2026-12-04，对照基准切换到 v2.22.0）**。v1.6 新增 P5-32（剪贴板与分享文案中提取链接，2.x #525）、P5-33（GUI 产物启动自检，2.x #571）、P5-34（不支持系统主题通知时降级，2.x `51bd0389`），P5-30、P5-31 的 2.x 提交哈希按 tag 更正（第 5.5 节）。v1.5（2026-12-04，对齐 2.x #569 等冻结点之后的提交）新增 P5-30（GUI 未登录下载确认，2.x #544）、P5-31（退出时交出剪贴板，2.x #563），P5-26 的键名随 `download.cdn_mirrors` 更新（第 5.4 节）。v1.4（2026-12-01，CLI 易用性第 2 轮）新增 P5-27、P5-28、POST-05、MAN-07、NO-09（第 5.3 节），P5-28 在同一轮中修复、结案为 DONE-34；之后按维护者的要求登记 P5-29（CLI 多语言）。v1.3（U 轨道前的文档整理）结案 L31-04（DONE-33），新增 P5-24～P5-26（第 5.2 节）。v1.2 关闭 P4 组（第 3.1 节；15 条完成，移入第 4 节 DONE-18～DONE-28、DONE-30～DONE-32），P4-06 转为 MAN-05，新增 P5-22、P5-23、MAN-06。v1.1 加入文档核对新增的 15 条（第 1 节）。维护者确认第 2 节的 10 条全部按建议处理；STATUS 第 4 节已改为按去向分组的精简版，第 5 节的过时说法已同步修改。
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
| P4（CLI alpha） | 0 | 0 | 0 |
| P5（GUI，3.0 beta） | 33 | 14 | 10 |
| P6（3.0 正式版之前） | 7 | 3 | 2 |
| 3.1 及以后 | 3 | 0 | 0 |
| 3.0 之后（P7、直播、其他 backlog） | 5 | 0 | 1 |
| 等素材再补录 | 6 | 2 | 0 |
| 需要你在本机手动操作 | 7 | 1 | 3 |
| 永久不做 | 9 | 2 | 0 |
| **合计（仍需跟踪）** | **70** | **22** | **16** |
| 已完成或已结案（第 4 节，移出跟踪） | 34 | — | — |

"其中经拍板"一栏：v1.1 只计第 2 节的拍板；自 v1.2 起也计入 P4 清单中经维护者确认的去向（Q7 → P5-22、Q8 → P5-23、Q12 → MAN-05，以及 MAN-06）。v1.3 新增的 P5-24～P5-26 与 L31-04 结案经维护者在文档整理中确认，不计入此栏。v1.5 的 P5-30、P5-31 与 v1.6 的 P5-32～P5-34 是对齐执行清单中经维护者确认的去向，计入此栏。

**2026-12-04 对照基准切换到 v2.22.0**（v1.6）：v2.22.0 已于 2026-12-04 发布，是 2.x 的最后一个版本，对照基准由 `492b87eb` 改为该 tag（ADR-001 文末注记）。`492b87eb..v2.22.0` 中另有 #525 与 #571 两组没有登记（ledger 第 26～29 行）：网页版稍后再看链接与裸 ID 的边界已在 3.x 实现；剪贴板提取链接登记为 P5-32，GUI 产物启动自检为 P5-33，系统主题监听的降级为 P5-34。发版前 2.x 开发分支被改写过，P5-30、P5-31 引用的提交哈希按 tag 更正。

**2026-12-04 对齐 2.x 冻结点之后的提交**（v1.5）：2.x 开发分支在 `492b87eb` 之后有 4 个提交（ledger 第 22～25 行）。CDN 探测重构（#569）在 3.x 中实现并有测试；#544 的 CLI 部分实现为一行提示，GUI 的确认对话框登记为 P5-30；#563（退出时剪贴板被清空）只与 GUI 的退出方式有关，登记为 P5-31。P5-26 中的键名改为 `download.cdn_mirrors`（`cdn_mirrors_cn / _ov` 已合并）。

**2026-12-01 CLI 易用性第 2 轮**（v1.4）：维护者让 AI 模拟真实用户、对照 BBDown 实测 CLI，问题清单 B1～B24 的执行清单全部按建议确认。新增 P5-27（单页帮助与命名变量全表，B24）、P5-28（`--proxy` 与 `config set` 同一次运行会把临时代理写进配置文件，本轮读码发现；你决定一起修，已结案为 DONE-34）、POST-05（CLI 交互式选流，B22）、MAN-07（中断后 0 字节 `.part` 的复现，B20）、NO-09（MP4Box 等第二种混流工具，B23）。改动见 ADR-006 文末"CLI 易用性补丁第 2 轮"与 `docs/cli.md`。

**2026-12-01 U 轨道前的文档整理**（v1.3）：对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对全部文档。L31-04 结案（#564 之后嵌入主文件只用 jpg / png，另存为 webp / avif 时按 jpg 再取一次，3.x 不再把 avif 封面交给 FFmpeg 嵌入 MP4）；新增 P5-24（日志 span 与事件覆盖面）、P5-25（查重策略 `find_first` 没有实现）、P5-26（`config set` 对未设置的可选数组键不按逗号拆分）。修改的文档见第 5.2 节。

**2026-12-01 P4 收尾**：P4 组 16 条中 15 条完成（P4-01～05、07～14 各为 DONE-18～28、30、31，P4-15 与 P4-16 合为 DONE-32；DONE-29 是 P5-17 中提前在 P4 完成的日志脱敏部分），P4-06 按实际情况转为 MAN-05；P4 清单确认时移出的两项登记为 P5-22（`naming.*` 用例与通知收件箱）、P5-23（`config import`），Unix 0600 的真机核对登记为 MAN-06。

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
| 3.0 发布后 2.22.x 继续提供下载 N 个月（N 待定） | Plan 8.2"回滚策略" | 记入 STATUS 第 3 节，截止 3.0 正式版（2.x 的最后一个版本是 v2.22.0） |

## 3. 按去向分组

### 3.1 P4（CLI alpha）

**已全部关闭（2026-12-01，P4 收尾）**：15 条完成，移入第 4 节 DONE-18～DONE-32；P4-06 转为 MAN-05。原表格见本文的 Git 历史（v1.1）。

### 3.2 P5（Tauri GUI，3.0 beta）

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| P5-01 | NSIS 卸载程序签名（`bundle.windows.signCommand`） | 仍有效 | STATUS §4；ADR-005"P0 实测与回填"；P0 报告 §4 | |
| P5-02 | "数据根目录与 Tauri path API 一致"的断言 | 仍有效 | STATUS §4；P1 清单第 8 项；P1 报告 §4 | |
| P5-03 | 登录的真实流程：短信（WebView 中完成极验）；扫码真实走查；扫码与短信接口字段的人工核对 | 仍有效；**可合并** | STATUS §4（短信）；P2 清单 Q12、第 4 项"风险"；P2 报告 §4（扫码 U5 ☆） | 短信已登记，扫码与字段核对未登记，合成一条。P4：CLI 只做扫码与导入 Cookie（P4 清单 Q6），扫码已在干净环境验收中真实走过一次（P4 报告 §2） |
| P5-04 | 自定义命名规则的存储（`naming.bindings` 指向的规则库）与 `naming.import_v2` 的入口 | 已完成（2026-12-23，P5 收尾时移入已完成） | STATUS §4；P3 报告 §3、§7 | `crates/app/src/naming_rules.rs`；规则存在配置目录的 `naming-rules.json`；`crates/app/tests/naming_rules.rs` |
| P5-05 | GUI 侧性能：解析列表渲染、冷启动、常驻内存，加上 WebView 后重测峰值内存 | 仍有效；**可合并** | STATUS §4（GUI 渲染）；R7 §3、§4；R7 §5.2；P3 清单 Q16③ ☆ | |
| P5-06 | macOS / Linux 的性能基线 | 前提被取代 → **已改写**（拍板 #5） | STATUS §4；R7 §3 | 有实机时在本机测；没有就不做，3.0 发布清单注明只有 Windows 的基线 |
| P5-07 ☆ | 解析会话按总内存预算触发休眠 | 仍有效 | 草案 01 §9；P2 清单 W6 | 与 STATUS 第 3 节 W10 一起在 P5 实测后定 |
| P5-08 ☆ | 账号侧列表 P11～P13（本人的收藏夹、订阅合集、追番）的 app 用例与命名 | **已完成（2026-12-23）**：收藏夹与订阅为 `account.folders`，追番追剧为 `account.follows`（按页） | P2 清单第 6 项；R5 §9 第 2 项 | 追番接口还没有用真实账号跑过；录制归入阶段收尾 |
| P5-09 ☆ | `cache.db`：有缩略图索引或界面状态缓存的需求时再建 | 仍有效 | P3 清单 Q14 | |
| P5-10 ☆ | ADR-002 的 P5 验收：Tauri 平台配置项、WebView2 `EBWebView` 的实际位置、与 2.22 并存安装、"检测到已安装的 2.22"的提示 | 仍有效；**前提部分被取代** | ADR-002"验证方式（P5 验收）"、第 3 节 | 原文写"只能在干净的虚拟机或 CI runner 上验证"，CI 不再跑测试，只剩本机虚拟机 |
| P5-11 ☆ | macOS entitlements 最小化（原则上不再需要 `allow-unsigned-executable-memory`、`disable-library-validation`）实测 | 仍有效 | ADR-005 §2 签名表 | |
| P5-12 ☆ | `.gitignore` 补 `apps/gui/**/dist/` | **已完成（2026-12-23）**：`.gitignore` 已有 `/apps/gui/**/dist/` | 审计 D.4 | 前端构建产物 |
| P5-13 ☆ | Plan 6.2 排在 P5 的验证：#508 Win11 云母效果、#471 VoiceOver 冒烟、macOS 全屏标题栏 | 仍有效 | Plan 6.2；ledger 第 3 行 | 进 U2 spike 与发布前人工走查清单 |
| P5-14 ☆ | ledger 中留给 P5 的收尾：第 4 行界面性能预算复测、第 12 行"并行合并"的设置页说明、第 2 行 2.22 译文用语表作为 i18n 参考词表 | 仍有效 | ledger 第 2、4、12 行 | |
| P5-15 | 首个 `v3.*` tag 前：验证 #555 的修复（macOS 两种架构、Linux AppImage 的 FFmpeg 核对）；`cargo xtask pre-release` 第一次完整运行 | 仍有效 | STATUS §4（#555）；P3 报告 §2.5、§4；审计 F 节"验证"☆ | 拍板 #6：P4 不发 tag，留在 P5；推 tag 前先在本机跑 `pre-release` |
| P5-16 ☆ | 前端测试（Vitest、Playwright 视觉回归、tauri-driver）原计划在 CI 中运行，前端 lint 与类型检查"每次提交跑" | **前提被取代** | Plan 10.2、10.4；R4 第 206 行；ADR-008"测试" | 按 ADR-009：前端 lint 与类型检查可以进 CI（静态），组件测试与端到端在本机运行并纳入 `pre-release` |
| P5-17 ☆ | `bili23 doctor --bundle` 导出脱敏诊断包 | **已完成（2026-12-23）**：`crates/app/src/bundle.rs`，设置页"诊断"有同样的入口 | Plan 10.3"可观测性" | 自检结果、`config.export`、最近 7 个日志与崩溃报告；全部文本再过一遍 `redact`，用户目录换成 `~`；凭据库与各数据库不进包 |
| P5-18 ☆ | 解析列表的库内状态与任务状态：节点没有 `library_state` / `task_state` 字段，没有订阅 `library.item_changed` 去发 `NodesUpdated`；目前只有选择表达式 `not-in-library` 会查库 | 已完成（2026-12-23，P5 收尾时移入已完成） | 草案 01 §3、§10；草案 03 §6.3、§10；`crates/domain/src/session.rs:109-121` | P4 没有做（`parse` 不输出库内状态，CLI 用 `library lookup` 查询），随 GUI 在 P5 做；实现：`crates/app/src/item_states.rs`，由宿主启用，CLI 不变 |
| P5-19 ☆ | `task.queue_drained` 的事件类别：ADR-006 写"通知"，代码是 `EventClass::State` | 仍有效 | ADR-006 §4；`crates/domain/src/event.rs:106` | 与 W10（进度事件频率）一起定 |
| P5-20 ☆ | 解析会话中设计了、P2/P3 没有实现的部分：默认勾选策略（2.x 的 `auto_select_mode`，现在是"有目标取目标，否则全选"）；平铺投影中的分组标题项（现在只有条目）；`parse.background_resolve` 只有配置键、没有功能；`SourceStateChanged` 的"重定向""等待 wbi 密钥"子状态；节点的 `flags`（`ItemFlags`：试看、合作、充电等）只定义了类型，没有挂到任何节点或条目 DTO 上；休眠清扫 `sweep_dormant` 与启动恢复 `restore_sessions` 要由宿主主动调用 | 部分完成：默认勾选策略已实现（`parse.default_selection`，2026-12-23），`parse.background_resolve` 已实现（`crates/app/src/background.rs`，2026-12-23），休眠清扫与启动恢复由 GUI 宿主调用；其余仍有效 | 草案 01 §3.2、§3.4、§6、§7、§9、§10；`crates/app/src/session.rs:407-411`、`parse_ops.rs:496,796,948`；`crates/domain/src/content.rs` 的 `ItemFlags` | GUI 宿主负责定时清扫与启动恢复 |
| P5-21 ☆ | GUI 的名称：`tauri.conf.json` 的 `productName` 与窗口标题是"Bili23 Downloader Next"，ADR-002 要求界面显示名为"Bili23 Downloader"；Linux 包名 `bili23`、desktop 文件与 WM_CLASS 用 `com.scottsloan.bili23.next` 没有配置覆盖，要实际构建核实 | 仍有效 | ADR-002 §1；`apps/gui/src-tauri/tauri.conf.json`；`tauri.release-linux.conf.json` | P0 空壳的遗留 |
| P5-22 | App 的 `naming.variables / preview / validate` 用例与通知收件箱 `notice.pending / dismiss`（原 P4-08 的一部分） | 已完成（2026-12-23，P5 收尾时移入已完成） | ADR-006 §2；P4-08 | 没有 CLI 命令使用，与命名编辑器、通知界面一起做；实现：`crates/app/src/notices.rs`、`crates/domain/src/notice.rs` |
| P5-23 | `bili23 config import` / 设置页导入配置：迁移与校验 | **已完成（2026-12-23）**：`App::config_import`；先迁移、校验，再备份并整份替换；代理用户名、附加文件限定词在文本里没有时沿用现有的，绑定到本机没有的命名规则时改回内置 | P4-03；ledger 第 17 行 | 自定义命名规则不在配置里，不随导出带走 |
| P5-24 | 日志的 span（`session_id`、`task_id`、`url_kind`）与事件覆盖面：P4 只记了任务结束、风控信号、接口失败等少数事件，没有任何 span；按天滚动的日志文件由 `tracing-appender` 创建，没有单独收紧为 0600（只收紧了日志目录 0700，崩溃报告为 0600） | 仍有效（2026-12-01 登记） | P4 报告 §4 第 7 条；P4 清单 2.3 节；Plan 10.3；`crates/app/src/logging.rs` | 随 GUI 的诊断需求补充；与 P5-17 的诊断包一起做 |
| P5-25 | 查重策略 `find_first`（"文件缺失"时先查找文件）没有实现：配置为 `find_first` 时，流水线不查找，交互时当作询问、非交互时跳过；而回答时 `task_resolve_conflicts` 拒绝 `proceed` 与 `find_first`，"缺失"情形只剩"跳过"可选，用户没法选重新下载。默认值 `proceed` 不受影响 | **已完成（2026-12-23）**：第 2 检查点遇到"缺失"且策略为 `find_first` 时，在这个任务的保存位置里查找一次，找到的按新的情形重新判定，找不到就照常下载；非交互时同样查找 | 草案 03 §6.2；`crates/domain/src/library.rs` 的 `DedupCase::allowed_actions`；`crates/app/src/pipeline.rs` 查重第 2 检查点；`crates/app/src/tasks.rs` 的 `task_resolve_conflicts` | 二选一：实现查找（复用 `library.find_moved`），或先从可选值中去掉 `find_first` |
| P5-26 | `config set` 的"数组键接受逗号分隔"只在键当前已有数组值时生效；未设置的可选数组键（`download.cdn_mirrors`，2026-12-04 之前是 `cdn_mirrors_cn / _ov`）会被当作字符串，报 `CFG_INVALID` | **已完成（2026-12-23）**：按 schema 中的类型判断是否拆分 | `crates/app/src/config_ops.rs` 的 `config_set`；`docs/cli.md` 第 4 节 | 按 schema 的类型判断是否拆分 |
| P5-27 | 能一次看完的单页帮助（BBDown 的帮助含文件名变量全表）：`bili23 --help` 目前只有命令、全局选项与退出码，完整说明在 `docs/cli.md` | 仍有效（2026-12-01 登记，B24） | CLI 易用性第 2 轮 | 命名变量要等规则可以自定义（P5-04）与 `naming.variables` 用例（P5-22）之后才有意义，届时加 `bili23 help naming` 或单页帮助 |
| P5-29 | CLI 的多语言（English、简体中文、繁体中文，与 2.x 的语言范围相同：2.x 以英文为源文，另有 `zh_CN`、`zh_TW` 两份译文，`src/res/i18n/`）。现状：CLI 的文案全部写死为简体中文（P4 清单 Q9），约 290 处中文字面量（`msg.rs` 的错误码表、`wait.rs` / `show.rs` / `cmd/*` 的输出）加上 clap 帮助文本（doc 注释，编译期常量）；配置中没有界面语言的键，`AppOptions::locale` 固定传 `zh-CN`。`--json` / `--jsonl` 的结构与语言无关，不受影响 | 仍有效（2026-12-01 登记，维护者提出） | 2.x 多语言；P4 清单 Q9；STATUS W11；Plan P2-13 | 技术上可行，推迟的原因是要与 GUI 共用一套译文与方案：等 W11 在 P5 执行清单中定下 i18n 方案（Plan P2-13 提过 Fluent ftl / JSON，W11 写的是 i18next / FormatJS）后一起做。要做的：文案改为按键查表（错误码表天然就是键）；语言来源的优先级（`--lang` / 环境变量 > 配置的界面语言 > 系统语言 > English）；clap 帮助在运行时按语言替换（`Command::mut_arg` / `about`）；附加文件限定词已按语言区分（W4），不受影响；繁中译文可以参考 2.22 的 `zh_TW` 词表（P5-14） |
| P5-30 | GUI 的"未登录下载确认"（2.x #544，`6004ca05`；登记时按开发分支写作 `6efedafc`，发版前被改写）：未登录或登录已失效、且要下载音视频流时，在创建任务的各个入口（解析页的下载按钮、"作为单个视频下载"、分P选择）弹出确认：登录（成功后继续下载）/ 仍然下载 / 取消；默认开启，可以勾选不再提示，在设置中重新开启（界面偏好，不进 core 配置） | **已完成（2026-12-23）**：`AnonymousDownloadDialog`；3.x 的 GUI 只有解析页一个创建入口，只下载附加文件时不询问 | ledger 第 24 行；2.x `src/gui/dialog/misc/download_without_login.py` | CLI 已有一行提示（`hint_if_anonymous`）；登录状态用 `login.status`，GUI 可用 `auth.state_changed` 事件缓存，避免每次多一次 nav |
| P5-31 | GUI 退出时交出剪贴板（2.x #563，`2c973b24`；登记时按开发分支写作 `be242c38`，发版前被改写）：2.x 以 `TerminateProcess` 结束进程，跳过了 `OleFlushClipboard`，复制后立即退出时粘贴为空。Tauri 的退出流程不同，要在 U2 / P5 确认剪贴板写入方式（`tauri-plugin-clipboard-manager` 或前端 `navigator.clipboard`）与退出方式组合下数据不丢 | 待走查（2026-12-23）：界面只用 `navigator.clipboard`（只有"复制标题"一处），宿主只读不写，正常退出经 Tauri 事件循环，不强行结束进程。【推断】Chromium 在 Windows 上复制时立即交出数据，不会丢；还没有实测 | ledger 第 23 行 | 加入发布前人工走查清单：复制链接、路径后立即退出，粘贴不为空（Windows 为主，macOS / Linux 有实机时补） |
| P5-32 | 从剪贴板或分享文案中提取链接（2.x #525，`2a887959`、`5a32b7cf`）：有完整的 B 站链接（`bilibili.com`、`b23.tv`、`bili2233.cn`）就取这条链接，字符白名单取 RFC 3986；文字中有非 B 站的 http 链接时整段放弃，不再从中抠裸 ID；没有链接时按链接规则搜索，裸 ID 只取 ID 本身；最后去掉末尾的英文标点、引号与星号。2.x 只用在剪贴板监控，3.x 的 GUI 粘贴框、剪贴板监控与 CLI 读标准输入都可以用 | 已完成（2026-12-23，P5 收尾时移入已完成） | ledger 第 26 行；2.x `src/gui/interface/parse.py` 的 `CLIPBOARD_URL_RE` 与 `test/test_clipboard_parse.py` | 提取逻辑放在 core（`bili23-api::url`，ADR-008：前端不写业务逻辑），移植 2.x 的 `test_clipboard_parse.py` 用例；CLI 的 `find_links` 目前按空白切分，可一并改用。2026-12-23：2.x #584（`8154cc02`）收紧了自动识别的规则，以 ledger 第 34 行为准。实现：`crates/api/src/url.rs` 的 `find_links` / `split_inputs`（主动输入）与 `auto_link`（剪贴板） |
| P5-33 | GUI 产物的启动自检（2.x #571 的 `--self-check`）：发布流程在各平台产物上启动一次，检查单实例、WebView、凭据库、随包 FFmpeg 与 SQLite，失败即中止发布。2.x 靠它发现了 macOS 运行时缺少 keyring 依赖、凭据静默退回明文的问题 | **已实现（2026-12-23），流水线待验证**：`--self-check <报告.json>`（`apps/gui/src-tauri/src/self_check.rs`），`release.yml` 在 Windows 便携版、macOS dmg、Linux deb 上各运行一次。本机用开发构建验证过通过与缺 FFmpeg 两种结果；三个平台的流水线步骤要等下一个测试 tag。单实例插件在自检时不启用，另行实测 | ledger 第 27 行；2.x `src/util/misc/self_check.py`、`scripts/verify_package.py` | 与 P5-15（首个 `v3.*` tag 前的验证）一起做；CLI 产物 `release.yml` 已运行 `--version`，可加 `doctor --json`。3.x 的凭据库不可用时明确报错，不回落到明文（ledger 第 17 行） |
| P5-34 | 跟随系统主题时，系统不提供主题变化通知（Windows Server、Windows 10 1607 之前、macOS 10.14 之前）只降级为不跟随，不崩溃、不刷错误日志（2.x `51bd0389`：darkdetect 的监听线程在这些系统上一启动就抛异常退出） | 仍有效（2026-12-04 登记） | ledger 第 28 行 | U2 / P5 确认 Tauri 主题 API 在这些系统上的行为；加入发布前人工走查清单（有对应环境时） |

### 3.3 P6（媒体库 L2，3.0 正式版之前）

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| P6-01 | 媒体库 L2：文件监听、后台定期检查、盘符变化时提示更新根目录、接管文件的变体由 ffprobe 补全 | 仍有效；**可合并** | STATUS §4；草案 03 v0.3 修订第 2、4、5 条；P3 清单 Q13 | 与 Plan 6.2 的"PR #492 媒体信息（ffprobe）""#498 一键刷新元数据"同属 P6 范围，合成一条 |
| P6-02 ☆ | SourceKey 标签的播放器（mpv、VLC、PotPlayer）与媒体服务器（Jellyfin、Kodi）兼容性核对 | 已过期 → **并入 P6 验收**（拍板 #7） | P3 清单 3.1 节 W8-1 | 媒体服务器部分随 Plan 8.1 P6 的"Jellyfin / Kodi 识别 NFO"验收；播放器部分在 P5 有了 GUI 后顺手做 |
| P6-03 | `must_use_candidate` 是否收紧 | 仍有效 | STATUS §4；P1 报告 §3.1 | 3.0 发布前复审 |
| P6-04 | 过程文档（STATUS、`docs/phases/`、`docs/research/`、`docs/design/`、Plan、porting-ledger，以及本文）停止跟踪，同步改 CLAUDE.md | 仍有效 | STATUS §4；审计 F 节 | 本文也属于过程文档 |
| P6-05 | ledger 第 19 行（#509 的 1600 任务经代理 2 小时）仍为"待实现"，与 ledger 规则 4 冲突 | 仍有效 | ledger 第 19 行、"登记规则"第 4 条 | 拍板 #8 选 A：3.0 发布前跑一次长测（MAN-03），通过后改为"已覆盖" |
| P6-06 ☆ | 小重构：`crates/api/src/parse/{bangumi,cheese,lesson}.rs` 之间 8 处、`playurl/{mod,urls}.rs` 3 处重复 | 仍有效（可选） | 审计 B.3 | "P4 之后可选"，不阻塞 3.0 |
| P6-07 ☆ | 媒体库 L1 未完成的细节：`MediaGroup` 只登记番剧季（合集、投稿、课程组在 L2 补全）；课堂的 `tvshow.nfo` 以无组登记、后续条目不关联，可能与"共享文件只在最后一个关联者删除时才删除"冲突（待确认）；合并失败后"保留原始文件、放弃合并"没有找到用户入口（待确认） | 仍有效 | 草案 03 §1、§2、§7、§8；`crates/app/src/pipeline.rs` 的 `groups_of` 与写 `tvshow.nfo`（`NfoKind::TvShow`）处 | |

### 3.4 3.1 及以后

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| L31-01 | 媒体库 L3：TMDB 刮削 | 仍有效 | STATUS §4；Plan P0-5、7.6 | 接入方式见 STATUS 第 3 节 W14 |
| L31-02 | backlog：动态 / 专栏 / 文集（#266 / #300）、收藏夹展开合集（#501）、多音轨（#419） | 仍有效 | STATUS §4；Plan 6.2 | #266 的对外说明见 W12 |
| L31-03 | 空间、收藏夹、历史、稍后再看的筛选与排序参数，以及依赖它的 `parse.replace_source` | 仍有效；**可合并** | STATUS §4（两行）；Plan 6.2（TODO.md）；P2 报告 §3；ADR-006"P2 落地的细节" | STATUS 中两行合成一行 |

### 3.5 3.0 之后

| 编号 | 事项 | 状态 | 出处 | 备注 |
|---|---|---|---|---|
| POST-01 | 直播录制；需要 HLS-TS 时在组件清单中加 `mpegts`、`aac_adtstoasc` | 仍有效 | STATUS §4；补充 8；R3；ADR-005 §3 注 | 下载引擎的 Source 抽象已预留 |
| POST-02 | P7：daemon、Docker（#487）、MCP、订阅（#495） | 仍有效 | STATUS §4；Plan P0-4 | |
| POST-03 | 多账号切换 | 仍有效 | STATUS §4；P2 清单 Q2 | 存储已按 uid 区分 |
| POST-04 | Web 端 Cookie 自动刷新 | 仍有效；**3.0 之后**（拍板 #9） | STATUS §4；P2 清单 Q12 | P5 实测中登录态过期很频繁时再提前 |
| POST-05 | CLI 交互式选流（BBDown `-ia`：解析后在终端里逐项选画质、编码、音质） | 仍有效（2026-12-01 登记，B22） | CLI 易用性第 2 轮 | GUI 在 P5 本来就是交互式选择；CLI 现在用 `parse --streams` 看可选的流，再用 `--quality / --codec / --audio` 指定 |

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
| MAN-05 | Plan 8.1 P4 验收"三平台干净环境完成登录 → 解析 → 下载 → 合并 → 入库"中的 macOS / Linux（原 P4-06） | P4 只在本机 Windows 完成（P4 报告 §2） | Plan 8.1 P4 行；P4 清单 Q12 | 有实机时按 P4 报告 §2 的步骤各走一次；3.0 发布前至少做一次 |
| MAN-06 | 非 Windows 平台上数据文件 0600、目录 0700 的真机核对（`bili23_platform::perm`；单元测试 `unix_modes` 只在 Unix 上运行） | P4 实现，本机是 Windows 测不到 | P4-03；ledger 第 17 行 | 有实机时运行一次 `cargo xtask pre-release`，并用 `ls -l` 看一眼数据目录 |
| MAN-07 | 中断后留下 0 字节 `.part` 的复现（B20）：`.part` 一创建就 `set_len` 到总大小（`crates/download/src/fetch.rs` 的 `prepare_part`），读码看不出 0 字节从何而来 | 等现场信息（2026-12-01 登记） | CLI 易用性第 2 轮 | 需要评测者的目录列表（文件名、大小）与操作顺序；或经你同意用一个公开视频在本机复现。按设计，没有结束的任务的 `.part` 是断点，任务完成、取消、删除时清理 |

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
| NO-09 | MP4Box 等第二种混流工具（BBDown 可以改用 MP4Box，B23） | ADR-005 §3（只用随包 FFmpeg，组件清单只有一份） |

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
| DONE-15 | `download.max_concurrent_tasks` 默认值（实测后给建议） | P3 清单 Q6 | 结案：保持 1。2026-12-01 CLI 复测再次提出"合集下载默认串行"，你决定仍保持 1，加 `-j/--jobs` 只对一次运行生效 | P3 报告 §4；ADR-006"CLI 易用性补丁第 2 轮"第 7 条 |
| DONE-16 | FFmpeg 组件需求清单、锁定文件（E5 的后续事项） | E5 | 已完成 | `docs/ffmpeg-components.md`；`tools/ffmpeg.lock.toml` |
| DONE-17 | ledger 第 1、16、17 行（凭据部分）已实现，状态仍写"待实现" | P0 / P1 | 已完成，只需改状态 | 第 1 行：`crates/naming/src/validate.rs`（时间变量缺少 `date` 时校验失败）；第 16 行：`.github/workflows/release.yml` 的"提交公证（不等待）""轮询公证结果"（PR #510）；第 17 行：`crates/platform/src/secret.rs` 的 `keyring_store_roundtrip`、`dpapi_file_roundtrip`（PR #517）。第 17 行的权限与导出部分拆到 P4-03 |
| DONE-18 | P4-01 契约类型移到 domain（媒体库、登录、任务、`StreamSelection`），App 公开签名只用契约类型 | P4 | 已完成 | ADR-006"P4 落地的细节"；`crates/domain/src/{account,library,task,system}.rs` |
| DONE-19 | P4-02 同一用例在 App 与 CLI 两条路径上的契约测试（Tauri 一路在 P5） | P4 | 已完成 | `apps/cli/tests/e2e.rs` 的 `download_dedup_and_contracts`（`library.lookup`、`task.get`、`config.get` 两路结果逐字段相同） |
| DONE-20 | P4-03 非 Windows 平台权限 0600 / 0700、导出的配置不含凭据 | P1 → P4 | 已完成（真机核对见 MAN-06） | `crates/platform/src/perm.rs`；`bili23_store::export_toml`；ledger 第 17 行 |
| DONE-21 | P4-04 `bili23 completions`、panic hook 写本地崩溃报告 | P4 | 已完成 | `apps/cli/src/cmd/system.rs`；`apps/cli/src/main.rs`；`bili23_app::logging::write_crash_report` |
| DONE-22 | P4-05 字幕 ASS 的换行写成 `\N` | P1 → P4 | 已完成，有意差异 D23 | `crates/media/src/subtitle.rs` 的 `ass_text`；`crates/media/tests/golden.rs` 的 `D23_CASES` |
| DONE-23 | P4-07 退出码与非交互（W21-a） | P4 | 已完成；批量"全部失败且退出码相同时用那个退出码"的细化已定（W22，2026-12-01） | `crates/domain/src/error.rs`；`apps/cli/src/exit.rs` 的 `for_batch`；`apps/cli/tests/e2e.rs` 的 `exit_codes` |
| DONE-24 | P4-08 App 的 `config.*`、`system.*`（含组件核对、检查更新） | P4 | 已完成；`naming.*` 与通知收件箱转 P5-22 | `crates/app/src/{config_ops,system_ops}.rs`；`crates/app/tests/system.rs` |
| DONE-25 | P4-09 契约格式（W21-b）：`schemars` 进 D1 白名单、DTO 的 JSON Schema 快照、`schema_version` 只在封套与 CLI 顶层 | P4 | 已完成 | `xtask/deps-rules.toml`；`crates/domain/tests/snapshots/contract_snapshots__dto_schemas.snap` |
| DONE-26 | P4-10 `task.create` 的编排与会话内去重（W21-c） | P4 | 已完成 | `App::prepare_selection`；`CreateReport.duplicates` |
| DONE-27 | P4-11 查重策略的配置键、非交互开关、覆盖 / 替换语义 | P4 | 已完成 | 配置 `[library.dedup]`；`Library::retire_variants`；`--on-exists` |
| DONE-28 | P4-12 `tracing` 日志栈 | P4 | 已完成 | `bili23_app::logging`（stderr + 按天滚动文件，保留 14 天，写出前脱敏） |
| DONE-29 | 日志脱敏的守护测试（原在 P5-17 中） | P5 → P4 | 已完成 | `logging::tests::redacts_secrets`、`crash_report_redacted_and_pruned` |
| DONE-30 | P4-13 数据目录跨进程锁 | P4 | 已完成 | `crates/platform/src/lock.rs`；`IO_ENGINE_BUSY`；`crates/app/tests/tasks.rs` 的 `engine_lock_and_manage_mode` |
| DONE-31 | P4-14 风控对下载队列的暂停与降速 | P4 | 已完成 | `Engine::set_held`；`ApiClient::slow_down`；`slow_mode_serializes_and_spaces_requests`、`held_engine_does_not_dispatch_until_released` |
| DONE-32 | P4-15 `pre-release` 跑 CLI 测试时开 `dev` 并设严格变量；P4-16 后缀预留接上 `longest_suffix`、误导的注释与 xtask 用法 | P4 | 已完成 | `xtask/src/pre_release.rs`；`crates/app/src/pipeline.rs` 的 `reserved_suffix` |
| DONE-33 | L31-04 MP4 的 avif 封面会失败（随包 FFmpeg 没有 AV1 软件解码器） | 3.1 及以后 | 结案：#564 之后 3.x 嵌入主文件只用 jpg / png，另存格式为 webp / avif 时按 jpg 再取一次，不会把 avif 交给 FFmpeg 嵌入；FFmpeg 本身的限制仍记在 `docs/ffmpeg-components.md`"已知限制" | `crates/app/src/pipeline.rs` 的 `fetched_cover_ext` 与嵌入封面处 |
| DONE-34 | P5-28 同一次运行中给了 `--proxy` 又执行 `config set` / `config reset` 时，临时代理被写进配置文件 | P5 | 结案（2026-12-01，CLI 易用性第 2 轮）：`App::start` 留下覆盖之前的代理配置，`config.get / set / reset / export` 以去掉临时覆盖的配置为准（`App::saved_config`），写回后在内存中重新套上临时代理 | `crates/app/src/lib.rs`、`crates/app/src/config_ops.rs`；`crates/app/tests/system.rs` 的 `proxy_override_stays_out_of_config_file` |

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

### 5.2 U 轨道前的文档整理（2026-12-01，v1.3）

对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码，核对全部文档；只改文档与两处配置文件的注释，代码没有改动。

| 文档 | 处理 |
|---|---|
| STATUS、CLAUDE.md | 写入"先做 U0 → U1 → U2，再开 P5"与 U 轨道 / P5 前的准备事项（STATUS 第 6 节）；新增 W23；W11 改为在 P5 执行清单中定 |
| Plan | 附录 B 补记 P4 的落地情况，新增 B-13（U 轨道的先后）；B-12 补 P3 的长测 |
| ADR-000、002、003、004、005、006、007、009，ADR README | 文末追加注记（P4 之后已过时的注记、与实现的出入、CI 触发方式、分支命名）；README 补上允许追加的节的类型 |
| 草案 01～03、设计 README | 差异一节补 P4 与 #564 的变化，更正章节号与行号；草案 02 就地更正后缀预留、覆盖 / 替换、封面与字幕文件名 |
| `docs/cli.md` | Ctrl-C、进度条、`--streams` 默认值、数组键的说法 |
| ledger、`docs/ffmpeg-components.md`、调研 R1 / R4 / R5 / R7 与 README | 更正过时说法与死链 |
| CONTRIBUTING、PR 模板、`fixtures/README.md`、根 README | 本地测试与检查命令对齐 CI 与 `pre-release`；分支命名按实际；`products/` 与 `v3/` 分开说明 |
| `.gitignore`、`tools/ffmpeg.lock.toml` | 只改过时的注释 |

### 5.3 CLI 易用性第 2 轮（2026-12-01，v1.4）

| 文档 | 处理 |
|---|---|
| ADR-006 | 文末追加"CLI 易用性补丁第 2 轮"：复用与替换、建任务前的预检、合并后的最终路径与 `notes`、只下载附加内容、BV 号本地校验、FFmpeg parser 核对、`--jobs`；更正 P4 报告第 4 节第 8 条 |
| `docs/cli.md` | 便携模式与 `config path`、帮助的长短、`--on-exists` 三个取值、`-j`、续传与替换、建任务前的检查、退出码、失败与跳过的提示 |
| P4 报告 | 第 4 节第 8 条加更正注记（系统 FFmpeg 并不缺组件，是核对的误判） |

### 5.4 对齐 2.x 冻结点之后的提交（2026-12-04，v1.5）

| 文档 | 处理 |
|---|---|
| porting-ledger | "冻结点之后"一节登记第 22～25 行；有意差异 D22 修订（地区取消、镜像表合并），新增 D24（不提供"镜像优先"开关）、D25（探测细节与 #569 之后的 2.x 的差异） |
| ADR-003、ADR-006 | 文末追加注记：CDN 探测只发 Range GET、分层探测、镜像地址的错误码按对象级；配置键 `download.cdn_area`、`cdn_mirrors_cn / _ov` 合并为 `download.cdn_mirrors` |
| R5、R6 | 文末追加注记：C01 / C02 的探测方式、§2.5 第 1、2 条与用例 A 在 #569 之后的说法 |
| `docs/cli.md` | 配置键改为 `download.cdn_mirrors`；`download` 在未登录时的提示 |

### 5.5 对照基准切换到 v2.22.0（2026-12-04，v1.6）

| 文档 | 处理 |
|---|---|
| porting-ledger | 表头改为"对照基准 v2.22.0"；登记规则改为"2.x 不再发版，万一再出补丁仍照本表登记、基准顺延"；"冻结点之后"一节改名为"冻结点之后到 v2.22.0"，更正第 23～25 行的哈希，新增第 26～29 行（#525、#571 等）；有意差异 D9 修订（v2.22.0 起分类一致，只剩 ID 提取的残差），D22、D24 的比对说法改为按 v2.22.0 |
| ADR-001 | 文末追加"v2.22.0 发布后的注记" |
| CLAUDE.md、STATUS、Plan（附录 B-14）、R1、R2、R5、R6、R7 与调研 README、`fixtures/README.md` | 对照基准的说法改为 v2.22.0；STATUS 第 5 节 E1 关闭，E2、E3 写入核对结果；W20 改为"v2.22.0 继续提供下载的期限" |
| 黄金样例（只在本地） | `tools/golden-export` 的默认基准改为 `v2.22.0`，CDN 导出去掉地区；按 tag 重导，只有 `url/`、`cdn/` 有变化，新增 url 样例 8 个 |

## 6. 关联但不计入本表

- STATUS 第 3 节的 W10、W11、W12、W14、W17、W19、W20 是**待决定**的事项，不是推迟项，留在第 3 节；W21（P4-07、P4-09、P4-10）已于 2026-12-01 拍板，结论在 ADR-006 文末；W22（批量退出码的细化）已于同日定，见 ADR-006"P4 落地的细节"；W23（没有 macOS / Linux 实机时怎么验证）在 U2 开始前定；其中 W10（进度事件频率、`config.schema`）与 P5-07 一起在 P5 实测后定。
- STATUS 第 5 节的 E1～E4 是 2.x 一侧的外部待办；E4 与 FX-06 相关。E1～E3 已于 2026-12-04 随 v2.22.0 发布关闭或核对完毕。
- Plan 第 4 节"现状调研清单"中有几项仍写"待做"（附加内容、媒体库与刮削等），实际已在 P1～P3 完成；Plan v0.6.1 是规划定稿，不逐项回填。
