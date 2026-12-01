# ADR-009 测试数据只留在本地，CI 只做静态检查

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（2026-11-30，维护者在半期审计会话中决定） |
| 日期 | 2026-11-30 |
| 关联 | [半期审计](../audits/2026-11-30-midterm-repo-audit.md)；ADR-001、ADR-005 §3 第 5 条（被本 ADR 取代）、ADR-007；[fixtures/README.md](../../fixtures/README.md) |

## 背景

- 半期审计显示，`next` 已跟踪的 24.4 万行中，68.5% 是 `fixtures/`：接口录制 9.7 万行，黄金样例 6.9 万行。它们是 Rust 重写早期对照 2.22 的参考数据，由本机的 `tools/golden-export` 从 2.x 导出。
- 维护者认为这些数据和导出工具不需要随仓库公开，只留在本地即可。
- 数据不在仓库里，CI 就跑不了依赖它们的测试。在此之前，PR 的 CI 跑 lint 和三平台测试；`release.yml` 在构建之前跑覆盖率、FFmpeg 产物比对、媒体库真实文件系统三项测试。

## 决策

1. **只留在本地的数据与工具**：`fixtures/api/`、`fixtures/golden/`（`ffmpeg/` 与 `ffmpeg-diffs.toml` 除外）、`fixtures/MANIFEST.json`、`fixtures/COVERAGE.md`、`tools/golden-export/`、`tools/perf-baseline/`。它们已经从索引中移除并写入 `.gitignore`，本地文件保留。
   - 仍入库的：`fixtures/ffmpeg-inputs/`、`fixtures/golden/ffmpeg/`、`fixtures/golden/ffmpeg-diffs.toml`、`fixtures/products/`、`fixtures/v3/`、`tools/ffmpeg.lock.toml`。
2. **测试缺数据即跳过**：读本地数据的测试在开头写 `bili23_testkit::require_fixtures!(…)`；设置 `BILI23_REQUIRE_FIXTURES=1` 时，缺数据改为失败。
3. **CI 只做静态检查**：
   - `ci.yml` 的 lint 作业保持不变：fmt、check-deps、check-compliance、check-endpoints、cargo-deny。
   - 三平台作业只做 clippy（`--all-targets`，测试代码也要编译通过）、`cargo doc`、musl 编译检查，**不运行测试**。作业名仍是 `test (…)`，因为它们是 `next` 分支保护的必需检查。
   - `release.yml` 不再在构建之前跑测试，构建后的产物校验（`ffmpeg verify`、`artifacts-manifest --require ffmpeg`）照旧。
4. **测试在本机运行**，频率仍受 CLAUDE.md 约束：
   - 阶段中途只做 `cargo check`、`cargo clippy`，必要时只跑与改动直接相关的单元测试；
   - 阶段收尾验收时跑全量测试，并设置 `BILI23_REQUIRE_FIXTURES=1`；
   - **发布前**：打 `v3.*` tag、推送之前，在本机运行 `cargo xtask pre-release`。它包括随包 FFmpeg 组件核对、全量测试与覆盖率门槛（不允许跳过，含 FFmpeg 产物比对与任务流水线端到端）、CLI 与 GUI 的测试、媒体库真实文件系统与回收站。全部通过才推送 tag。
5. **取代 ADR-005 §3 第 5 条**：升级 FFmpeg 时，在 PR 中更新锁定文件后，由维护者在本机运行 `cargo xtask pre-release` 验证媒体处理，而不是由 CI 运行。

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| 数据继续入库，CI 照常跑全部测试 | 维护者不希望早期参考数据长期随仓库公开 |
| 把数据放进私有仓库或子模块，CI 用令牌拉取 | 增加凭据管理与维护成本；数据本身只在本机由 golden-export 生成和更新 |
| 数据不入库，但 CI 仍跑不依赖数据的单元测试 | 维护者决定 CI 只做 lint 类检查，测试统一在本机运行，避免同一套测试在两处跑出不一致的结论 |

## 后果

- PR 合并只要求静态检查通过。**跨平台的运行时问题**（路径、文件系统、进程）不再由 CI 自动发现，只能在维护者手上的平台上于发布前发现。`cargo xtask pre-release` 只覆盖运行它的那台机器的平台。
- 媒体库真实文件系统测试原来在三平台的 CI runner 上跑（Windows 用 `subst`、macOS 用 `hdiutil`、Linux 用 `mount tmpfs`）；改到本机后，没有对应机器的平台就不覆盖。它还会把测试文件真的移入本机回收站，可以用 `--skip-realfs` 跳过。
- 新克隆、CI，以及在 worktree 中运行的会话里都没有本地数据，黄金比对只能在主检出目录中运行。
- 已推送的数据仍留在 `next` 的 Git 历史中。停止跟踪不会从历史中删除它们。
- 覆盖率：本机数据齐全时，各 crate 行覆盖率为 domain 99.9%、naming 99.5%、api 98.3%、media 96.9%、download 91.3%、library 89.2%、app 85.2%。在没有本地数据的模拟克隆中，api 为 92.5%、app 为 60.3%，有门槛的 crate 仍都高于 80%。

## 验证方式

- 在只含已跟踪文件的模拟克隆中（2026-11-30）：check-deps、check-compliance、check-endpoints 通过；全量测试 435 个通过（依赖本地数据的跳过），覆盖率门槛通过。fmt 与 clippy 发现的 3 处问题修正后，在本仓库中全部静态检查（含 cargo-deny 与 `cargo doc -D warnings`）通过。
- 在本仓库中设置 `BILI23_REQUIRE_FIXTURES=1` 运行全量测试：435 个全部通过，没有跳过。
- 每次发布前，`cargo xtask pre-release` 的输出最后一行为"pre-release：全部通过"。

## 待定事项

- 三平台作业是否改名（例如改为 `check (…)`）。改名需要同步修改 `next` 的分支保护必需检查，属于对外操作，需要维护者操作或授权。

## 文档核对注记（2026-12-01，P4 之后）

> 对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对后追加（U 轨道前的文档整理）。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 决策第 2 条"阶段收尾验收时跑全量测试，并设置 `BILI23_REQUIRE_FIXTURES=1`"：只设这一个变量不够，FFmpeg 产物比对、任务流水线端到端与 CLI 端到端缺 FFmpeg 时仍会跳过。实际做法是在主检出目录运行 `cargo xtask pre-release --skip-realfs`：它先下载并核对随包 FFmpeg，设置 `BILI23_FFMPEG_DIR`、`BILI23_REQUIRE_FFMPEG=1`、`BILI23_REQUIRE_FIXTURES=1` 后跑全量测试与覆盖率门槛；P4 起另外以 `-p bili23-cli --features dev` 运行 CLI 的测试（P4-15，`xtask/src/pre_release.rs`）。见 CLAUDE.md 与 STATUS 第 7 节。
2. "验证方式"中最后一行的实际输出为"pre-release：全部通过（只覆盖本机平台）"。
3. 三平台作业除 clippy、文档、musl 检查外，还有一步 `cargo clippy -p bili23-cli --features dev --all-targets`（保证 `bili23 dev` 不悄悄失效）；musl 检查只覆盖 `bili23-platform` 与 `bili23-api`（`.github/workflows/ci.yml`）。
