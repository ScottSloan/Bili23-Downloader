# ADR-005 平台、产物与签名矩阵

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（2026-11-29，P0 结束后由维护者评审通过，含签名流程与"P0 实测与回填"一节） |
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
1. `next` 分支中有一个锁定文件（例如 `tools/ffmpeg.lock.toml`），记录使用的 ffmpeg-build Release tag，以及每个目标平台产物的 SHA-256。
2. 发布工作流按锁定文件下载产物，**校验 SHA-256，不一致就构建失败**。
3. 把 `ffmpeg` 和 `ffprobe` 两个产物，都按 Tauri sidecar 的命名规则（`ffmpeg-<target-triple>[.exe]`、`ffprobe-<target-triple>[.exe]`）放进 `externalBin`，随 GUI 安装包、便携 zip 和 CLI 压缩包一起分发。
4. 签名由 3.x 的发布流程统一完成：macOS 上 Hardened Runtime 加公证，Windows 上用 Certum。ffmpeg-build 自身不负责签名。
5. 升级 FFmpeg 的步骤：ffmpeg-build 发布新 Release → 在 PR 中更新锁定文件 → CI 用新版本跑一遍媒体处理的集成测试（DV / HEVC / 封面附件 / 字幕 / 章节）。

**ffmpeg-build 目前还缺的部分**（2026-11-28 查看仓库所得【事实】，属于该仓库的待办，3.x P0 / P3 之前需要补齐）：

| 现状 | 需要补齐 | 原因 |
|---|---|---|
| 只有手动触发的构建，产物以 Actions artifact 形式上传（默认保留 90 天）；**还没有任何 Release** | 打 tag 时发布 Release，附上各平台产物、`SHA256SUMS` 和构建参数 | 3.x 的发布流程要能按 tag 拿到长期有效的产物 |
| Windows（mingw-w64 交叉编译）和 macOS 双架构已在 CI 中构建；**Linux amd64 / arm64 仍是本地编译**（README 注明） | Linux x64 / arm64 也放进 CI：在 arm64 runner 上原生构建，或在 Alpine 容器中做 musl 全静态构建 | 满足"构建过程公开透明"；3.x 需要五个目标平台齐全 |
| 下载 `ffmpeg-9.0.1.tar.xz` 时没有校验 | 校验官方源码包的 SHA-256 或 GPG 签名 | 防范供应链篡改 |
| 仓库没有 LICENSE 文件；产物启用了 `--enable-gpl`（R4 推断整体许可证为 GPL-2.0-or-later，需要维护者确认） | Release 中附带 GPL 许可文本、FFmpeg 与 LAME 源码包的链接及校验值、完整的 configure 参数。**3.x 的每一个分发渠道**（安装包、便携版、CLI 压缩包）都必须能拿到完整的对应源码（R4 第 3.3 节） | 履行 GPL 的源码提供义务 |
| 只生成 `ffmpeg`（`--disable-programs` + `--enable-ffmpeg`），**没有 ffprobe** | 【已定·2026-11-28】在各平台构建中加上 `--enable-ffprobe`，Release 同时提供 `ffprobe`；verify 步骤检查 `ffprobe -version` 能正常运行，并能输出 JSON（`-print_format json`） | 3.0 媒体库 L2 的"媒体信息检查"（承接 PR #492 的需求）用 ffprobe 实现；3.x 的产物比对测试（ADR-001）也直接使用同一份 ffprobe |
| verify 步骤只检查 2.x 依赖的封装器 | 维护一份 3.x 的"FFmpeg 组件需求清单"（放在 `next` 分支的 `docs/` 下），verify 步骤按它逐项检查 | 3.x 新增需求时（例如以后直播录制可能需要 HLS 解复用器），不会因为漏开组件而在运行时才报错 |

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
- 【推迟到 P3 前】便携 zip 与安装包随附 FFmpeg，要等 ffmpeg-build 发布 Release（STATUS E5）。
- 签名 job 使用的 `signing` / `apple_signing` environment 设置了审批人，每次 `v3.*` tag 构建都要有人在 GitHub 上批准。

## 待定事项

- 无。Linux 最低发行版与 glibc 基线已在 P0 定下（见上一节）。
