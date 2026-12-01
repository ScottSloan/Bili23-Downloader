# ADR-004 Workspace 布局、crate 划分与依赖规则

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（2026-11-29，P0 结束后由维护者评审通过，含第 5 节的 P0 落地细节） |
| 日期 | 2026-11-28 |
| 关联 | Plan 7.2、7.3；ADR-003、ADR-006、ADR-007、ADR-008 |

## 背景

- core 要同时服务 CLI、GUI，以及以后的 RPC 和 daemon。
- 依赖方向必须是"前端 → core"，core 不能反向依赖任何前端。
- 2.x 的教训：
  - Qt 通过 `CheckState`、`QConfig`、`tr()` 等少数几个点"传染"到了 116 个模块；
  - GUI 层直接调用 parser、直接写数据库。
- 所以 3.x 的依赖规则要靠**机器检查**来保证，而不是靠约定。

## 决策

### 1. 目录布局（`next` 分支根目录）

```
.
├─ Cargo.toml              # workspace：统一版本（[workspace.dependencies]）、lints、profile
├─ rust-toolchain.toml     # 固定工具链；MSRV 写在 workspace.package.rust-version
├─ crates/
│  ├─ domain/              # bili23-domain
│  ├─ naming/              # bili23-naming
│  ├─ store/               # bili23-store
│  ├─ platform/            # bili23-platform
│  ├─ api/                 # bili23-api
│  ├─ download/            # bili23-download
│  ├─ media/               # bili23-media
│  ├─ library/             # bili23-library
│  ├─ app/                 # bili23-app（Application Service）
│  └─ rpc/                 # bili23-rpc（P7，3.0 之后）
├─ apps/
│  ├─ cli/                 # bili23-cli → 可执行文件 `bili23`
│  └─ gui/                 # Tauri 2
│     ├─ src-tauri/        # bili23-gui → 可执行文件 `bili23-gui` / `Bili23 Downloader Next.exe`
│     └─ web/              # React + TS + Vite（ADR-008）
├─ xtask/                  # 依赖规则检查、黄金样例比对、代码生成、发布辅助
├─ tools/
│  └─ golden-export/       # Python，只读调用 v2.22（ADR-001）
├─ fixtures/               # 黄金样例与录制的接口响应（脱敏，体积受控，不用 LFS）
└─ docs/                   # Plan、ADR、porting-ledger、接口目录
```

### 2. crate 职责与阶段

| crate | 职责 | 引入阶段 |
|---|---|---|
| `bili23-domain` | 领域类型、内容类型位标记、SourceKey、ID 类型、错误码枚举、事件类型 | P1 |
| `bili23-naming` | 命名模板 AST、格式化器、变量目录、清洗、预览与校验 | P1 |
| `bili23-store` | 配置 schema 与迁移；SQLite 封装（单写者 actor、迁移、备份） | P1 / P3 |
| `bili23-platform` | 路径（ADR-002 的唯一实现）、凭据存储、系统代理探测、在文件管理器中显示文件、卷识别、进程标志 | P1 / P3 |
| `bili23-api` | HTTP 客户端、wbi、风控、登录、各 parser、取流、接口目录（ADR-000） | P2 |
| `bili23-download` | 下载状态机、分片、限速、续传、校验、CDN、调度；Source 抽象（预留直播流） | P3 |
| `bili23-media` | FFmpeg 命令构造与运行、弹幕、字幕、NFO、章节、ffprobe | P1（纯函数部分）/ P3 |
| `bili23-library` | 媒体清单、文件状态、重定位、去重查询、MetadataProvider | P3 / P6 |
| `bili23-app` | 用例编排、多会话管理、事件总线、退出协议、合规检查点；对外 API（ADR-006） | P2 起 |
| `bili23-cli` / `bili23-gui` / `bili23-rpc` | 三种前端或传输层 | P2/P4、P5、P7 |

起步遵循"先少后多"：P1 只建 domain、naming、store、platform、media 五个 crate，其余到对应阶段再建。不为了"将来可能拆分"而提前拆。

### 3. 依赖规则（由 `cargo xtask check-deps` 读取 `cargo metadata` 检查，CI 强制执行）

| 规则 | 说明 |
|---|---|
| D1 | `bili23-domain` 只允许依赖纯数据类 crate（白名单，例如 serde、bitflags、thiserror、uuid）。**禁止**依赖 tokio、reqwest、rusqlite、文件系统 IO 类 crate |
| D2 | `bili23-naming` 只依赖 domain 和纯数据类 crate，不做 IO。预览所需的数据由调用方传入 |
| D3 | 除 `apps/*` 外，任何 crate 都不得依赖 `tauri*`、`clap`、`indicatif` 等前端或终端 UI 类 crate |
| D4 | `apps/*` 只能依赖 `bili23-app`，以及 `bili23-domain` 中的 DTO 和 ID 类型；**禁止**直接依赖 api、download、store 等实现层 crate |
| D5 | 适配器 crate（api、download、media、library、store、platform）之间不能形成环；跨 crate 协作通过 `bili23-app` 编排，或者通过 domain 中定义的 trait（端口）完成 |
| D6 | 平台相关代码只允许出现在 `bili23-platform`（以及 `apps/gui` 中与窗口相关的部分），其他 crate 中出现 `cfg(target_os)` 时视为违规，需要豁免说明 |

> cargo-deny 的 `bans` 只能做全局禁用，做不到"按 crate 区分"。所以 D1–D6 用 xtask 实现。cargo-deny 仍然负责许可证、安全公告和重复依赖的检查。许可证白名单和 advisory 忽略清单的初稿见 [R4 第 3.5 节](../research/R4-dependencies-licenses.md)。MPL-2.0 不加入全局白名单，而是逐个 crate 设例外：目前依赖图中有 7 个 MPL-2.0 包，都是经 Tauri / wry 和 `dirs-sys` 间接引入的。

### 4. 工程约定

- **edition 2024**；`[workspace.lints]` 中统一开启 clippy 的 `pedantic` 子集，具体清单在 P0 定。`unsafe` 默认禁止，确实需要时（例如 platform 中的 DPAPI、FFI）要单独豁免并写注释。
- 依赖版本统一放在 `[workspace.dependencies]`，各 crate 不单独指定版本。
- 每个公开 API 都要有文档注释，`cargo doc` 不允许有警告。
- 测试分布：单元测试放在 crate 内；跨 crate 的集成测试放在各 crate 的 `tests/` 目录；黄金样例放在 `fixtures/` 下，由 xtask 和各 crate 的测试共同读取。
- 命名约定：包名统一为 `bili23-*`，目录名用短名称。

### 5. P0 落地的细节【已定·P0，2026-11-29】

| 项 | 落地值 | 位置 |
|---|---|---|
| 工具链与 MSRV | `rust-toolchain.toml` 固定 `1.98.1`；`rust-version = "1.98"`，与固定工具链一致，升级工具链时一起改 | 根目录 |
| 许可证 | `GPL-3.0-only`（与 2.x 一致），所有成员 `publish = false` | `Cargo.toml` |
| rust lints | `unsafe_code = "deny"`（用 deny 而不是 forbid，以便逐处豁免）；`missing_docs = "warn"` | `[workspace.lints.rust]` |
| clippy lints | `pedantic` 整组 warn；暂时放行 `must_use_candidate`、`missing_errors_doc`、`missing_panics_doc`（P1 结束时复审）。CI 用 `-D warnings` 把警告视为错误 | `[workspace.lints.clippy]` |
| 依赖规则配置 | D1～D6 的白名单、禁止清单、豁免都在 `xtask/deps-rules.toml` 中，由 `cargo xtask check-deps` 读取 | `xtask/` |
| D5 的解释 | 【推断】适配器之间除了"不成环"，直接依赖也默认不允许，确有需要时在 `adapters.allowed_edges` 中登记并写明理由（依据：本节第 3 条"跨 crate 协作通过 bili23-app 编排或通过 domain 中的 trait 完成"） | `xtask/deps-rules.toml` |
| D6 的范围 | 除 `cfg(target_os)` 外，`cfg(target_family)`、`cfg(windows)`、`cfg(unix)` 也算平台条件编译；`Cargo.toml` 中的 `[target.'cfg(...)']` 段同样检查 | `xtask/src/deps.rs` |
| 前端空壳 | P0 先建 `apps/cli`（只实现 `--version`）和 `apps/gui`（Tauri 2 空窗口，静态页），用于验证 ADR-005 的打包与签名；两者都不依赖内部 crate | `apps/` |

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| 单个大 crate，按 mod 分层 | 依赖方向无法由编译器或工具强制，迟早会退化成 2.x 的局面 |
| 一开始就细拆到 15 个以上 crate | 编译图和版本维护的成本过高，而且边界还没有经过实践检验 |
| 前端直接依赖实现层 crate（省去 app 这一层） | CLI 和 GUI 的行为会各自分叉，违背"行为一致"的目标 |

## 后果

- 新增功能时，常常要先在 `bili23-app` 中定义用例，再由前端调用，路径比较长，但换来了 CLI 和 GUI 的一致性。
- xtask 的依赖检查要随 crate 增加同步维护。

## 验证方式

- CI 中运行 `cargo xtask check-deps`，违反规则时构建失败。
- P1 结束时，`bili23-domain` 和 `bili23-naming` 能在没有 tokio 的环境下编译并通过测试。

## 文档核对注记（2026-12-01）

> 对照 P3 结束时的源码逐条核对后追加。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. crate 列表：另有 `bili23-testkit`（测试辅助）。依赖规则 T1：testkit 只能作为 dev 依赖，xtask 例外（`cargo xtask diff` 需要 `NormTree`），见 `xtask/deps-rules.toml`。
2. D5 的例外：`adapters.allowed_edges` 登记了 download → api、download → store、library → store 三条直连边（P3 清单 Q1），理由写在 `xtask/deps-rules.toml`。新增边时同样要登记并写理由。
3. lint：P1 结束时已恢复 `missing_errors_doc`、`missing_panics_doc`，目前只放行 `must_use_candidate`（根 `Cargo.toml` 的 `[workspace.lints.clippy]`）。
4. 前端：`apps/cli` 已依赖 `bili23-app` 与 `bili23-domain`（"空壳不依赖内部 crate"只在 P0 成立）；空壳前端目录是 `apps/gui/shell-web/`，P5 建正式前端时统一命名。
5. `deny.toml` 中 MPL-2.0 的例外是 5 个 crate（不是 7 个）。
6. 职责表的出入：系统代理探测在 api；合规检查点目前由 api 的取流层直接拒绝 DRM（`RES_DRM_PROTECTED`），`POLICY_BLOCKED` 还没有任何地方产生。
7. `tools/golden-export/` 与 `fixtures/api/`、`fixtures/golden/`（`ffmpeg/` 除外）已不入库（ADR-009）。

## 文档核对注记（2026-12-01，P4 之后）

> 对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对后追加（U 轨道前的文档整理）。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 依赖规则的作用范围：D1～D4 只约束普通依赖与构建依赖，dev 依赖（测试注入）不受限，例如 `apps/cli` 的 dev 依赖有 `bili23-api`（`replay` feature）、`bili23-library`、`bili23-testkit`（`xtask/src/deps.rs` 的 `check_apps` 用 `NON_DEV`）；D5 的环检测包含 dev 依赖。
2. D1 的纯数据白名单以 `xtask/deps-rules.toml` 的 `pure_data` 为准；P4 加入了 `schemars`（只用 derive 生成 JSON Schema，见 ADR-006"W21 的结论"b）。
3. 平台相关的条件编译：除 `bili23-platform` 外，GUI 宿主 `bili23-gui` 也允许（`xtask/deps-rules.toml` 的 D6）。
