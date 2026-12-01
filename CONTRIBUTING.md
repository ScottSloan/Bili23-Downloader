# 参与贡献 Bili23 Downloader 3.x（Next）

感谢你愿意参与！提交 issue 或 PR 之前，请先读完本文。

> `next` 分支是 3.x 的开发主线，尚未发布。2.x 的问题请在 issue 中写明版本号（2.x），2.x 的代码在 `main` 分支。

## 1. 合规红线（不可逾越）

本项目只获取**登录账号在 Web 端本来就能播放**的内容和清晰度。以下红线写入了架构决策 [ADR-000](docs/adr/ADR-000-compliance.md)，**越线的需求和 PR 一律不接受**，回复时会引用对应编号后关闭：

| 编号 | 红线 |
|---|---|
| R1 | 不接入 TV 端接口，不提供 TV 源下载（无论账号是否开通 TV 端会员） |
| R2 | 不提供去水印功能，包括画面处理去除，以及换用其他接口获取无水印流 |
| R3 | 不绕过付费、会员、地区限制或 DRM；付费内容只在登录账号本身有权观看时才能下载 |
| R4 | 只获取登录账号在 Web 端本来就能播放的内容和清晰度，不借助其他客户端的接口提升清晰度或解锁内容 |
| R5 | 代码中不内置任何非 Web 客户端（TV 端、App 端等）的 appkey、appsec 或签名密钥 |
| R6 | 不提供批量采集他人非公开数据的能力；只能访问登录账号自己的私有列表（收藏夹、历史、稍后再看） |

### 不接受的功能类别

- TV 源、TV 端登录、TV 端取流；
- 去水印、去台标；
- 绕过付费墙、试看限制、大会员限制、地区限制、DRM 的任何手段（包括代理解锁、换用 App / 国际版接口）；
- 使用 App 端、TV 端的接口、签名、请求头或 UA 获取更高清晰度或更多内容；
- 内置任何非 Web 客户端的密钥；
- 批量抓取他人非公开数据。

这些规则由 CI 中的 `cargo xtask check-compliance` 自动检查（规则见 `xtask/compliance-rules.toml`）。

## 2. 分支与 PR

- `next` 受保护：只能通过 PR 合入，CI（`lint` 与三平台 `test`，都是静态检查）全部通过才能合并。
- 功能分支命名：`<类型>/<描述>`，类型与提交信息一致，例如 `feat/p4-cli-alpha`、`fix/p4-cli-usability`、`docs/…`；PR 的目标分支是 `next`（[ADR-007](docs/adr/ADR-007-repository-and-branching.md)）。
- 3.x 的 tag 使用 `v3.*`，只有维护者打 tag。

## 3. 提交信息

使用中文，格式沿用 2.x 的 commitizen gitmoji 风格：

```
✨ feat: 新增 xxx
🐛 fix: 修复 xxx
📝 docs: 更新 xxx
♻️ refactor: 重构 xxx
✅ test: 补充 xxx 的测试
👷 ci: 调整 xxx 工作流
```

文档、注释、提交信息一律使用中文。

## 4. 本地检查

提交前请在本地跑一遍与 CI 相同的静态检查（CI 只做这些，不运行测试，见 [ADR-009](docs/adr/ADR-009-local-tests-and-fixtures.md)）：

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p bili23-cli --features dev --all-targets --locked -- -D warnings   # 开发用的 `bili23 dev`
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo xtask check-deps
cargo xtask check-compliance
cargo xtask check-endpoints
cargo deny check
```

Linux 上 CI 还会检查 `bili23-platform`、`bili23-api` 能否为 `x86_64-unknown-linux-musl` 编译（`cargo check -p bili23-platform -p bili23-api --target x86_64-unknown-linux-musl --locked`）。

测试只在本地运行：

```sh
cargo nextest run --workspace                    # 缺少只留在本地的测试数据或 FFmpeg（BILI23_FFMPEG_DIR）时，相应测试会跳过（见 fixtures/README.md）
cargo nextest run -p bili23-cli --features dev   # CLI 的测试（含 `bili23 dev` 的单元测试与 CLI 端到端）
cargo xtask pre-release                          # 维护者在主检出目录运行：阶段收尾加 --skip-realfs，发布前不加
```

`pre-release` 依次执行：下载并核对随包 FFmpeg；全量测试与覆盖率门槛（不允许跳过，含 FFmpeg 产物比对与任务流水线端到端）；CLI 的测试（开 `dev`，同样不允许跳过）；媒体库真实文件系统与回收站（`--skip-realfs` 时跳过）。只覆盖本机平台。

需要先安装 `cargo-nextest`、`cargo-llvm-cov` 与 `cargo-deny`：`cargo install --locked cargo-nextest cargo-llvm-cov cargo-deny`。工具链版本由 `rust-toolchain.toml` 固定。

## 5. 依赖规则

crate 的职责与依赖方向见 [ADR-004](docs/adr/ADR-004-workspace-and-dependency-rules.md)，由 `cargo xtask check-deps` 强制检查（规则见 `xtask/deps-rules.toml`）。要点：

- `bili23-domain`、`bili23-naming` 不做 IO，不依赖 tokio、reqwest、rusqlite 等；
- 前端（`apps/*`）的普通依赖只能是 `bili23-app` 和 `bili23-domain`（测试用的 dev 依赖不受此限），前端里不写业务逻辑（[ADR-008](docs/adr/ADR-008-frontend-stack.md)）；
- 平台相关的条件编译只放在 `bili23-platform`（GUI 宿主 `bili23-gui` 例外）；
- 依赖版本统一写在根 `Cargo.toml` 的 `[workspace.dependencies]`。

新增第三方依赖时，`cargo deny check` 会检查许可证。MPL-2.0 等不在全局白名单的许可证需要在 `deny.toml` 中按 crate 设例外并写明理由。

## 6. 合规关键字的误报与豁免

如果关键字门禁误报（例如 Web 端自身就用到的常量），可以豁免，但必须**同时**做到：

1. 在命中行或其上一行写行内注释：`// compliance-allow(<规则编号>): <理由>`；
2. 在 `xtask/compliance-allowlist.toml` 中登记 `path`、`rule`、`reason`、`pr`。

只有其中一项、或者登记了但代码已不再命中，检查都会失败。

## 7. 数据与凭据

- **不得**在代码、测试、fixtures、日志、文档、issue、PR 中提交任何真实的 Cookie、令牌、账号信息或用户数据。
- 接口录制（`fixtures/api/`）与大部分黄金样例只留在本地、不入库（见 [fixtures/README.md](fixtures/README.md)）；本地录制同样必须先脱敏，去掉 Cookie、mid、签名参数等，并通过 `tools/golden-export` 的 `verify` 检查。
- 3.x 不读取、不迁移 2.x 的数据（[ADR-002](docs/adr/ADR-002-identity-and-data.md)）。

## 8. 与 2.x 的关系

- 2.22 是 3.x 的行为对照（[ADR-001](docs/adr/ADR-001-coexistence-and-oracle.md)）。黄金样例导出工具 `tools/golden-export/`（只留在本地）只以只读方式取得 2.x 代码，不修改 2.x 仓库的任何文件。
- 2.x 的新修复会登记到 [docs/porting-ledger.md](docs/porting-ledger.md)，并对应一条 3.x 的待办或测试。
