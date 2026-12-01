# R4 依赖与许可证对照表

| 项 | 内容 |
|---|---|
| 状态 | **调研稿**（供 ADR-003 / 004 / 005 / 008 评审时参考，不构成法律意见） |
| 日期 | 2026-11-28（所有版本号、发布日期、许可证均为当天查询结果） |
| 关联 | Plan 第 5 节"平台相关代码与第三方依赖"、风险表"许可"行；ADR-003、ADR-004、ADR-005、ADR-008；design/03-media-library-l1 |
| 3.x 许可证 | GPL-3.0（沿用 2.x，见 2.x `LICENSE` 与 `pyproject.toml` 中的 `license = "GPL-3.0"`） |

## 0. 方法与口径

**数据来源**

| 来源 | 用途 | 地址 |
|---|---|---|
| crates.io API | Rust crate 的最新稳定版、发布日期、`license` 字段 | `https://crates.io/api/v1/crates/<name>`（表中链接写作 `https://crates.io/crates/<name>`） |
| npm registry | npm 包的最新版、`license` 字段、registry 最后更新时间 | `https://registry.npmjs.org/<name>`（表中链接写作 `https://www.npmjs.com/package/<name>`） |
| PyPI JSON API | 2.x 依赖的许可证 | `https://pypi.org/pypi/<name>/json`（表中链接写作 `https://pypi.org/project/<name>/`） |
| GitHub API | 仓库是否归档、最近推送时间 | `https://api.github.com/repos/<owner>/<repo>` |
| RustSec advisory-db | 不再维护 / 不健全公告 | <https://github.com/rustsec/advisory-db>，单条见 `https://rustsec.org/advisories/<ID>.html` |
| FSF 许可证列表 | 与 GPL-3.0 的兼容性判断 | <https://www.gnu.org/licenses/license-list.html>（表中写作 FSF#锚点） |
| GPL FAQ | 聚合、系统库例外 | <https://www.gnu.org/licenses/gpl-faq.html> |

**口径**

- "最近发布"：Rust 用 crates.io 最新**稳定版**的发布日期；npm 用 registry 的 `modified` 字段，通常就是最近一次发版时间，但它是**近似值**。
- "兼容"指该依赖可以作为 GPL-3.0 程序的一部分一起分发。宽松许可证并入 GPL 作品是**单向**的：结果整体按 GPL-3.0 分发，反过来不行。
- 双许可（`A OR B`）时可任选其一。表中写出所选分支。
- **探针**（不入库，只在系统临时目录中做过）：
  - Rust：建一个空 Cargo 工程，声明本文列出的候选 crate，执行 `cargo generate-lockfile` 解析出 **674 个包**（含 Win/macOS/Linux 全部目标的依赖），再逐个读取各包 `Cargo.toml` 中的 `license` 字段；并把 lockfile 与 RustSec advisory-db 做比对。
  - npm：建一个空 `package.json`，执行 `npm install --package-lock-only --ignore-scripts`，统计 lockfile 中各包的 `license` 字段。
  - feature 组合还没定，所以探针结果是**近似的超集**，只用于第 3 节的白名单草案和风险判断。正式结论以 P0 建好 workspace 后的 `cargo deny check` 为准。
- 查不到或没能确认的，一律标"未核实"。

---

## 1. 2.x 依赖 → 3.x 替代

2.x 依赖来自 `requirements.txt` 和 `pyproject.toml`（只读）。用途按 2.x 源码中的导入位置确认。

| 2.x 依赖（版本） | 2.x 许可证（来源） | 2.x 用途（代码位置） | 3.x 替代 | 替代品许可证（来源） | 备注 |
|---|---|---|---|---|---|
| **PySide6** 6.10.3 | LGPL-3.0-only OR GPL-2.0-only OR GPL-3.0-only（[PyPI](https://pypi.org/project/PySide6/)） | 整个 GUI；QThreadPool 线程；信号总线；QConfig 配置；`tr()` 翻译；QLocalServer 单实例；QImage/QPainter 绘制二维码；QFontMetrics 计算弹幕 ASS 字宽 | 窗口与 IPC：**Tauri 2**；界面：**React + TypeScript + Vite**；并发：**tokio**；配置：**serde + toml**；翻译：**i18next**；单实例：**tauri-plugin-single-instance**；字宽：**fontdb + 字形度量库**（见第 3.4 节） | Tauri：Apache-2.0 OR MIT（[crates.io](https://crates.io/crates/tauri)）；React：MIT（[npm](https://www.npmjs.com/package/react)）；tokio：MIT（[crates.io](https://crates.io/crates/tokio)） | 3.x 不再有 Qt 运行时，也就不再受 LGPL 动态链接和 Qt 插件分发的约束 |
| **PySide6-Fluent-Widgets** 1.11.3 | GPLv3（[PyPI](https://pypi.org/project/PySide6-Fluent-Widgets/) classifier） | Fluent 风格控件（`src/gui/component/*` 等） | **@fluentui/react-components v9** + **@fluentui/react-icons**（样式用其自带的 Griffel） | MIT（[npm](https://www.npmjs.com/package/@fluentui/react-components)、[npm](https://www.npmjs.com/package/@fluentui/react-icons)） | 从 GPL 组件库换成 MIT 组件库，对 3.x 的 GPL-3.0 没有影响 |
| **httpx** 0.28.1 | BSD-3-Clause（[PyPI](https://pypi.org/project/httpx/)） | 同步 HTTP：解析、下载、封面、检查更新；代理与证书（`src/util/network/*`、`downloader.py`）；#509 连接泄漏 | **reqwest 0.13** + **rustls** + **rustls-platform-verifier**（运行在 tokio 上） | reqwest：MIT OR Apache-2.0（[crates.io](https://crates.io/crates/reqwest)）；rustls：Apache-2.0 OR ISC OR MIT（[crates.io](https://crates.io/crates/rustls)） | feature 建议见第 2.1 节 |
| **orjson** 3.12.0 | MPL-2.0 AND (Apache-2.0 OR MIT)（[PyPI](https://pypi.org/project/orjson/)） | JSON 序列化（`src/util/common/_json.py`），包括计算 hash_id 用的稳定序列化 | **serde + serde_json** | MIT OR Apache-2.0（[crates.io](https://crates.io/crates/serde_json)） | 3.x 不兼容 hash_id（Plan 第 2 节第 4 条），不再需要"稳定序列化"的特殊处理 |
| **protobuf** 7.36.2 | BSD-3-Clause（[PyPI](https://pypi.org/project/protobuf/) license 字段为"3-Clause BSD License"） | 弹幕 protobuf 解析（`src/util/parse/additional/danmaku.py`；`dm_pb2.py` 由 protoc 生成） | **prost**；构建期用 **prost-build**（需要 `protoc`），或用 **protox**（纯 Rust 实现的 .proto 编译器），或者像 2.x 那样把生成的代码入库 | prost / prost-build：Apache-2.0（[crates.io](https://crates.io/crates/prost)）；protox：MIT OR Apache-2.0（[crates.io](https://crates.io/crates/protox)） | prost-build 需要 protoc 可执行文件，这一点是凭经验，**未核实**。用 protox 或把生成代码入库，可以省掉 CI 中安装 protoc 这一步 |
| **qrcode** 8.2 | BSD（[PyPI](https://pypi.org/project/qrcode/)；classifier 中另有一条"Other/Proprietary License"，原因**未核实**） | 生成扫码登录的二维码（`src/util/auth/qrcode.py`），再由 QPainter 绘制 | **qrcode**（Rust crate）：在 core 中生成模块矩阵或 SVG，GUI 通过 DTO 拿去渲染；CLI 用同一个 crate 在终端里用 Unicode 方块输出 | MIT OR Apache-2.0（[crates.io](https://crates.io/crates/qrcode)） | GUI 和 CLI 共用一份实现，符合 ADR-006"业务逻辑只在 core"的要求 |
| **psutil** 7.2.2 | BSD-3-Clause（[PyPI](https://pypi.org/project/psutil/)） | **只用了** `disk_partitions(all=True)`，用来判断目录所在分区的文件系统类型（`src/util/common/io/directory.py`） | 在 **bili23-platform** 中自己实现：Windows 用 `windows` crate（GetVolumeInformationW、卷 GUID）；Linux 读 `/proc/self/mountinfo`；macOS 用 `statfs`（libc）。备选：**sysinfo** 的 `Disks` | windows：MIT OR Apache-2.0（[crates.io](https://crates.io/crates/windows)）；sysinfo：MIT（[crates.io](https://crates.io/crates/sysinfo)） | Plan 9.4 的"卷与挂载"本来就需要按平台实现，只为一个函数引入 sysinfo 不划算 |
| **verhub-sdk** 0.2.10 | Apache-2.0（[PyPI](https://pypi.org/project/verhub-sdk/)） | 检查更新（`src/util/misc/update.py`）：自建 httpx 客户端，走应用自己的代理与证书配置，关闭 SDK 的本地持久化 | 方案 A：官方 **Rust SDK `verhub-sdk` 0.2.10**。方案 B（**建议**）：在 bili23-api 中用自己的 reqwest 0.13 客户端直接调用 verhub 的 HTTP API（`/api/v1`），或者先向上游提 PR | Apache-2.0（[crates.io](https://crates.io/crates/verhub-sdk)，仓库 <https://github.com/IvanHanloth/verhub>） | Rust SDK 依赖 **reqwest 0.12** 和 **chrono**（[crates.io 依赖列表](https://crates.io/crates/verhub-sdk/0.2.10/dependencies)）。用它会多出一整套 reqwest/hyper/rustls，而 chrono 已有 RustSec "不再维护"公告（RUSTSEC-2026-0543）。另外 2.x 要求"检查更新不复用带 B 站 Cookie 的客户端"，SDK 能否接受外部传入的客户端**未核实** |
| **jeepney** 0.9.0（仅 Linux） | MIT（[PyPI](https://pypi.org/project/jeepney/)） | 纯 Python 的 D-Bus 实现，用来访问 Secret Service（`src/util/common/secret/secret_service.py`） | **keyring-core** + **zbus-secret-service-keyring-store**（基于 zbus，纯 Rust）；也可以直接用 **secret-service** crate | MIT OR Apache-2.0（[crates.io](https://crates.io/crates/keyring-core)、[crates.io](https://crates.io/crates/zbus-secret-service-keyring-store)、[crates.io](https://crates.io/crates/secret-service)）；zbus：MIT（[crates.io](https://crates.io/crates/zbus)） | 与 2.x 的出发点一致：不依赖 libdbus 这类 C 库，便于 musl 静态构建 CLI。探针确认依赖图中没有 openssl-sys |
| **keyring** 25.7.0（仅 macOS） | MIT（[PyPI](https://pypi.org/project/keyring/)） | 访问 Keychain（`src/util/common/secret/keychain.py`） | **keyring-core** + **apple-native-keyring-store**（底层是 security-framework） | MIT OR Apache-2.0（[crates.io](https://crates.io/crates/apple-native-keyring-store)、[crates.io](https://crates.io/crates/security-framework)） | — |
| （2.x 自己用 ctypes 实现的 DPAPI） | — | Windows 凭据加密（`src/util/common/secret/dpapi.py`） | **windows** crate 的 `Win32_Security_Cryptography`（CryptProtectData）；安装版用 **windows-native-keyring-store**（凭据管理器，ADR-002） | MIT OR Apache-2.0（[crates.io](https://crates.io/crates/windows)、[crates.io](https://crates.io/crates/windows-native-keyring-store)） | 按 ADR-004 第 4 节，需要 `unsafe` 豁免 |
| **pytest** 9.1.1（dev） | MIT（[PyPI](https://pypi.org/project/pytest/)） | 单元测试与冒烟测试 | Rust：`cargo test` / **cargo-nextest** + **insta** + **proptest** + **wiremock** / **axum** + **assert_cmd** + **tempfile**；前端：**Vitest** + **Testing Library** + **Playwright** | 见第 2 节各行 | 不进入发行包 |
| **ruff** 0.16.7（dev） | MIT（[PyPI](https://pypi.org/project/ruff/)） | lint 门禁 | **clippy** + **rustfmt**（随工具链提供）；前端用 **ESLint + Prettier** 或 **Biome**（ADR-008，P5 前定） | clippy：MIT OR Apache-2.0（<https://github.com/rust-lang/rust-clippy>，**未逐项核实**）；ESLint / Prettier：MIT；Biome：MIT OR Apache-2.0（[npm](https://www.npmjs.com/package/@biomejs/biome)） | 不进入发行包 |
| （隐含）Python-Static 运行时 + 随附 FFmpeg | — | 运行时与 FFmpeg 的分发 | **不再需要 Python 运行时**；FFmpeg / ffprobe 改为取自 `ScottSloan/ffmpeg-build` 的 Release，作为 Tauri sidecar 分发（ADR-005 第 3 节） | FFmpeg GPL 构建，见第 3.3 节 | — |
| （隐含）`pyside6-rcc` 资源（`src/res`） | — | 图标、qss、i18n `.qm`、`captcha.html` | 改为前端静态资源（由 Vite 打包）；翻译改用 i18next 的 JSON | — | 2.x 自带图标（`src/res/icon`）的来源**未核实**。3.x 复用前要确认来源和许可 |

---

## 2. 3.x 候选依赖清单

### 2.1 Rust crates

兼容性一列：✅ 表示据 FSF 列表与 GPL-3.0 兼容；⚠️ 表示兼容但有附加条件；❓ 表示未核实。FSF 锚点：Expat（MIT）`#Expat`、Apache-2.0 `#apache2`、ISC `#ISC`、BSD-3 `#ModifiedBSD`、BSL-1.0 `#boost`、CC0 `#CC0`、Unlicense `#Unlicense`、Zlib `#ZLib`、MPL-2.0 `#MPL-2.0`、Unicode `#Unicode`。

#### 运行时、网络、存储、基础设施（ADR-003）

| crate | 用途 | 出处 | 最新稳定版 / 发布日期 | 许可证（SPDX） | GPL-3.0 | 维护 | 备注 |
|---|---|---|---|---|---|---|---|
| [tokio](https://crates.io/crates/tokio) | 异步运行时 | ADR-003 §1 | 1.54.1 / 2026-10-21 | MIT | ✅ | 活跃 | GUI 复用 `tauri::async_runtime` |
| [tokio-util](https://crates.io/crates/tokio-util) | `CancellationToken` | ADR-003 §1 | 0.7.20 / 2026-10-09 | MIT | ✅ | 活跃 | — |
| [reqwest](https://crates.io/crates/reqwest) | HTTP 客户端 | ADR-003 §2 | 0.13.5 / 2026-09-08 | MIT OR Apache-2.0 | ✅ | 活跃 | 0.13 的默认 feature 是 `default-tls`（= `rustls`）+ `charset` + `http2` + `system-proxy`。其中 `rustls` = aws-lc-rs 加密后端 + rustls-platform-verifier（[feature 列表](https://crates.io/crates/reqwest/0.13.5/features)）。建议关掉默认 feature，显式开启 `rustls`、`system-proxy`、`json`、`stream`；`http2` 等 P2 实测后再决定；**不开** `socks`（ADR-003 已定不做 SOCKS5） |
| [rustls](https://crates.io/crates/rustls) | TLS | ADR-003 §2 | 0.23.46 / 2026-10-14 | Apache-2.0 OR ISC OR MIT | ✅ | 活跃 | — |
| [rustls-platform-verifier](https://crates.io/crates/rustls-platform-verifier) | 用平台证书库校验证书（支持企业自签 CA） | ADR-003 §2 | 0.7.1 / 2026-09-24 | MIT OR Apache-2.0 | ✅ | 活跃 | reqwest 的 `rustls` feature 已经包含它。在 Linux 上通过 rustls-native-certs 读取系统 CA 文件，**不链接 OpenSSL** |
| [rustls-native-certs](https://crates.io/crates/rustls-native-certs) | 读取系统根证书（备选方案） | ADR-003 §2、Plan 9.4 | 0.8.5 / 2026-10-13 | Apache-2.0 OR ISC OR MIT | ✅ | 活跃 | 依赖 openssl-probe（MIT OR Apache-2.0），它只负责查找证书路径，**不链接 OpenSSL 库** |
| [aws-lc-rs](https://crates.io/crates/aws-lc-rs) / aws-lc-sys | rustls 的默认加密后端 | （reqwest 间接引入） | 1.19.0 / 2026-10-28；sys 0.47.0 | aws-lc-rs：ISC AND (Apache-2.0 OR ISC)；aws-lc-sys：`ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | ✅ | 活跃 | **有 C 依赖**：需要 C 编译器，非 FIPS 构建不需要 CMake 和 bindgen（[要求](https://aws.github.io/aws-lc-rs/requirements/index.html)）。Windows x64 推荐安装 NASM，也可以用 `prebuilt-nasm` feature 或 `AWS_LC_SYS_PREBUILT_NASM=1` 改用预构建目标文件（[Windows 要求](https://aws.github.io/aws-lc-rs/requirements/windows.html)）。musl 静态构建要在 P0 实测 |
| [ring](https://crates.io/crates/ring) | 加密后端（备选） | — | 0.17.14 / 2025-03-11 | Apache-2.0 AND ISC | ✅ | 最近一次发布在 2025-03，活跃度**未核实** | 用 reqwest 的 `rustls-no-provider` 加上 rustls 的 `ring` feature 即可切换。同样要编译 C 和汇编 |
| [rusqlite](https://crates.io/crates/rusqlite) / [libsqlite3-sys](https://crates.io/crates/libsqlite3-sys) | SQLite | ADR-003 §3 | 0.43.0 / 2026-11-15；sys 0.40.0 / 2026-11-11 | MIT（SQLite 本体属于公有领域：<https://www.sqlite.org/copyright.html>） | ✅ | 活跃 | 开启 `bundled` feature 会编译 SQLite 的 C 源码，**需要 C 编译器**，不依赖系统 SQLite |
| [rusqlite_migration](https://crates.io/crates/rusqlite_migration) | schema 迁移 | ADR-003 §3 | 2.9.0 / 2026-11-23 | Apache-2.0 | ✅ | 活跃 | 探针确认能和 rusqlite 0.43 一起解析 |
| [refinery](https://crates.io/crates/refinery) | schema 迁移（备选） | ADR-003 §3 | 0.10.0 / 2026-10-02 | MIT | ✅ | 活跃 | **探针发现冲突**：refinery-core 0.10 要求 `rusqlite >=0.23, <=0.40`，和 rusqlite 0.43 对 `links = "sqlite3"` 的要求冲突，无法解析。**建议选 rusqlite_migration** |
| [serde](https://crates.io/crates/serde) / [serde_json](https://crates.io/crates/serde_json) | 序列化 | ADR-003 §4 | 1.0.229 / 2026-07-18；1.0.154 / 2026-10-11 | MIT OR Apache-2.0 | ✅ | 活跃 | serde 在 D1 白名单内 |
| [toml](https://crates.io/crates/toml) | 配置文件 | ADR-003 §4 | 1.2.3 / 2026-11-25 | MIT OR Apache-2.0 | ✅ | 活跃 | 需要保留注释并回写时，考虑 toml_edit（同一仓库，许可证相同） |
| [thiserror](https://crates.io/crates/thiserror) / [anyhow](https://crates.io/crates/anyhow) | 错误类型 | ADR-003 §4 | 2.0.21 / 2026-09-23；1.0.105 / 2026-11-23 | MIT OR Apache-2.0 | ✅ | 活跃 | anyhow 只用在可执行程序里 |
| [tracing](https://crates.io/crates/tracing) | 日志门面 | ADR-003 §4 | 0.1.44 / 2025-12-18 | MIT | ✅ | 仓库活跃，发版不频繁 | — |
| [tracing-subscriber](https://crates.io/crates/tracing-subscriber) | 日志输出与过滤 | ADR-003 §4 | 0.3.23 / 2026-03-13 | MIT | ✅ | 同上 | 脱敏规则在 Layer 中实现 |
| [tracing-appender](https://crates.io/crates/tracing-appender) | 按天滚动的日志文件 | ADR-003 §4 | 0.2.5 / 2026-04-17 | MIT | ✅ | 同上 | — |
| [jiff](https://crates.io/crates/jiff) | 时间（候选） | ADR-003 §4 | 1.0.3 / 2026-11-24 | Unlicense OR MIT | ✅（选 MIT） | 活跃 | 内置时区数据由 jiff-tzdb 提供（Unlicense OR MIT）。各平台是否默认嵌入时区数据**未核实**。RustSec 推荐用它替代 chrono |
| [time](https://crates.io/crates/time) | 时间（候选） | ADR-003 §4 | 0.3.55 / 2026-08-01 | MIT OR Apache-2.0 | ✅ | 活跃 | — |
| [prost](https://crates.io/crates/prost) / [prost-build](https://crates.io/crates/prost-build) | 弹幕 protobuf | ADR-003 §4 | 0.14.6 / 2026-11-12 | Apache-2.0 | ✅ | 活跃 | prost-build 只在构建期使用，需要 protoc（凭经验，**未核实**）。备选 [protox](https://crates.io/crates/protox) 0.10.0（MIT OR Apache-2.0） |
| [uuid](https://crates.io/crates/uuid) / [bitflags](https://crates.io/crates/bitflags) | ID 与位标记 | ADR-004 D1 白名单 | 1.29.3 / 2026-11-17；2.13.2 / 2026-09-10 | Apache-2.0 OR MIT；MIT OR Apache-2.0 | ✅ | 活跃 | — |
| [md-5](https://crates.io/crates/md-5) / [sha2](https://crates.io/crates/sha2) / [hmac](https://crates.io/crates/hmac) | wbi（MD5）、bili_ticket（HMAC-SHA256）、ETag 的 MD5 校验 | Plan 附录 A（2.x 算法；ADR 中没有单独列出） | 0.11.0 / 2026-03-27；0.11.2 / 2026-11-25；0.13.0 / 2026-03-29 | MIT OR Apache-2.0 | ✅ | 活跃（RustCrypto） | 纯 Rust 实现 |
| [murmur3](https://crates.io/crates/murmur3) | buvid_fp 中的 murmur3 | Plan 附录 A | 0.5.2 / 2022-10-10 | `MIT/Apache-2.0`（旧写法，不是标准 SPDX） | ✅ | **停滞**（2022 年后没有发布） | 建议在 bili23-api 中自己实现（几十行，有黄金样例兜底） |

#### Tauri、打包与工程工具（ADR-004、ADR-005、ADR-008）

| crate / 工具 | 用途 | 出处 | 最新稳定版 / 发布日期 | 许可证（SPDX） | GPL-3.0 | 维护 | 备注 |
|---|---|---|---|---|---|---|---|
| [tauri](https://crates.io/crates/tauri) / [tauri-build](https://crates.io/crates/tauri-build) | GUI 外壳 | ADR-005、ADR-008 | 2.13.0 / 2026-11-28；2.8.0 / 2026-11-28 | Apache-2.0 OR MIT | ✅ | 活跃 | **需要系统库**：Linux 上是 WebKitGTK 4.1、GTK3、libsoup3，以及（tao 引入的）libdbus；Windows 上是 WebView2 运行时；macOS 上是 WKWebView。Tauri 官方给出的 Debian 依赖为 `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`（[前置依赖](https://v2.tauri.app/start/prerequisites/)），其中的 libssl-dev 对本项目的依赖图来说**不需要**（见第 3.1 节）。探针中 Linux 依赖链停留在 gtk-rs 0.18（见第 3.4 节） |
| [tauri-plugin-single-instance](https://crates.io/crates/tauri-plugin-single-instance) | 单实例 | ADR-002、ADR-005 | 2.5.5 / 2026-10-28 | Apache-2.0 OR MIT | ✅ | 活跃 | Linux 上通过 zbus 使用 D-Bus 会话总线，纯 Rust。**没有对应的 npm 包**（`@tauri-apps/plugin-single-instance` 在 npm 上返回 404），纯 Rust 插件就够用 |
| Tauri sidecar（`bundle.externalBin`） | 随包分发 ffmpeg / ffprobe | ADR-005 §3 | —（tauri-bundler 的功能） | 同 Tauri | ✅ | — | ADR-004 D3 禁止 core 依赖 tauri，所以 FFmpeg 由 bili23-media 用 `tokio::process` 直接启动，**只借用 Tauri 的打包功能，不需要 tauri-plugin-shell** |
| [tauri-plugin-dialog](https://crates.io/crates/tauri-plugin-dialog) / [tauri-plugin-opener](https://crates.io/crates/tauri-plugin-opener) | 选择目录、打开链接（候选） | ADR 未列出 | 2.8.4 / 2026-10-28；2.7.3 / 2026-11-10 | Apache-2.0 OR MIT | ✅ | 活跃 | "在文件管理器中显示"由 bili23-platform 自己实现（Plan 9.4），opener 只用于打开外部链接 |
| [tauri-specta](https://crates.io/crates/tauri-specta) / [specta](https://crates.io/crates/specta) / [specta-typescript](https://crates.io/crates/specta-typescript) | 从 Rust DTO 生成 TS 类型和调用函数 | ADR-008 | **只有 RC**：2.0.0-rc.29 / 2026-11-13；specta 2.0.0-rc.28 / 2026-11-05；specta-typescript 0.0.15。稳定版 1.0.x 停在 2023 年，属于 Tauri 1 时代 | MIT | ✅ | 开发活跃，但**一直没有发布正式版** | README 写明 v2 仍是 RC，示例全部用 `=` 精确锁定版本，正式发布要等 Tauri 发布上游 PR #15326（<https://github.com/specta-rs/tauri-specta>）。specta-macros 引入的 paste 有 RustSec "不再维护"公告。备选见第 3.4 节 |
| [cargo-deny](https://crates.io/crates/cargo-deny) | 许可证、安全公告、重复依赖检查 | ADR-004 | 0.22.2 / 2026-11-27 | MIT OR Apache-2.0 | ✅（只是工具，不分发） | 活跃 | 白名单草案见第 3.5 节 |
| xtask（自有代码） | 依赖规则检查、黄金样例、代码生成 | ADR-004 | — | 随项目，GPL-3.0 | — | — | 读 `cargo metadata` 通常会用到 [cargo_metadata](https://crates.io/crates/cargo_metadata) 0.23.1（MIT） |
| [cargo-dist](https://crates.io/crates/cargo-dist)（dist） | 独立 CLI 压缩包 | ADR-005 §1 | 0.34.0 / 2026-11-02 | MIT OR Apache-2.0 | ✅（工具） | 活跃（GitHub 2026-11-24 仍有推送） | ADR 中已经留了"自写 xtask 打包"这条退路 |
| [tauri-action](https://github.com/tauri-apps/tauri-action)（GitHub Action） | GUI 构建与发布 | ADR-005 | —（GitHub 2026-11-28 仍有推送） | MIT（GitHub API） | ✅（工具） | 活跃 | — |
| NSIS（由 Tauri bundler 下载使用） | Windows 安装包 | ADR-005 §1 | — | 主体为 zlib/libpng；bzip2 模块为 bzip2 许可；**LZMA 模块为 CPL-1.0**，并附带链接例外（<https://nsis.sourceforge.io/License>） | ✅（安装器是独立程序，属于聚合，见第 3.1 节） | 活跃 | 只是使用 NSIS 生成安装器，不修改也不再分发 NSIS 源码 |
| [cargo-nextest](https://crates.io/crates/cargo-nextest) | 测试运行器 | Plan 10.2 | 0.9.152 / 2026-11-13 | Apache-2.0 OR MIT | ✅（工具） | 活跃 | — |
| [tauri-driver](https://crates.io/crates/tauri-driver) | GUI 端到端测试（WebDriver） | ADR-008 | 2.2.0 / 2026-11-28 | Apache-2.0 OR MIT | ✅（工具） | 活跃 | — |
| [cargo-about](https://crates.io/crates/cargo-about) | 生成第三方许可证声明（建议新增） | 本文第 3.5 节 | 0.9.3 / 2026-10-26 | MIT OR Apache-2.0 | ✅（工具） | 活跃 | 用于生成随包附带的 `THIRD-PARTY-NOTICES` |

#### 媒体库、平台与 CLI（design 草案、Plan）

| crate | 用途 | 出处 | 最新稳定版 / 发布日期 | 许可证（SPDX） | GPL-3.0 | 维护 | 备注 |
|---|---|---|---|---|---|---|---|
| [xxhash-rust](https://crates.io/crates/xxhash-rust) | 快速哈希 xxh3-128 | design/03 | 0.8.21 / 2026-11-15 | BSL-1.0 | ✅（FSF#boost） | 活跃 | 开启 `xxh3` feature，纯 Rust。notify 9 也依赖它 |
| [twox-hash](https://crates.io/crates/twox-hash) | xxh3（备选） | — | 2.1.5 / 2026-10-04 | MIT | ✅ | 活跃 | 是否提供 xxh3-128 **未核实** |
| [blake3](https://crates.io/crates/blake3) | 完整校验 | design/03 | 1.8.8 / 2026-11-26 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | ✅（选 Apache-2.0 或 CC0） | 活跃 | 默认通过 cc 编译 C 和汇编的 SIMD 实现，**需要 C 编译器**。纯 Rust 模式的 feature 名**未核实** |
| [notify](https://crates.io/crates/notify) | 文件系统监听 | design/03、Plan | 9.0.0 / 2026-11-21 | CC0-1.0 | ✅（FSF#CC0；FSF 提醒 CC0 不授予专利许可） | 活跃 | 后端：Linux inotify（ISC）、macOS FSEvents、Windows ReadDirectoryChangesW |
| [trash](https://crates.io/crates/trash) | 移入回收站 | design/03 | 5.4.0 / 2026-11-17 | MIT | ✅ | 活跃（仓库已迁到 <https://github.com/Byron/trash-rs>） | 支持 Windows、macOS、XDG Desktop Portal 和 FreeDesktop Trash。网络盘上的行为 README 没有说明（**未核实**），与 design/03 待定事项第 4 条对应 |
| [fontdb](https://crates.io/crates/fontdb) | 枚举系统字体（弹幕 ASS） | Plan 9.4 | 0.24.0 / 2026-07-29 | MIT | ✅ | 正常 | Linux 上由纯 Rust 的 fontconfig-parser 解析配置，**不链接 libfontconfig**。探针显示 0.24 已经不依赖 ttf-parser |
| [ttf-parser](https://crates.io/crates/ttf-parser) | 字体解析 | 任务列出的候选 | 0.25.1 / 2024-11-29 | MIT OR Apache-2.0 | ✅ | **不再维护**：[RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html)（2026-06-28），公告建议改用 skrifa | 不建议新增依赖 |
| [ab_glyph](https://crates.io/crates/ab_glyph) | 字形度量（计算弹幕字宽） | 任务列出的候选 | 0.2.32 / 2025-09-28 | Apache-2.0 | ✅ | 仓库仍有推送（2026-11-23） | 通过 owned_ttf_parser 依赖 ttf-parser，**会把上面那条公告带进来** |
| [skrifa](https://crates.io/crates/skrifa) | 字体解析与度量（备选） | 本文建议 | 0.50.0 / 2026-11-10 | MIT OR Apache-2.0 | ✅ | 活跃（Google Fonts fontations） | RustSec 推荐的替代品 |
| [fontique](https://crates.io/crates/fontique) | 系统字体枚举与回退（备选） | 本文建议 | 0.13.0 / 2026-11-12 | Apache-2.0 OR MIT | ✅ | 活跃（linebender/parley） | 0.x，API 可能还会变 |
| [directories](https://crates.io/crates/directories) | 平台目录 | 任务列出的候选 | 6.0.0 / 2025-01-12 | MIT OR Apache-2.0 | ✅ | **GitHub 仓库 `dirs-dev/directories-rs` 已归档**（GitHub API 返回 `archived=true`） | 依赖 dirs-sys → option-ext（**MPL-2.0**） |
| [dirs](https://crates.io/crates/dirs) / [etcetera](https://crates.io/crates/etcetera) | 平台目录（备选） | 本文建议 | 7.0.0 / 2026-09-05（已迁到 codeberg）；0.11.0 / 2025-10-28 | MIT OR Apache-2.0 | ✅ | dirs 活跃；etcetera 一般 | ADR-002 要求 bili23-platform 是路径的唯一实现，3.x 的目录规则（包括便携模式）本来就要自己写，**建议只用 dirs 取系统基目录，或者完全自己实现** |
| [keyring](https://crates.io/crates/keyring) | 凭据存储（v4 是包装库） | Plan 7.3、ADR-002 | 4.2.0 / 2026-08-29 | MIT OR Apache-2.0 | ✅ | 活跃 | 上游建议**直接依赖 keyring-core 加所需的 store crate**，不要依赖带 `cli` feature 的主 crate（<https://github.com/open-source-cooperative/keyring-rs>） |
| [keyring-core](https://crates.io/crates/keyring-core) + [windows-native-keyring-store](https://crates.io/crates/windows-native-keyring-store) / [apple-native-keyring-store](https://crates.io/crates/apple-native-keyring-store) / [zbus-secret-service-keyring-store](https://crates.io/crates/zbus-secret-service-keyring-store) | 三平台凭据 | 同上 | 1.1.0 / 2026-11-20；1.1.0 / 2026-05-24；1.0.3 / 2026-11-22；1.0.1 | MIT OR Apache-2.0 | ✅ | 活跃 | Linux 的另一个选项 [dbus-secret-service-keyring-store](https://crates.io/crates/dbus-secret-service-keyring-store) 1.0.1 依赖 **libdbus**（C 库），不利于 musl 静态构建，不建议用。Secret Service 在无桌面环境（服务器、Docker）里可能不可用，要回退到 0600 明文并提示（Plan 9.4） |
| [secret-service](https://crates.io/crates/secret-service) | Secret Service 客户端 | 同上 | 6.0.0 / 2026-11-22（探针解析到 5.2.0） | MIT OR Apache-2.0 | ✅ | 活跃 | 探针中没有 openssl-sys，加密走纯 Rust |
| [zbus](https://crates.io/crates/zbus) | D-Bus（间接依赖） | — | 6.5.0 / 2026-11-20（探针解析到 5.19.0） | MIT | ✅ | 活跃 | zbus 5 系列的 zvariant、zbus_names、zvariant_derive 已被 RustSec 标为"不再维护"（[RUSTSEC-2026-0370](https://rustsec.org/advisories/RUSTSEC-2026-0370.html)、0371、0372），这几个 crate 已经并入 zbus 6。需要等 secret-service、tauri-plugin-single-instance、tauri-plugin-opener 升级到 zbus 6 |
| [windows](https://crates.io/crates/windows) / [windows-sys](https://crates.io/crates/windows-sys) | DPAPI、SHOpenFolderAndSelectItems、卷信息、`CREATE_NO_WINDOW` | Plan 9.4 | 0.62.2 / 2025-10-06；0.61.2 / 2025-10-06 | MIT OR Apache-2.0 | ✅ | 活跃（微软） | 第三方的 [windows-dpapi](https://crates.io/crates/windows-dpapi)（0.2.0，下载量小）不建议用，直接调用 windows crate 即可 |
| [security-framework](https://crates.io/crates/security-framework) | macOS Keychain（间接依赖） | — | 3.7.0 / 2026-02-20 | MIT OR Apache-2.0 | ✅ | 活跃 | — |
| [sysinfo](https://crates.io/crates/sysinfo) | 磁盘与分区信息（可选） | 第 1 节 | 0.40.4 / 2026-11-16 | MIT | ✅ | 活跃 | 只在自己实现成本过高时才引入 |
| [qrcode](https://crates.io/crates/qrcode) | 登录二维码 | 第 1 节 | 0.15.0 / 2026-11-19 | MIT OR Apache-2.0 | ✅ | 活跃 | 默认 feature 会引入 image crate，只要 SVG 或矩阵时可以关掉默认 feature（具体 feature 名**未核实**） |
| [clap](https://crates.io/crates/clap) | CLI 参数解析 | Plan、ADR-004 D3 | 4.6.10 / 2026-11-24 | MIT OR Apache-2.0 | ✅ | 活跃 | 只允许出现在 `apps/*` 中 |
| [indicatif](https://crates.io/crates/indicatif) | CLI 进度条 | ADR-004 D3 | 0.18.6 / 2026-07-01 | MIT | ✅ | 正常 | 只允许出现在 `apps/*` 中 |
| [schemars](https://crates.io/crates/schemars) | 导出 JSON Schema | ADR-006 | 1.2.3 / 2026-10-12 | MIT | ✅ | 活跃 | 探针中 tauri-utils 还依赖 schemars 0.8 / 0.9，会出现重复版本 |
| [insta](https://crates.io/crates/insta) | 快照测试（dev） | ADR-006、Plan 10.2 | 1.49.0 / 2026-10-03 | Apache-2.0 | ✅ | 活跃 | — |
| [proptest](https://crates.io/crates/proptest) | 属性测试（dev） | Plan 10.2 | 1.12.0 / 2026-10-10 | MIT OR Apache-2.0 | ✅ | 活跃 | — |
| [wiremock](https://crates.io/crates/wiremock) | HTTP 模拟（dev） | Plan 10.2 | 0.6.5 / 2025-08-24 | `MIT/Apache-2.0`（旧写法） | ✅ | 一般（最近一次发布 2025-08） | 假 CONNECT 代理和 Range 故障注入，用 axum 或 hyper 自己写更灵活 |
| [axum](https://crates.io/crates/axum) | 本地测试服务器（dev） | Plan 10.2 | 0.8.9 / 2026-04-14 | MIT | ✅ | 活跃 | — |
| [assert_cmd](https://crates.io/crates/assert_cmd) | CLI 端到端测试（dev） | Plan 10.2 | 2.2.2 / 2026-05-11 | MIT OR Apache-2.0 | ✅ | 正常 | — |
| [tempfile](https://crates.io/crates/tempfile) | 临时目录（dev） | Plan 10.2 | 3.27.0 / 2026-03-11 | MIT OR Apache-2.0 | ✅ | 正常 | — |

#### 探针：Rust 传递依赖的许可证分布（674 个包）

| 许可证表达式 | 包数 | 说明 |
|---|---|---|
| MIT OR Apache-2.0（含 `Apache-2.0 OR MIT`，以及 `MIT/Apache-2.0` 等旧写法） | 392 | 选 MIT |
| MIT | 158 | — |
| Zlib OR Apache-2.0 OR MIT 等三选一 | 25 | — |
| Unicode-3.0 | 18 | icu_* / zerovec / yoke / tinystr / litemap / writeable / potential_utf，由 url → idna 引入；另有 unicode-ident 为 `(MIT OR Apache-2.0) AND Unicode-3.0` |
| Unlicense OR MIT | 17 | jiff、memchr、regex 系等 |
| Apache-2.0（单一） | 13 | prost 系、insta、similar、tao、sync_wrapper、ab_glyph 等 |
| **MPL-2.0** | **7** | cssparser ×2、cssparser-macros、dtoa-short、selectors ×2（tauri-utils / wry → dom_query 引入）；**option-ext**（directories / dirs → dirs-sys 引入） |
| ISC | 5 | rustls-webpki、untrusted、inotify、inotify-sys、libloading |
| Zlib | 4 | foldhash ×2、slotmap、zlib-rs |
| BSD-3-Clause | 3 | subtle（rustls 引入）、alloc-no-stdlib、alloc-stdlib（brotli，Tauri 引入） |
| BSD-2-Clause | 1 | Inflector（specta-macros 引入） |
| BSL-1.0 | 1 | xxhash-rust（ryu 为 `Apache-2.0 OR BSL-1.0`） |
| CC0-1.0 | 1 | notify |
| Apache-2.0 WITH LLVM-exception | 1 | target-lexicon（system-deps 引入，构建期） |
| **CDLA-Permissive-2.0** | 1 | webpki-root-certs。它只在 `cfg(target_arch = "wasm32")` 下才是 rustls-platform-verifier 的依赖（[依赖列表](https://crates.io/crates/rustls-platform-verifier/0.7.1/dependencies)），**本项目的五个目标都不会编译它** |
| 其他组合 | 若干 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`（5 个）、`Apache-2.0 AND ISC`（ring）、`MIT AND BSD-3-Clause`（matchit）、`MIT OR Apache-2.0 OR LGPL-2.1-or-later`（r-efi，选 MIT）、`CC0-1.0 OR MIT-0 OR Apache-2.0`（dunce、constant_time_eq）、aws-lc 系 |

探针中**没有** openssl、openssl-sys、native-tls、任何 GPL / AGPL / LGPL-only 的包，也没有缺少 `license` 字段的包。

探针中有 RustSec 公告的包（已剔除撤回的公告）：

| 包 | 公告 | 类型 | 由谁引入 |
|---|---|---|---|
| chrono 0.4.45 | [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) | 不再维护 | serde_with（← tauri-utils）；verhub-sdk（Rust 版） |
| glib 0.18.5 | [RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html) | 不健全（`VariantStrIter`） | Tauri 的 Linux 依赖链（gtk-rs 0.18） |
| proc-macro-error 1.0.4 | [RUSTSEC-2024-0370](https://rustsec.org/advisories/RUSTSEC-2024-0370.html) | 不再维护 | glib-macros / gtk3-macros 0.18 |
| paste 1.0.15 | [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) | 不再维护 | specta / tauri-specta RC |
| ttf-parser 0.25.1 | [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html) | 不再维护 | ab_glyph（owned_ttf_parser） |
| zvariant / zbus_names / zvariant_derive 5.x | [RUSTSEC-2026-0370](https://rustsec.org/advisories/RUSTSEC-2026-0370.html) / [0371](https://rustsec.org/advisories/RUSTSEC-2026-0371.html) / [0372](https://rustsec.org/advisories/RUSTSEC-2026-0372.html) | 不再维护（已并入 zbus 6） | zbus 5（← secret-service、tauri-plugin-single-instance、tauri-plugin-opener） |

### 2.2 前端 npm 包（ADR-008）

前端代码会被打包进安装包，所以 `dependencies` 中的包随程序一起**分发**；`devDependencies` 中的包只在构建时使用，不分发。

| 包 | 用途 | 出处 | 最新版 / registry 最后更新 | 许可证（SPDX） | GPL-3.0 | 维护 | 备注 |
|---|---|---|---|---|---|---|---|
| [react](https://www.npmjs.com/package/react) / [react-dom](https://www.npmjs.com/package/react-dom) | UI 框架 | ADR-008【已定】 | 19.3.1 / 2026-11-26 | MIT | ✅ | 活跃 | 分发 |
| [typescript](https://www.npmjs.com/package/typescript) | 类型系统（dev） | ADR-008【已定】 | 7.0.2 / 2026-11-28 | Apache-2.0 | ✅ | 活跃 | 刚升了大版本，typescript-eslint、Vite 插件、tauri-specta 生成代码与它的兼容性要在 U2 核实（**未核实**） |
| [vite](https://www.npmjs.com/package/vite) / [@vitejs/plugin-react](https://www.npmjs.com/package/@vitejs/plugin-react) | 构建（dev） | ADR-008【已定】 | 8.4.0 / 2026-11-26；6.3.0 / 2026-11-25 | MIT | ✅ | 活跃 | 探针中 vite 引入了 lightningcss（**MPL-2.0**，只在开发期使用，不分发） |
| [pnpm](https://www.npmjs.com/package/pnpm) | 包管理（工具） | ADR-008 | 12.23.0 / 2026-11-26 | MIT | ✅ | 活跃 | `pnpm licenses list` 可以导出许可证清单（命令是否存在**未核实**） |
| [@fluentui/react-components](https://www.npmjs.com/package/@fluentui/react-components) | 组件库 v9 | ADR-008【已定】 | 9.75.3 / 2026-11-27 | MIT | ✅ | 活跃（微软） | 分发。默认字体栈是 CSS `'Segoe UI', 'Segoe UI Web (West European)', -apple-system, BlinkMacSystemFont, Roboto, 'Helvetica Neue', sans-serif`，**不内置字体文件**（见第 3.2 节） |
| [@fluentui/react-icons](https://www.npmjs.com/package/@fluentui/react-icons) | 图标 | ADR-008【已定】 | 2.0.347 / 2026-11-18 | MIT（上游仓库 <https://github.com/microsoft/fluentui-system-icons> 同样是 MIT） | ✅ | 活跃 | 分发。要按需导入，避免整包打进去 |
| [@fluentui/react-motion-components-preview](https://www.npmjs.com/package/@fluentui/react-motion-components-preview) | Fluent 自带的 motion 组件 | ADR-008 | 0.15.11 / 2026-11-27 | MIT | ✅ | 活跃，但仍是 **preview** | API 可能变化 |
| [@griffel/react](https://www.npmjs.com/package/@griffel/react) | CSS-in-JS（间接依赖） | ADR-008 | 1.7.8 / 2026-09-23 | MIT | ✅ | 正常 | — |
| [motion](https://www.npmjs.com/package/motion) | 布局动画与共享元素过渡 | ADR-008 | 14.14.0 / 2026-11-13 | MIT | ✅ | 活跃 | 和 framer-motion 是同一仓库，许可证相同。上游另有付费的 Motion+，本项目不使用 |
| [@dnd-kit/core](https://www.npmjs.com/package/@dnd-kit/core) / [@dnd-kit/sortable](https://www.npmjs.com/package/@dnd-kit/sortable) | 命名编辑器拖拽 | ADR-008 | 6.3.1 / 2024-12-05；10.0.0 / 2024-12-04 | MIT | ✅ | **旧 API 自 2024-12 起没有新版本** | 新一代 [@dnd-kit/react](https://www.npmjs.com/package/@dnd-kit/react) 0.5.3（2026-10-31）仍是 0.x。见第 3.4 节 |
| [@tanstack/react-virtual](https://www.npmjs.com/package/@tanstack/react-virtual) | 虚拟列表 | ADR-008 | 3.14.28 / 2026-11-22 | MIT | ✅ | 活跃 | — |
| [react-arborist](https://www.npmjs.com/package/react-arborist) | 树（备选） | ADR-008 | 4.0.2 / 2026-11-26 | MIT | ✅ | 活跃（GitHub 2026-11-26 仍有推送） | ADR-008 优先评估 Fluent 的 Tree 加 TanStack Virtual |
| [zustand](https://www.npmjs.com/package/zustand) | 客户端状态 | ADR-008 | 5.1.0 / 2026-11-06 | MIT | ✅ | 活跃 | — |
| [@tanstack/react-query](https://www.npmjs.com/package/@tanstack/react-query) | 封装 Tauri command | ADR-008 | 5.108.4 / 2026-11-23 | MIT | ✅ | 活跃 | — |
| [@tauri-apps/api](https://www.npmjs.com/package/@tauri-apps/api) / [@tauri-apps/cli](https://www.npmjs.com/package/@tauri-apps/cli) | Tauri JS API / CLI（dev） | ADR-005、ADR-008 | 2.13.0 / 2026-11-28；2.12.6 / 2026-11-18 | Apache-2.0 OR MIT | ✅ | 活跃 | — |
| tauri-specta 生成的 TS 绑定 | 类型与调用函数 | ADR-008 | 跟随 Rust 侧版本 | 生成代码随项目（GPL-3.0） | — | 见第 2.1 节 | 生成产物入库，CI 中比对 diff |
| [i18next](https://www.npmjs.com/package/i18next) / [react-i18next](https://www.npmjs.com/package/react-i18next) | 国际化 | ADR-008 | 27.2.10 / 2026-11-27；18.0.3 / 2026-11-19 | MIT | ✅ | 活跃 | 备选 FormatJS：[react-intl](https://www.npmjs.com/package/react-intl) 12.2.2，BSD-3-Clause ✅ |
| [vitest](https://www.npmjs.com/package/vitest) | 单元测试（dev） | ADR-008 | 5.1.2 / 2026-11-25 | MIT | ✅ | 活跃 | 配合 [jsdom](https://www.npmjs.com/package/jsdom) 31.0.1（MIT） |
| [@testing-library/react](https://www.npmjs.com/package/@testing-library/react) / [user-event](https://www.npmjs.com/package/@testing-library/user-event) / [jest-dom](https://www.npmjs.com/package/@testing-library/jest-dom) | 组件测试（dev） | ADR-008 | 16.3.3 / 2026-08-27；14.6.13 / 2026-11-18；8.0.0 / 2026-11-19 | MIT | ✅ | 正常 | — |
| [@playwright/test](https://www.npmjs.com/package/@playwright/test) | 视觉回归（dev） | ADR-008 | 1.65.1 / 2026-11-28 | Apache-2.0 | ✅ | 活跃（微软） | 浏览器二进制在 CI 中下载，不分发（2026-11-30 起 CI 不运行测试，视觉回归改为本机运行，见 ADR-009 与推迟事项 P5-16） |
| [eslint](https://www.npmjs.com/package/eslint) + [prettier](https://www.npmjs.com/package/prettier)，或 [@biomejs/biome](https://www.npmjs.com/package/@biomejs/biome) | 代码规范（dev） | ADR-008（P5 前定） | 10.16.0；3.10.1；2.6.9 | MIT；MIT；MIT OR Apache-2.0 | ✅ | 活跃 | — |

**探针：npm 传递依赖的许可证分布**

- 会被分发的生产依赖共 121 个包：MIT 118 个，另有 Apache-2.0 1 个（@swc/helpers）、Apache-2.0 OR MIT 1 个（@tauri-apps/api）、0BSD 1 个（tslib，FSF#Zero-BSD 判为兼容）。
- 只在开发期使用的依赖中出现了：MPL-2.0（lightningcss 及其各平台二进制，共 12 个）、BlueOak-1.0.0（lru-cache）、ISC、BSD-2-Clause、BSD-3-Clause。这些都不分发。

---

## 3. 风险与建议

### 3.1 许可证方向与需要注意的项

| 项 | 结论 | 来源 |
|---|---|---|
| **宽松许可证 → GPL-3.0** | MIT（Expat）、BSD-2/3、ISC、Zlib、BSL-1.0、Unicode、0BSD、Unlicense、CC0 都可以并入 GPL-3.0 作品，结果整体按 GPL-3.0 分发。方向是单向的 | [FSF 列表](https://www.gnu.org/licenses/license-list.html)：#Expat、#ModifiedBSD、#FreeBSD、#ISC、#ZLib、#boost、#Unicode、#Zero-BSD、#Unlicense、#CC0 |
| **Apache-2.0** | **与 GPLv3 兼容，与 GPLv2 不兼容**，原因是专利终止和赔偿条款。3.x 的许可证要写成 `GPL-3.0-only` 或 `GPL-3.0-or-later`，**不能退回 GPL-2.0-only**。双许可的包选 MIT 分支即可 | FSF#apache2 |
| **MPL-2.0**（option-ext、cssparser 系、selectors、dtoa-short；前端开发期的 lightningcss） | 文件级 copyleft。MPL-2.0 第 3.3 节允许把它和 GPL 代码组成"更大的作品"并按 GPL 分发，**条件是这些 MPL 文件本身仍然可以按 MPL 获取**。本项目不修改这些 crate，源码在 crates.io 上公开可取，满足条件。如果某个文件带有"Incompatible With Secondary Licenses"声明，就不能这样组合，这几个 crate 中是否有这种声明**未逐个核实**，建议 P0 时 grep 一遍 | FSF#MPL-2.0 |
| **OpenSSL** | 旧版 OpenSSL 许可证（OpenSSL License 加 SSLeay）**与 GPL 不兼容**；OpenSSL 3.0 起改为 Apache-2.0。3.x 用 rustls，探针中**没有** openssl-sys / native-tls。Tauri 官方 Linux 前置依赖中虽然列了 libssl-dev，但本项目的依赖图不需要它。**建议**在 cargo-deny 的 `bans.deny` 中禁用 `openssl`、`openssl-sys`、`native-tls`，防止误引入（例如某个插件默认开启 native-tls） | FSF#OpenSSL；[Tauri 前置依赖](https://v2.tauri.app/start/prerequisites/) |
| **aws-lc-sys** | 当前版本（0.47.0）的 license 字段已经不含 `OpenSSL`，表达式中各项都与 GPL-3.0 兼容。不过 AWS-LC 源自 BoringSSL / OpenSSL，源码文件里是否还残留旧 OpenSSL 许可声明**未核实**。如果不放心，可以改用 ring（Apache-2.0 AND ISC），只需切换 reqwest 和 rustls 的 feature | [crates.io aws-lc-sys](https://crates.io/crates/aws-lc-sys) |
| **CDLA-Permissive-2.0**（webpki-root-certs） | FSF 列表**没有收录**，兼容性**未核实**。好在它只在 wasm32 目标上才会被编译，用 cargo-deny 的 `[graph] targets` 限定五个发布目标后就不会出现。不建议把它放进全局白名单 | 同第 2.1 节探针表 |
| **LGPL-2.1-or-later**（r-efi 三选一中的一项） | 选 MIT 分支即可，不需要允许 LGPL | — |
| **WebView2 / WKWebView / WebKitGTK** | WebKit 采用 LGPL 与 BSD 双许可（<https://webkit.org/licensing-webkit/>；WebKitGTK 是否完全相同，该页面没有说明，**未核实**）。WebView2 运行时是微软的系统组件。三者都在运行时由系统提供，属于 GPLv3 第 1 节定义的"系统库"，不计入"对应源码"，也不随本项目分发 | [GPL FAQ#SystemLibraryException](https://www.gnu.org/licenses/gpl-faq.html#SystemLibraryException) |
| **NSIS 安装器** | NSIS 主体为 zlib/libpng；LZMA 模块为 CPL-1.0，并附带链接例外。安装器存根和 3.x 程序是**分别独立的程序**，一起打包属于"聚合"，GPL 允许 | <https://nsis.sourceforge.io/License>；[GPL FAQ#MereAggregation](https://www.gnu.org/licenses/gpl-faq.html#MereAggregation) |
| **3.x 自身许可证的 SPDX 写法** | 2.x 只写了 `GPL-3.0`，这个标识在 SPDX 中已经弃用。3.x 的 `Cargo.toml` 和 `package.json` 要明确写 `GPL-3.0-only` 或 `GPL-3.0-or-later`，由维护者决定。cargo-deny 0.18.4 起对 GNU 许可证做严格匹配，`GPL-3.0` 不会匹配 `GPL-3.0-only` | [cargo-deny licenses 配置](https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html) |
| **旧写法 `MIT/Apache-2.0`**（wiremock、murmur3、bitflags 1.x 等约 30 个包） | 这不是合法的 SPDX 表达式。cargo-deny 是否以宽松模式把 `/` 当作 OR 解析，文档页面没有说明，**未核实**；P0 跑一次 `cargo deny check licenses` 就能确认，解析不了的用 `clarify` 处理 | 同上 |

### 3.2 字体、图标与其他资源

| 资源 | 结论 | 来源 |
|---|---|---|
| Fluent 图标（`@fluentui/react-icons`） | MIT。打包进前端 bundle 后，要在第三方声明中保留 MIT 版权声明 | [npm](https://www.npmjs.com/package/@fluentui/react-icons)；<https://github.com/microsoft/fluentui-system-icons> |
| Fluent UI 默认字体 | v9 只声明 CSS 字体栈（以 `Segoe UI` 开头），**不带字体文件**。Windows 上用系统自带的 Segoe UI，macOS 回退到 `-apple-system`，Linux 回退到 Roboto 或 sans-serif。**不要把 Segoe UI 字体文件打进安装包**：它是微软的字体，再分发条款**未核实**，默认视为不可再分发。如果需要三平台字体一致，应选 OFL-1.1 字体（例如 Noto Sans SC、Inter），由维护者决定 | [Fluent v9 Typography](https://fluentuipr.z22.web.core.windows.net/pull/36784/docs/react/foundations/typography)；<https://github.com/microsoft/fluentui/issues/27673> |
| OFL-1.1 字体（如果要随包分发） | FSF 认定它是"自由的 copyleft 字体许可证"，唯一的特殊要求是不能单独售卖字体，随软件一起分发即可满足。字体作为独立文件随包分发属于聚合，和 GPL-3.0 不冲突。随包时要附上 OFL 文本 | FSF#SILOFL |
| 弹幕 ASS 字体 | 只在 ASS 中**引用系统字体名**，用 fontdb 读取系统字体做度量，不嵌入也不分发字体文件，因此没有字体许可问题 | Plan 9.4 |
| geetest 验证页（2.x 的 `src/res/html/captcha.html`） | 运行时从远程加载第三方脚本，不随包分发脚本，也就不涉及分发许可；但 3.x 的 WebView CSP 要放行对应域名（Plan P5：geetest 放在 WebView 中） | 2.x 源码 |
| 应用图标与 Logo（2.x `assets/app.svg` 等） | 默认是作者自有资源，但**未核实**有没有第三方来源。`src/res/icon` 中的界面图标来源**未核实**，3.x 改用 Fluent 图标后可以不再沿用 | — |

### 3.3 FFmpeg（GPL 构建）的分发义务

**事实**（来自 <https://github.com/ScottSloan/ffmpeg-build> 的 README，2026-11-28 查看）：

- 构建开启了 `--enable-gpl`，README 中**没有出现** `--enable-version3` 和 `--enable-nonfree`。
- 外部库只有 zlib 和 libmp3lame 3.100（LAME 源码包放在仓库里），**没有** x264 / x265。
- 用 `--disable-everything` 关掉全部组件后按需开启；Windows 和 Linux 是静态链接。
- 仓库**没有 LICENSE 文件，也还没有任何 Release**。这些已经列入 ADR-005 第 3 节的待办。

**由此推断**（**需要维护者确认**；FFmpeg 官方说明"只要用到 GPL 部分，整个 FFmpeg 就适用 GPL"，见 <https://ffmpeg.org/legal.html>）：

- 产物按 **GPL-2.0-or-later** 分发。没开 version3，所以不是 GPL-3.0。
- LAME 是 LGPL，zlib 是 Zlib 许可，都被静态链接进 ffmpeg 可执行文件。

**3.x 的义务与建议**

1. **与主程序的关系**：3.x 以独立进程（sidecar）调用 FFmpeg，交互方式是 exec 加管道，属于 GPL FAQ 所说的"聚合"。所以 FFmpeg 的许可不影响 3.x 自身，反过来也一样（[GPL FAQ#MereAggregation](https://www.gnu.org/licenses/gpl-faq.html#MereAggregation)）。即使以后改为链接 libav*，GPL-2.0-or-later 也可以和 GPL-3.0 组合；不过 Plan A6 已经决定继续用外部进程。
2. **源码提供**：凡是分发 ffmpeg / ffprobe 二进制的地方，包括 GUI 安装包、Windows 便携 zip、CLI 压缩包，以及以后的 Docker 镜像，都要能拿到**完整的对应源码**，包括：
   - FFmpeg 源码包、LAME 源码包、zlib 源码；
   - `build.sh` 和完整的 configure 参数；
   - 如果打了补丁，还要附上补丁。
   
   最简单的做法是在 ffmpeg-build 的每个 Release 中附上这些源码包和 `SHA256SUMS`。这也正是 FFmpeg 官方检查清单建议的"把源码放在与二进制同一服务器上"。
3. **随包声明**：在安装包、便携 zip、CLI 压缩包中各放一份 `licenses/ffmpeg/`，内容包括 GPL-2.0 文本、LGPL 文本（LAME）、Zlib 许可、configure 参数，以及对应 Release 的源码链接。"关于"页面和 `bili23 doctor` 的输出中显示 FFmpeg 的版本和许可。
4. **锁定文件同时记录源码校验值**：ADR-005 中的 `tools/ffmpeg.lock.toml` 除了记录二进制的 SHA-256，也记录对应源码包的 SHA-256，保证"分发的二进制"和"提供的源码"能一一对应。
5. **签名不影响 GPL 义务**：Certum / Apple 签名只是附加在产物上，不改变许可。
6. **SYSTEM / CUSTOM 来源**：用户自己提供的 FFmpeg 不由本项目分发，本项目也没有义务提供它的源码。

### 3.4 维护风险较高的依赖及备选

| 依赖 | 风险 | 建议 / 备选 |
|---|---|---|
| **tauri-specta / specta**（v2 RC） | 只有 RC 版，示例要求精确锁定版本；正式版要等 Tauri 发布上游 PR；specta-macros 引入的 paste 已不再维护 | ① 精确锁定版本，并把生成的 TS 绑定入库，CI 中比对 diff，这样换方案时前端代码不受影响；② 备选 [ts-rs](https://crates.io/crates/ts-rs) 12.0.1（MIT，2026-01-31）只生成类型，command 调用的封装自己写；③ ADR-006 的 schemars 导出 JSON Schema 可以作为第三条路 |
| **ttf-parser / ab_glyph** | ttf-parser 已不再维护（RUSTSEC-2026-0192），ab_glyph 通过它间接受影响 | 用 **fontdb**（0.24 已不依赖 ttf-parser）负责枚举字体，用 **skrifa** 读取字形度量；需要回退链时评估 fontique |
| **directories** | GitHub 仓库已归档 | 用 **dirs** 7（codeberg）只取系统基目录，3.x 的目录规则在 bili23-platform 中自己实现（ADR-002 本来就这样要求）；或者完全不用第三方库。dirs 仍会引入 option-ext（MPL-2.0），按第 3.5 节的例外处理 |
| **refinery** | 和 rusqlite 0.43 解析冲突 | 选 **rusqlite_migration**，作为 ADR-003 待定事项的结论建议 |
| **@dnd-kit/core / sortable** | 自 2024-12 起没有新版本；上游在开发 @dnd-kit/react（0.x） | U2 spike 时同时试 core 6.x（稳定版，锁定版本）和 @dnd-kit/react 0.5.x；备选 Atlassian 的 pragmatic-drag-and-drop（许可证和维护情况**未核实**） |
| **@fluentui/react-motion-components-preview** | preview 包，API 可能变化 | 封装一层动画组件，业务代码不直接依赖它 |
| **gtk-rs 0.18**（Tauri 的 Linux 依赖链） | gtk3-rs 已停止维护（RustSec 的相关公告已撤回）；glib 0.18 有不健全公告；proc-macro-error 已不再维护 | 这些都由 Tauri 引入，本项目改变不了。在 cargo-deny 中逐条忽略，写明理由和复审日期，并跟踪 Tauri 迁到 GTK4 或新版 webkit2gtk 的进度（crates.io 上已经有 webkit2gtk 3.0.0 和 gtk 0.19，Tauri 何时采用**未核实**） |
| **zbus 5 系列** | zvariant / zbus_names 已不再维护（并入 zbus 6） | 等 secret-service（6.0.0 是否已改用 zbus 6 **未核实**）和 Tauri 插件升级；在此之前在 cargo-deny 中忽略，并写明复审日期 |
| **chrono**（间接依赖） | 已不再维护（RUSTSEC-2026-0543） | 3.x 自身用 jiff 或 time，不直接依赖 chrono。由 tauri-utils → serde_with 引入的部分暂时忽略；verhub 检查更新改为直接调 API，可以少一条引入路径 |
| **verhub-sdk（Rust 版）** | 依赖 reqwest 0.12 和 chrono | 直接调 HTTP API，或者向上游提 PR（升级到 reqwest 0.13，去掉 chrono） |
| **murmur3** | 2022 年后没有发布 | 自己实现 |
| **wiremock** | 最近一次发布在 2025-08 | 关键的故障注入（假 CONNECT 代理、Range 中断）用 axum 或 hyper 自己写；wiremock 只用于普通的接口录制回放 |
| **aws-lc-sys**（C 构建） | 构建链复杂：Windows 上要 NASM 或预构建目标文件，musl 静态构建待验证 | P0 在五个目标上实测；不通过时切换到 ring |
| **cargo-dist** | 由单一公司主导 | ADR-005 已经留了 xtask 打包这条退路 |
| **TypeScript 7** | 大版本刚发布 | U2 中核实工具链兼容性；必要时先锁在能用的版本 |

### 3.5 cargo-deny 许可证白名单草案

**全局 `allow`**（SPDX 标识；双许可、多许可的包只要命中其中一项即可）：

```
MIT
Apache-2.0
Apache-2.0 WITH LLVM-exception
BSD-2-Clause
BSD-3-Clause
ISC
Zlib
BSL-1.0
Unicode-3.0
Unlicense
CC0-1.0
0BSD
MIT-0
```

**按 crate 设置的 `exceptions`**（不放进全局白名单，新出现的 MPL 依赖会被拦下来，需要人工复核）：

| crate | 额外允许 | 理由 |
|---|---|---|
| option-ext | MPL-2.0 | 由 dirs-sys 引入；本项目不修改，源码公开可取（第 3.1 节） |
| cssparser、cssparser-macros、selectors、dtoa-short | MPL-2.0 | 由 tauri-utils / wry → dom_query 引入；同上 |
| 本项目自己的 crate | GPL-3.0-only 或 GPL-3.0-or-later（按维护者的选择） | 也可以给 `publish = false` 的成员设置 `[licenses.private] ignore = true` |

**其他配置建议**

- **`[graph] targets`**：限定为 `x86_64-pc-windows-msvc`、`aarch64-apple-darwin`、`x86_64-apple-darwin`、`x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`x86_64-unknown-linux-musl`、`aarch64-unknown-linux-musl`。这样 wasm32 和 Android 专用的依赖（例如 CDLA-Permissive-2.0 的 webpki-root-certs）不会参与检查，`CDLA-Permissive-2.0` 也就**不必**进白名单。这一项在官方 licenses 配置页面上没有说明，需要对照 cargo-deny 的总配置文档确认（**未核实**）。
- **`confidence-threshold`**：保持默认值 0.8 或适当调高。只有许可证文件、没有 `license` 字段的包，用 `clarify` 加文件哈希锁定。
- **`bans.deny`**：`openssl`、`openssl-sys`、`native-tls`，可选再加 `dbus`。注意 tao 在 Linux GUI 上依赖 libdbus，所以禁用 `dbus` 只能针对 CLI 的依赖图，可以用 xtask 按产物分别检查。`multiple-versions = "warn"`，因为探针中 schemars、toml、windows-sys 等都有多个版本。
- **`advisories.ignore`** 初始清单：每条都写明理由和复审日期，并在每个大版本发布前复审。
  - RUSTSEC-2024-0429（glib）
  - RUSTSEC-2024-0370（proc-macro-error）
  - RUSTSEC-2024-0436（paste）
  - RUSTSEC-2026-0370 / 0371 / 0372（zbus 5 系列）
  - RUSTSEC-2026-0543（chrono，只限间接依赖）
  - 如果仍然使用 ab_glyph，还要加 RUSTSEC-2026-0192
- **前端**：cargo-deny 不覆盖 npm。建议在 xtask 中读取 pnpm lockfile 或 `pnpm licenses list` 的输出，对**生产依赖**套用同一份白名单（另加 `0BSD`）；开发依赖只记录，不拦截。
- **第三方声明**：用 cargo-about 生成 Rust 部分的声明，前端部分由 xtask 汇总，FFmpeg 部分见第 3.3 节。三者合并为 `THIRD-PARTY-NOTICES`，随 GUI 安装包、便携 zip 和 CLI 压缩包一起分发，并在"关于"页面中提供入口。
