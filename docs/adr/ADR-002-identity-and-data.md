# ADR-002 应用标识、数据目录，以及不继承 2.x 数据

| 项 | 内容 |
|---|---|
| 状态 | **已接受**（含 Windows 便携版，2026-11-28） |
| 日期 | 2026-11-28 |
| 关联 | Plan 9.4；P0-1、P1-15、P1-16；ADR-005 |

## 背景

- 3.x 彻底换了技术架构，配置、task.db、下载记录和凭据都无法迁移【已定】。
- 1.x 和 2.x 在 Windows、macOS 上本来就共用 `Bili23 Downloader` 这个数据目录。在 Windows 上，两者连安装 AppId、安装目录、`Bili23.exe` 和命名 Mutex 也完全相同（R6）。
- 2.x 已经占用了以下名字：
  - Windows：安装 AppId `{B096F0C1-…}`，安装目录 `{autopf}\Bili23 Downloader`
  - macOS：Bundle ID `com.scottsloan.bili23`，应用包 `Bili23-Downloader.app`（带连字符，R6）
  - Linux：包名 `bili23-downloader`
  - 凭据：Linux / macOS 密钥库的服务名为 `Bili23 Downloader`（Linux 上使用的属性名是 `application`、`name`）。Windows 用 DPAPI 加密后存进配置文件，**不进入**凭据管理器（R6 已在本机核实）
- 3.x 必须能和 1.x、2.x **同时安装、互不干扰**。
- 应用标识会被写进数据目录、凭据和系统注册信息里，**一旦发布就不能再改**，改了就要做迁移。

## 决策

### 1. 标识

| 项 | 取值 |
|---|---|
| 应用标识（Tauri identifier / Bundle ID） | `com.scottsloan.bili23.next`，**永久不变** |
| 程序界面内显示的名称（窗口标题、关于页、macOS 菜单栏的 CFBundleName） | **Bili23 Downloader**（关于页附带 3.x 版本号） |
| 程序界面以外的名称（安装目录、快捷方式、卸载项、`.app` 文件名、Dock / 启动台（CFBundleDisplayName）、Linux 启动器 `Name=`） | **Bili23 Downloader Next** |
| Windows | 新的安装 GUID / UpgradeCode；安装目录 `{autopf}\Bili23 Downloader Next`；可执行文件 `Bili23 Downloader Next.exe` |
| macOS | `Bili23 Downloader Next.app` |
| Linux | 包名 `bili23`；GUI 可执行文件 `bili23-gui`；CLI 可执行文件 `bili23`；desktop 文件、WM_CLASS、图标、metainfo 都用 `com.scottsloan.bili23.next` |
| 凭据服务名（Windows 凭据管理器 / Secret Service / 钥匙串） | `com.scottsloan.bili23.next` |
| 单实例 | `tauri-plugin-single-instance`，按应用标识区分 |

> Tauri 默认用同一个名字同时作为界面显示名、安装目录名和可执行文件名。所以界面名和系统层的名字必须在配置中分开设置：用 `productName` 加 `mainBinaryName`，必要时覆盖 NSIS 模板。可执行文件名在各平台不同（Windows 为 `Bili23 Downloader Next.exe`，Linux 为 `bili23-gui`），用 Tauri 的平台专属配置文件（如 `tauri.windows.conf.json`、`tauri.linux.conf.json`）分别覆盖。具体的配置项在 P5 阶段验证（ADR-005）。

### 2. 数据目录（CLI 与 GUI 共用同一套规则）

| 用途 | Windows | macOS | Linux |
|---|---|---|---|
| 配置 | `%APPDATA%\com.scottsloan.bili23.next\` | `~/Library/Application Support/com.scottsloan.bili23.next/` | `$XDG_CONFIG_HOME/com.scottsloan.bili23.next/` |
| 数据（任务库、媒体库、锁） | `%APPDATA%\com.scottsloan.bili23.next\` | 同上 | `$XDG_DATA_HOME/com.scottsloan.bili23.next/` |
| 缓存（`cache.db`、封面缩略图等） | `%LOCALAPPDATA%\com.scottsloan.bili23.next\` | `~/Library/Caches/com.scottsloan.bili23.next/` | `$XDG_CACHE_HOME/com.scottsloan.bili23.next/` |
| 日志 | `%LOCALAPPDATA%\com.scottsloan.bili23.next\logs\` | `~/Library/Logs/com.scottsloan.bili23.next/` | `$XDG_DATA_HOME/com.scottsloan.bili23.next/logs/` |

- 路径只在 `bili23-platform` 中计算，这是**唯一的实现**。【R4】`directories` crate 的仓库已归档，所以只用 `dirs` 取得系统基础目录，上表中的拼接规则由我们自己实现。GUI 不直接使用 Tauri 的 path API 存放 core 数据，否则 CLI 和 GUI 算出的路径可能不一致。
- 上表中的路径都是**根目录**。测试会断言这些根目录与 Tauri path API（`app_config_dir` / `app_data_dir` / `app_cache_dir` / `app_log_dir`）在三个平台上的结果一致。
- 注意 Windows 上缓存根目录和日志目录都在 `%LOCALAPPDATA%\<id>\` 下，日志是缓存根目录下的 `logs\` 子目录。所以"清理缓存"只能删除 core 自己创建的缓存文件（`cache.db`、`thumbnails\` 等），**不能清空整个缓存根目录**。另外，Tauri 在 Windows 上默认把 WebView2 的用户数据放在 `%LOCALAPPDATA%\<id>\EBWebView`，同样位于缓存根目录下，清理缓存时也不能删除它。实际位置在 P5 实测确认，必要时通过配置把它移到单独的子目录（R6）。
- 支持 `--data-dir` 参数或环境变量 `BILI23_DATA_DIR` 覆盖数据目录，供 CLI、测试和以后的 Docker 使用。

### 3. 不继承 2.x 数据

- 3.x **不读取、不修改、不删除** 1.x 和 2.x 的任何数据目录、凭据条目和注册表项。
- 首次启动时显示一次说明，写明三点：
  1. 3.x 不沿用 2.x 的设置、下载记录和登录状态，需要重新登录；
  2. 2.x 的数据都原样保留，不会被删除；
  3. 两个版本可以同时安装。
- 发布说明里写同样的内容。
- **接管已有文件**【已定·纳入 3.0】：只读扫描用户指定的目录，从 2.x 生成的 NFO/JSON 中识别出 bvid 等信息，再把文件登记进 3.x 的媒体库。这个功能**不读取 2.x 的数据库**。

### 4. 检测到 2.x 时提示卸载

只提示，不强制；无论用户怎么选，都保留 2.x 的数据。

| 平台 | 时机 | 检测依据 | 用户可以做什么 |
|---|---|---|---|
| Windows | 安装过程中（NSIS 安装钩子，需要 `SetRegView 64`） | 依次查找卸载项 `{B096F0C1-D105-4EF9-86E1-5E87DA884EA4}_is1`：`HKLM` 64 位视图 → `HKLM\WOW6432Node` → `HKCU`。读取 `DisplayVersion` 来区分 1.x 和 2.x；卸载程序取 `UninstallString`，2.x 是以管理员身份安装的，所以调用时会弹出 UAC | 调用 2.x 自带的卸载程序，或者跳过 |
| macOS | 首次启动时 | 通过 Bundle ID `com.scottsloan.bili23` 找到 2.x 应用 | 用户确认后把 2.x 移到废纸篓，或者跳过 |
| Linux | 首次启动时 | 已安装 `bili23-downloader` 包，或存在 `/opt/Bili23-Downloader`（2.x）、`/opt/bili23-downloader`（1.x） | 复制卸载命令（apt / dnf），或者跳过 |

每个检测都有"不再提示"选项。提示文案写成"检测到旧版 Bili23 Downloader（版本 x.y）"，1.x 和 2.x 都适用。已知检测不到的情况：便携版、从源码运行、AppImage 的用户都没有安装记录，因为只是提示，可以接受。

### 5. 3.x 自身的持久化纪律

为了不重蹈"无法迁移"的覆辙：

- 配置、任务库、媒体库都带 schema 版本号，升级时只向前迁移，迁移前自动备份。
- 从 3.0 开始，3.x 内部的格式升级必须**保证可以迁移**。

### 6. Windows 便携版【已定：继续提供】

- **产物**：`Bili23-Downloader-Next_<版本>_windows_x64_portable.zip`。解压即可使用，压缩包内附带 `ffmpeg.exe` 和 CLI（ADR-005）。
- **便携模式的判定**：exe 所在目录有 `portable` 标记文件时进入便携模式。压缩包里默认带着这个文件；安装版没有。
- **便携模式下的数据位置**：
  - 配置、数据、缓存、日志都放在 exe 同目录的 `data\` 下，子目录结构与第 2 节一致；
  - **不写注册表，不写** `%APPDATA%` / `%LOCALAPPDATA%`；
  - 不注册任何文件关联或协议。
- **凭据**：不写入 Windows 凭据管理器，改为用 DPAPI 加密后存进 `data\` 中的文件。
  - DPAPI 与当前 Windows 用户绑定，把便携目录复制到别的电脑或别的用户下时，登录信息会失效，需要重新登录。这和 2.22 的安全取舍一致。
  - 首次登录时提示用户这一点。
- **单实例**：仍按应用标识区分，所以便携版和安装版不能同时运行。启动时如果检测到另一个实例，会提示对方是哪种版本、位于哪个目录。
- **检测 2.x**：便携版**不提示卸载 2.x**。便携用户本就是有意不安装，提示卸载会显得多余。
- **更新**：便携版只提示有新版本并给出下载链接，不做自动替换。
- `--data-dir` 和 `BILI23_DATA_DIR` 的优先级高于便携模式的判定，方便测试。

## 考虑过的替代方案

| 方案 | 不采用的原因 |
|---|---|
| 显示名改成"Bili23 Downloader Next" | 你的决定是界面内保持品牌名，Next 只作代号 |
| 系统层名字统一加"3"后缀 | 你选择统一用"Next"后缀 |
| 3.x 安装时直接替换 2.x | 违背"并存、可回滚"的原则 |
| 应用标识不带代号（如 `com.scottsloan.bili23.v3`） | 已确定使用 `.next`；这个标识只出现在系统层的路径和标识里，用户基本看不到 |

## 后果

- 用户需要重新登录，需要重新配置设置。下载记录从零开始，部分可以通过"接管已有文件"补回来。
- 2.x 和 3.x 同时安装时，两者的数据各自独立，回滚只需要重新使用 2.x。
- Linux 上 `bili23` 这个包名比较短，将来可能和发行版仓库里的同名包冲突。目前所有产物都是自行分发，影响不大。

## 验证方式（P5 验收）

- "检测到已安装的 2.22"这条路径只能在干净的虚拟机或 CI runner 上验证。开发机上的 2.x 不是用安装包装的，所以没有卸载项（R6）。

- 三个平台上，在已安装 2.22 的机器上安装 3.x，再分别卸载其中一个：另一个应用的程序文件、数据、凭据、快捷方式都不受影响。
- 本 ADR 第 1、2 节的表格逐项实测，结果写进发布清单。

## 待定事项

无。原有的两项均已定：继续提供 Windows 便携版；接管已有文件纳入 3.0（规则见设计草案 03 第 9 节）。

## 文档核对注记（2026-12-01）

> 对照 P3 结束时的源码逐条核对后追加。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 界面显示名：P0 的空壳 GUI 在 `apps/gui/src-tauri/tauri.conf.json` 中把 `productName` 与窗口标题都设为"Bili23 Downloader Next"，与第 1 节"界面内显示名为 Bili23 Downloader"不符；Linux 的包名、desktop 文件名与 WM_CLASS 也还没有配置覆盖。P5 处理（P5-21）。
2. `--data-dir` / `BILI23_DATA_DIR` 与便携模式：实现为同一根目录下的 `config/`、`data/`、`cache/`、`logs/` 四个子目录（`crates/platform/src/paths.rs`），即覆盖的是全部四个根目录，而不只是数据目录。
3. 缓存：`cache.db` 与 `thumbnails\` 还不存在；封面缓存在缓存根目录的 `covers/`（`crates/app/src/cover_cache.rs`）。P5 做"清理缓存"时以实际目录为准（P5-09）。

## 文档核对注记（2026-12-01，P4 之后）

> 对照 P4（#562）与 CLI 易用性补丁（#564）之后的源码核对后追加（U 轨道前的文档整理）。本节不改动上文已接受的结论，只记录实现与原文的出入、已被后来的决定取代的说法；以本节与对应源码为准。条目编号见 [推迟事项总表](../deferred-items.md)。

1. 第 1 节"测试会断言这些根目录与 Tauri path API 在三个平台上的结果一致"：还没有这样的测试，GUI 目前是不依赖任何内部 crate 的空壳。P5 实现（P5-02）。
2. "验证方式"中"在干净的虚拟机或 CI runner 上验证"：ADR-009 之后 CI 不再运行测试，只剩本机虚拟机一条路径（P5-10）；没有 macOS / Linux 实机时怎么验证，见 STATUS 第 3 节 W23。（本条原以注记形式插在"验证方式"之后，按 ADR README 的规定移到文末。）

## 落地的细节（2026-12-23，P5）

1. 单实例（第 1、6 节）：用 `tauri-plugin-single-instance`，按应用标识区分。再次启动时把已有窗口带到前面，新进程直接退出；第 6 节"提示对方是哪种版本、位于哪个目录"没有做，因为已有窗口就在眼前。Windows 上实测过；macOS、Linux 没有实机。
2. `--self-check` 启动自检使用临时数据目录，并且不启用单实例，不受已打开的程序影响。
