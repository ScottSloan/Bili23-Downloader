# ADR-005 平台、产物与签名矩阵

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（2026-11-29，P0 结束后由维护者评审通过，含签名流程与"P0 实测与回填"一节）；§3 第 5 条"CI 跑媒体处理的集成测试"已由 [ADR-009](ADR-009-local-tests-and-fixtures.md) 取代（2026-11-30，改为发布前本机运行 `cargo xtask pre-release`） |
| 日期 | 2026-11-28 |
| 关联 | Plan 9.4；P0-3；ADR-002、ADR-007；2026-11-28 macOS 签名试运行 |

## 背景

- 平台范围已定：
  - Windows x64（Win10 1809 及以上）
  - macOS Apple Silicon 与 Intel
  - Linux x64 与 arm64
  - **不做**：Win7、Windows arm64、Flatpak
- 2.x 现有的签名能力：
  - Windows：Certum SimplySign 云签名（`signing` 环境，通过 `IvanHanloth/super-simply-sign` action 调用）。
  - macOS：Developer ID 签名加 notarytool 公证（`apple_signing` 环境）。2026-11-28 试运行结果：签名通过，arm64 公证 Accepted。
- 2.x 的 FFmpeg 随 `ScottSloan/Python-Static` 运行时一起分发。3.x 不再使用 Python 运行时，FFmpeg 需要另找分发渠道。
- 维护者没有 Mac 实机（Plan 9.4 的验证策略）。

## 决策

### 1. 目标矩阵

| 平台 | 最低版本 | Rust target | CI runner | GUI 产物 | CLI 独立产物 |
|---|---|---|---|---|---|
| Windows x64 | Windows 10 1809 | `x86_64-pc-windows-msvc` | `windows-latest` | NSIS 安装包；**便携 zip**（附带 FFmpeg 和 CLI，ADR-002 第 6 节） | `.zip` |
| macOS arm64 | macOS 12（与 2.x 的 LSMinimumSystemVersion 一致） | `aarch64-apple-darwin` | `macos-latest` | `.dmg` | `.tar.gz` |
| macOS x86_64 | macOS 12 | `x86_64-apple-darwin` | `macos-15-intel` | `.dmg` | `.tar.gz` |
| Linux x64 | 带 WebKitGTK 4.1 的发行版（例如 Ubuntu 22.04+、Debian 12+、Fedora 较新版本；P0 定精确清单） | `x86_64-unknown-linux-gnu`（GUI）、`x86_64-unknown-linux-musl`（CLI） | 能覆盖目标发行版的最旧 Ubuntu runner（决定 glibc 基线，P0 定） | AppImage、deb、rpm | 静态 musl 的 `.tar.gz`，也适合以后做 Docker |
| Linux arm64 | 同上 | `aarch64-unknown-linux-gnu`、`aarch64-unknown-linux-musl` | GitHub 提供的 arm64 Ubuntu runner | AppImage、deb、rpm | `.tar.gz` |

- **GUI 安装包附带 CLI**，装一次就能同时得到 `bili23-gui` 和 `bili23`。
  - Windows：CLI 放在安装目录中，是否加入 PATH 由安装时的选项决定。
  - macOS：CLI 放在 `.app/Contents/MacOS/bili23`，首次运行时可以提示用户创建软链接。
  - Linux：deb/rpm 把两者都安装到 `/usr/bin`。
- 另外提供**独立的 CLI 压缩包**，给服务器和无图形环境的用户用。打包工具首选 `cargo-dist`（dist）；如果它和签名流程整合不顺，就改用自写的 xtask 打包。
- macOS 按架构分别出 dmg，不做通用二进制，避免随包的 FFmpeg 体积翻倍。
- Windows 只出 NSIS，不出 MSI。原因是 NSIS 支持安装钩子，可以实现 ADR-002 中"检测到 2.x"的提示。WebView2 用 bootstrapper 方式安装，Win10 上缺少运行时的机器会自动补装。

### 2. 签名与公证

| 平台 | 方案 | 要求 |
|---|---|---|
| Windows | 沿用 Certum SimplySign。通过 Tauri 的自定义签名命令（`bundle.windows.signCommand`，P5 验证）调用现有的签名 action 或工具 | 主程序、CLI、FFmpeg、安装包、卸载程序**全部签名** |
| macOS | 沿用 `apple_signing` 环境中的 Developer ID 证书和 API Key（已实测可用），由 tauri-action / Tauri bundler 完成签名和公证 | 所有 Mach-O 都开启 Hardened Runtime 并带时间戳，包括 FFmpeg 和 CLI。entitlements 按最小权限配置：3.x 没有 Python 和 libffi，**原则上不再需要** `allow-unsigned-executable-memory` 和 `disable-library-validation`，P5 实测确认 |
| macOS 公证流程 | **先提交、再轮询**：提交后记录 submission ID，在独立步骤中轮询结果，并设置足够长的超时 | 区分三种结果：超时（可以稍后重新查询）、被拒（拉取日志并列出问题项）、通过（装订票据 → `spctl` 校验 → 加 quarantine 属性模拟 Gatekeeper 首次打开） |
| Linux | 为产物生成 SHA-256 校验文件；GPG 签名可选 | — |

- 矩阵中的各平台任务都设置 `fail-fast: false`，互不牵连。
- 签名或公证失败时，仍然上传未签名或未公证的产物，供排查使用。这些产物不能进入 Release。

### 3. FFmpeg 分发【已定：来自 `ScottSloan/ffmpeg-build` 的 CI Release】

**原则**：程序本身和附加组件的整个构建过程都公开透明。FFmpeg 一律由 [ScottSloan/ffmpeg-build](https://github.com/ScottSloan/ffmpeg-build) 的 GitHub Actions 编译，发布到该仓库的 Release；3.x 打包时直接取用 Release 中的产物。

**3.x 发布流程中的接入方式**：
1. `next` 分支中的锁定文件 [`tools/ffmpeg.lock.toml`](../../tools/ffmpeg.lock.toml) 记录所用 ffmpeg-build Release 的 tag，以及每个目标平台产物和源码包的 SHA-256。当前锁定的是 `v9.0.1-1`（2026-11-30 发布）。
2. 发布工作流按锁定文件下载产物，**校验 SHA-256，不一致就构建失败**。
3. 把 `ffmpeg` 和 `ffprobe` 两个产物，都按 Tauri sidecar 的命名规则（`ffmpeg-<target-triple>[.exe]`、`ffprobe-<target-triple>[.exe]`）放进 `externalBin`，随 GUI 安装包、便携 zip 和 CLI 压缩包一起分发。
4. 签名由 3.x 的发布流程统一完成：macOS 上 Hardened Runtime 加公证，Windows 上用 Certum。ffmpeg-build 自身不负责签名。
5. 升级 FFmpeg 的步骤：ffmpeg-build 发布新 Release → 在 PR 中更新锁定文件 → CI 用新版本跑一遍媒体处理的集成测试（DV / HEVC / 封面附件 / 字幕 / 章节）。

**ffmpeg-build 的改造**【已完成·2026-11-30】：2026-11-28 盘点出的 6 项缺口已全部补齐（[ffmpeg-build#2](https://github.com/ScottSloan/ffmpeg-build/pull/2)，首个 Release 为 [v9.0.1-1](https://github.com/ScottSloan/ffmpeg-build/releases/tag/v9.0.1-1)）：

| 2026-11-28 的缺口 | 现状【事实】 |
|---|---|
| 没有 Release | 推送 `v*` tag 后，先构建草稿 Release，维护者检查后再手动发布。Release 中包含五个平台的归档、`SHA256SUMS`、各平台的 configure 参数、`buildinfo.json`（版本、源码 SHA-256、runner 镜像、编译器、git commit），以及 GPL 许可文本和三个源码包 |
| Linux 在本地编译 | Linux x64 和 arm64 都在 CI 中用 Alpine/musl 全静态构建（arm64 使用原生 runner） |
| 下载源码包时不校验 | FFmpeg 源码包同时校验 GPG 签名（固定签名者主密钥的指纹）和 SHA-256；LAME、zlib 校验 SHA-256，zlib 有备用下载地址。任一校验失败，构建即失败 |
| 没有 LICENSE | 整个仓库采用 GPL-2.0-or-later。**W13 已定**：产物整体为 GPL-2.0-or-later，五个平台上 `ffmpeg -L` 的输出都已核实 |
| 没有 ffprobe | 五个平台都提供 `ffmpeg` 和 `ffprobe`。为了让 ffprobe 能读取重封装后的文件，另外启用了 flac、eac3 解复用器 |
| verify 只检查封装器 | 静态检查：依赖库、架构、最低系统版本（macOS 12.0）、ELF 中没有 PT_INTERP 和 DT_NEEDED。运行期检查：在各平台原生 runner 上执行，Windows 用 windows-2025。功能冒烟：照搬 3.x 的 argv 跑 AVC+AAC→MP4、HEVC+FLAC→MKV 等场景 |

- **产物命名**：用 Rust target triple 命名，Windows 产物命名为 `x86_64-pc-windows-msvc`。它实际是用 mingw-w64 交叉编译的，只依赖系统 DLL，这样命名是为了和 3.x 的构建目标直接对应。Linux 产物是 `*-unknown-linux-musl`，GUI 和 CLI 共用。
- **tag 格式**：`v<FFmpeg 版本>-<构建序号>`。只改组件或构建方式时，递增构建序号。
- **构建不能逐字节复现**：锁定文件必须取自正式 tag 构建出的 Release 中的 `SHA256SUMS`，不能用试跑的值。
- **3.x 仍需完成的接入工作**（P3）：release.yml 按锁定文件下载并校验；把产物放进 Tauri sidecar、便携 zip 和 CLI 压缩包；让每个分发渠道都附上许可文本和源码获取方式；让 FFmpeg 产物比对进入 CI。

> 关于直播录制（3.0 之后）：按照 R3 的结论，如果由 Rust 负责拉流，只录 FLV / fMP4，现有组件就够用。如果以后要支持 HLS-TS，需要在组件需求清单中加入 `mpegts` 解复用器和 `aac_adtstoasc` 比特流过滤器。**不建议**开启 `hls` 解复用器和网络协议，拉流始终由 Rust 负责。

保留三种来源：BUNDLED（随包）/ SYSTEM（系统 PATH）/ CUSTOM（用户指定）。`ffprobe` 跟随 `ffmpeg` 的来源设置：选 CUSTOM 时，在同一目录下查找 `ffprobe`；找不到时，媒体信息检查功能降级为不可用并给出提示，不影响下载和合并。`bili23 doctor` 按组件需求清单检查当前使用的 FFmpeg（吸取 #476 的教训）。

### 4. 更新

- 【已定·2026-11-28】**不做自动更新**，不引入 Tauri updater，也就不需要额外的更新签名密钥。
- 只做**检查更新**，沿用 verhub 服务。【R4】不使用 Rust 版 verhub-sdk（它依赖 reqwest 0.12 和 chrono），直接调用 verhub 的 HTTP API：发现新版本时显示版本号和更新说明，并给出下载页链接，由用户自己下载安装。安装版、便携版和 CLI 都这样处理。CLI 提供 `bili23 doctor` 或 `bili23 version --check`。
- 检查更新可以在设置中关闭。

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| 支持 Windows arm64 / Flatpak | 已决定不做 |
| macOS 通用二进制 | 随包的 FFmpeg 和 CLI 体积会翻倍；按架构分包更省，而且 2.x 用户已经习惯分包 |
| 同时提供 MSI 和 NSIS | 两条安装路径都要测试；MSI 做不了安装时检测 2.x 的交互 |
| 继续使用 `--wait --timeout 30m` 同步等待公证 | 试运行已经证明 Apple 的处理时间可能超过 30 分钟，会造成误判 |

## 后果

- 发布流程要整体重写，但签名凭据可以直接复用。
- GitHub 的 macOS Intel runner 镜像在逐步退役。到那时改为在 arm64 runner 上交叉编译 `x86_64-apple-darwin`，Rust 和 Tauri 都支持这种方式。
- Linux arm64 的 GUI 依赖 WebKitGTK，构建较重，优先使用原生 arm64 runner，避免交叉编译。

## 验证方式

- P0：三个平台、五个 target 的空壳程序（Hello Tauri 加 CLI）都能构建出全部产物，并完成签名和公证。
- 每次发布前：
  - 运行产物清单脚本，核对文件名、架构、签名状态、公证状态、SHA-256；
  - macOS 在 runner 上模拟 Gatekeeper 首次打开；
  - 按 Plan 9.4 的清单人工抽查。

## P0 实测与回填【2026-11-29】

- 【已定·W9】Linux 构建 runner 使用 `ubuntu-22.04` / `ubuntu-22.04-arm`（glibc 2.35）。支持的发行版：Ubuntu 22.04+、Debian 12+、Fedora 39+、Linux Mint 21+、openSUSE Leap 15.6+（均提供 WebKitGTK 4.1）。空壳 GUI 实测需要的最高 glibc 符号版本为 `GLIBC_2.34`。
- 【事实】P0 的 `v3.0.0-alpha.0` 测试 tag 构建出全部 12 类空壳产物（运行 46218060729）：
  - Windows 安装包、主程序、CLI 均签名有效；
  - macOS 两种架构的 dmg 与 CLI 都签名、开启 Hardened Runtime，公证结果为 Accepted；dmg 已装订票据，模拟 Gatekeeper 首次打开的结果为 `accepted source=Notarized Developer ID`；
  - Linux CLI 为静态 musl 链接。
  - 公证采用"先提交、再轮询"。这次两种架构的轮询步骤都只用了约 30 秒，Release 全程约 12 分钟（含等待审批）。
- 【已定】Windows 主程序文件名用 `tauri.windows.conf.json` 的 `mainBinaryName` 设为 `Bili23 Downloader Next.exe`；Linux、macOS 仍为 `bili23-gui`。
- 【已定】Linux 的独立 CLI 包和 GUI 安装包附带的 CLI 都使用静态 musl 版本，因此不单独构建 gnu 版 CLI。独立 CLI 共 5 个 target。
- 【推迟到 P5】NSIS 卸载程序的签名需要通过 `bundle.windows.signCommand` 钩子实现，P0 只签了主程序、CLI 和安装包。
- 【P3】便携 zip 与安装包随附 FFmpeg。前置条件 E5 已于 2026-11-30 完成，锁定文件见 `tools/ffmpeg.lock.toml`。
- 签名 job 使用的 `signing` / `apple_signing` environment 设置了审批人，每次 `v3.*` tag 构建都要有人在 GitHub 上批准。

## 待定事项

- 无。Linux 最低发行版与 glibc 基线已在 P0 定下（见上一节）。

## P3 落地的细节【已定·P3，2026-11-30】

本节记录 P3 把随包 FFmpeg 接入发布流程时定下的细节，不改动上文的结论（第 3 节）。依据：P3 执行清单第 2、3 项与两次测试 tag（`v3.0.0-alpha.0`，验证后删除，未建 Release）。

| 项 | 落地 |
|---|---|
| 获取与校验 | `cargo xtask ffmpeg fetch [--target]` 按 `tools/ffmpeg.lock.toml` 下载并校验 SHA-256；`stage` 复制到打包目录（`--sidecar` 时按 `ffmpeg-<triple>[.exe]` 命名）；`notices` 生成 `COPYING.GPLv2`（按锁定的 SHA-256 校验）与 `THIRD-PARTY-NOTICES.txt`（版本、许可证、ffmpeg-build Release 与源码包） |
| 组件需求清单 | `docs/ffmpeg-components.md`，与 ffmpeg-build 的 `components.txt` 保持一致；`cargo xtask ffmpeg check` 与 `bili23 doctor`（P4）共用 `bili23_media::components` |
| Windows / macOS | 随 GUI 作为 Tauri sidecar（`externalBin`）；便携 zip 与 CLI 压缩包放在可执行文件同目录；Windows 用 Certum 签名，macOS 开 Hardened Runtime 并随 dmg / CLI 一起公证 |
| **Linux（偏离第 3 节第 3 条）** | deb / rpm / AppImage **不走 `externalBin`**，装到 `/usr/lib/bili23/{ffmpeg,ffprobe}`（`tauri.release-linux.conf.json` 的 `bundle.linux.*.files`），避免与发行版的 `ffmpeg` 包在 `/usr/bin` 冲突、顶替用户的系统 FFmpeg；`bili23-media::locate` 的 BUNDLED 依次查可执行文件同目录与 `<exe_dir>/../lib/bili23/` |
| 产物核对 | 未改写的文件（deb、rpm、CLI 压缩包、签名前的暂存目录）与锁定归档逐字节一致；被签名或打包工具改写过的文件（codesign、Authenticode、AppImage 的 linuxdeploy）改为在本机运行它与原件，要求 `-version` 的完整输出（版本号与 configure 参数）一致；`artifacts-manifest --require ffmpeg` 让任何一项不通过的产物清单失败 |
| 测试 tag 的发现 | ① linuxdeploy 默认 strip 包内 ELF，设 `NO_STRIP=true` 后仍用 patchelf 改写 → AppImage 改用上一行的"同一构建"核对；② arm64 的 FFmpeg 本身带链接器的临时签名，重新签名后体积可能变小，`codesign --remove-signature` 也不能还原原件 → 同上；③ Windows 安装包、便携版、CLI 的签名与核对一次通过，macOS x86_64 的签名与公证（含静态链接的 FFmpeg）通过 |
| 体积 | 每个产物增加约 18.8～20.5 MiB（未压缩），zip 后约 7.4 MiB |
| 运行时的来源 | 配置 `postprocess.ffmpeg_source`（`bundled` / `system` / `custom` + `ffmpeg_dir`）；环境变量 `BILI23_FFMPEG_DIR` 优先；随包缺失时退回系统 PATH（开发环境、从源码运行） |

## 文档核对注记（2026-12-01）

> 对照 P3 结束时的源码逐条核对后追加。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 上文"让 FFmpeg 产物比对进入 CI"已由 ADR-009 取代：产物比对只在发布前本机运行的 `cargo xtask pre-release` 中执行，只覆盖本机平台。
2. 打包没有使用 cargo-dist：`release.yml` 用 `cargo tauri build` 加手写的归档步骤与 xtask（`ffmpeg stage/notices/verify`、`artifacts-manifest`）。
3. `bili23 doctor` 不能直接调用 `bili23_media::components`：CLI 只能依赖 app 与 domain（ADR-004 D4），组件核对要由 app 提供用例（P4-08）。

## 文档核对注记（2026-12-01，P4 之后）

> 对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对后追加（U 轨道前的文档整理）。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 上一节第 3 条已在 P4 解决：`bili23 doctor` 的组件核对经 app 的 `system.doctor` 用例调用 `bili23_media::components`（`crates/app/src/system_ops.rs`），诊断项代码 `ffmpeg_components`（ADR-006"P4 落地的细节"）。
