# CLAUDE.md

本文件是 Bili23 Downloader 3.x（代号 Next）的工作约定。这个项目用 Rust + Tauri 2 + React 重写 2.x。规划与 P0～P4 已完成：core 的各个 crate 与 CLI alpha 已有实现，界面还没有正式实现：`prototypes/ui-demo` 是纯前端的 UI demo（模拟数据，定下样式、布局与配色，覆盖 UX 轨道的 U0、U1 与 U2 的视觉部分），P5 的界面在它的基础上实现。下一步是 U2 技术验证（Tauri spike），之后开始 P5（Tauri GUI，见 STATUS 第 6 节）。在每个会话中处理本项目之前，都要先读完本文件。

## 先读这两份

1. **[STATUS.md](STATUS.md)**：进度看板，是唯一的进度入口。当前阶段、等待决定的事项、推迟的事项、下一步要做什么，都以这份文件为准。
2. **[docs/00-refactor-research-plan.md](docs/00-refactor-research-plan.md)**：总体规划。其中第 8 节是各阶段的范围与验收标准。

## 阶段会话约定（必须遵守）

- **每个 P 阶段（P0、P1……）都在一个新会话中进行**，U 阶段也一样。不要在同一个会话里跨阶段推进。
- **会话开始时**：先读 STATUS.md 和相关的 ADR、设计草案，然后给出本阶段的**执行清单**，等用户确认后再动手。动手后，把 STATUS.md 中该阶段的状态改为"进行中"，并填上会话链接。
- **会话结束前**：写阶段报告 `docs/phases/Pn-report.md`（U 阶段为 `Un-report.md`），更新 STATUS.md（当前状态、阶段表、待决定事项、推迟事项、下一步、变更记录）。
- 过程中出现的新待定事项、推迟事项、2.x 的新修复，分别记到 STATUS.md 第 3 节、[docs/deferred-items.md](docs/deferred-items.md)（同步 STATUS 第 4 节的摘要）和 `docs/porting-ledger.md`。
- **测试、PR 与 CI 的频率（2026-11-30 起）**：
  - 阶段中途只做编译检查（`cargo check`、`cargo clippy`），必要时只跑与改动直接相关的单元测试；冒烟测试和端到端测试只在阶段收尾时运行。
  - **每个阶段只提交一个 PR**：中途的改动只在本地分支提交，不单独推送、不单独建 PR；阶段收尾验收时整体推送，PR 上的 CI 跑完再合并。
  - 长任务可以分几轮进行；每轮结束时把进度记进 STATUS.md。
  - **CI 只做静态检查，不运行测试**（ADR-009）：`ci.yml` 是 lint 加三平台的 clippy、文档、musl 编译检查（三平台作业名仍叫 `test (…)`，是分支保护的必需检查）；`release.yml` 构建之前不再跑测试。
  - 全部测试都在本机运行，频率照上面的规定：阶段收尾时跑全量测试，做法是在主检出目录运行 `cargo xtask pre-release --skip-realfs`（它下载并核对随包 FFmpeg，设置 `BILI23_FFMPEG_DIR`、`BILI23_REQUIRE_FFMPEG=1`、`BILI23_REQUIRE_FIXTURES=1` 后跑全量测试与覆盖率门槛；只设 `BILI23_REQUIRE_FIXTURES=1` 不够，FFmpeg 产物比对与任务流水线端到端缺 FFmpeg 时仍会跳过）；**发布前**，打 `v3.*` tag、推送之前在本机运行 `cargo xtask pre-release`（覆盖率门槛、FFmpeg 产物比对、任务流水线端到端、媒体库真实文件系统），全部通过才推送 tag。它只覆盖本机平台。
- **只留在本地的测试数据（2026-11-30 起）**：`fixtures/api/`、`fixtures/golden/`（`ffmpeg/` 与 `ffmpeg-diffs.toml` 除外）、`tools/golden-export/`、`tools/perf-baseline/` 不入库，见 [fixtures/README.md](fixtures/README.md)。读这些数据的测试开头要写 `bili23_testkit::require_fixtures!(…)`，没有数据时跳过。CI 和在 worktree 中运行的会话都没有这些数据，黄金比对只能在主检出目录中运行；阶段收尾验收按上一条运行 `cargo xtask pre-release`，确保一个都不跳过。它运行 `bili23-cli` 的测试时开 `dev` feature 并设置同样的严格变量（P4 起；CLI 端到端也读本地录制与 FFmpeg）。

## 文档地图

| 位置 | 内容 |
|---|---|
| `docs/adr/` | 架构决策 ADR-000～009。"已接受"的 ADR 不在原文上改结论；要改结论，就新开一份 ADR 来取代它；与实现的出入、W 项的结论记在各 ADR 文末的追加节（"落地的细节""文档核对注记""W 项的结论"等，规则见 ADR README） |
| `docs/design/` | 设计草案：01 多解析会话、02 命名模板、03 媒体库 L1。01、03 文末有"与实现的差异"一节，02 在正文中用【实现状态】标注；与正文不一致时以它们和源码为准 |
| `docs/ux/` | UX 轨道产出：01 2.x 与竞品界面调研，02 UI demo 设计说明（设计原则、信息架构、设计 token、动效规范、给 P5 的提示） |
| `docs/research/` | 2.x 调研产出物 R1～R7（只读调研得到的事实材料；R7 为 2.22 性能基线及 3.x 对照） |
| `docs/audits/` | 仓库审计报告（2026-11-30 半期审计） |
| `docs/ffmpeg-components.md` | 随包 FFmpeg 的组件需求清单，被 `bili23-media` 用 `include_str!` 编译进程序，必须入库 |
| `docs/porting-ledger.md` | 2.x 修复与 3.x 待办的对照表，以及有意差异 |
| `docs/cli.md` | 命令行（`bili23`）的使用说明：命令、选项、输出约定、退出码 |
| `docs/deferred-items.md` | 推迟事项总表：按去向分组，逐条注明状态与出处；STATUS 第 4 节是它的摘要 |
| `docs/phases/` | 各阶段的阶段报告（从 P0 开始） |
| `prototypes/ui-demo/` | 纯前端 UI demo（Vite + React + Fluent UI v9，模拟数据，不接 Tauri，不进 Cargo workspace）；设计 token 的单一来源是其 `src/theme/`。P5 的前端工程以它为起点，把模拟数据与前端假实现换成 core 调用（docs/ux/02-ui-design.md 第 6.1 节） |

## 硬约束

- **合规红线**（ADR-000，已全部采纳）：
  - 不接入 TV 端接口或 TV 源；
  - 不做去水印；
  - 不绕过付费、会员、地区限制或 DRM；
  - 只获取登录账号在 Web 端本来就能播放的内容和清晰度；
  - 不内置任何非 Web 客户端的密钥；
  - 不批量采集他人的非公开数据。
  
  越线的需求一律拒绝，并引用对应条目的编号。
- **2.x 仓库只读**：`D:\Projects\Python\Bili23_Downloader_V2.2`。对照基准是 v2.22.0 tag（`bef5a5ec`，2026-12-04 发布，2.x 的最后一个版本；此前是开发分支的冻结点 `492b87eb`，见 ADR-001 文末注记）。不修改 2.x 的任何文件，也不改动 2.x 的发布流程。
- **不迁移 2.x 的数据**（ADR-002）。3.x 的应用标识是 `com.scottsloan.bili23.next`，数据目录、凭据、安装位置都不能和 1.x、2.x 冲突。
- **对外操作要先确认**：推送分支或 tag、创建 PR、在 GitHub 上评论、触发工作流，都要事先得到用户同意。
- **CI 不设定时任务**（ADR-007）。真实接口冒烟只在本地手动运行。
- 不要在文档或代码中写入任何真实的 Cookie、令牌或用户数据。

## 写作与代码风格

- 交流、文档、注释、提交信息一律使用中文。提交信息沿用 2.x 的 commitizen gitmoji 格式，例如 `✨ feat: …`。
- 文档中区分【事实】【推断】【已定】【提议】。引用 2.x 时，写明"文件:行号"。
- 依赖方向和 crate 边界见 ADR-004，由 `cargo xtask check-deps` 强制检查。前端不写业务逻辑（ADR-008）。
