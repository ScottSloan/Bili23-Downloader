# P0 执行清单（基线与准备）

> 状态：**已完成（2026-11-29）**。2026-11-28 确认，Q4、Q6 按你的回复修改，其余按建议执行。执行结果见 [P0-report.md](P0-report.md)。
> 依据：STATUS.md 第 6 节草案；Plan 8.1 P0 行；ADR-000/001/004/005/007；R4 §3.5；R5 §7。
> 编写日期：2026-11-28。

## 0. 现状核实【事实】

| 项 | 结果 |
|---|---|
| 本地 `D:\Projects\Rust\Bili23-Downloader-Next` | 不是 git 仓库；只有 `CLAUDE.md`、`STATUS.md`、`docs/`、`_scratch/` |
| 2.x 仓库 | `origin = ScottSloan/Bili23-Downloader`；当前在 `refactor/quality-baseline` @ `492b87eb`；工作区干净；还没有 `v2.22.0` tag |
| 2.x 工作流 | `publish.yml`：`push tags v*` + `workflow_dispatch`；`quality.yml`：push `main`/`dev` + `pull_request`；`issue-title-check.yml`：issues 事件 |
| 签名环境 | `signing`、`apple_signing` 两个 environment **都要求审批人**（ScottSloan、IvanHanloth），没有分支限制 → `next` 上的工作流可以用，但每次运行都要有人在 GitHub 上点批准 |
| 本机工具 | rustc/cargo 1.98.1（stable-msvc）、Python 3.13、Node 24、gh（已登录 ScottSloan，含 `workflow` 权限）；**未安装** cargo-deny、cargo-nextest、tauri-cli、uv、pnpm |
| 2.x 许可证 | `LICENSE` 为 GPL v3 全文；`pyproject.toml` 写 `license = "GPL-3.0"` |
| ADR 状态 | 000/001/002/007 已接受；005 部分接受；**003、004、006 为提议**（P0 验收要求 ADR-000～007 评审通过） |

## 1. 需要你先拍板的事项

| # | 事项 | 我的建议 | 影响哪一项 |
|---|---|---|---|
| Q1 | **W9** Linux 最低发行版与 glibc 基线 | 构建 runner 用 `ubuntu-22.04` / `ubuntu-22.04-arm`（glibc 2.35）。支持清单：Ubuntu 22.04+、Debian 12+、Fedora 39+、Linux Mint 21+、openSUSE Leap 15.6+（均提供 WebKitGTK 4.1） | 第 3、4 项 |
| Q2 | 3.x 代码的 SPDX 许可证 | `GPL-3.0-only`（与 2.x 的 `GPL-3.0` 一致）；如果你想要 `-or-later` 也行 | `Cargo.toml`、`LICENSE`、deny.toml |
| Q3 | P0 就把空壳 GUI（Tauri 2）放进 `apps/gui/` 并纳入 workspace | 是。ADR-005 要求 P0 就验证"空壳 GUI + CLI 全产物签名公证"；放进 workspace 可尽早暴露 WebKitGTK、MPL 例外等问题。空壳只用一个静态 HTML，不引入 React/Vite（P5 再上） | 第 3、4 项 |
| Q4 | 接口录制由谁跑 | 【已定】未登录部分由我在本机录制公开内容。需要登录的部分由你提供**两个测试账号**：一个有大会员、一个没有，用于对比测试。用到时我会提前告诉你。凭据只存本机系统凭据库，供后续开发长期使用，不进仓库、不进 CI（见第 5 项的“测试账号凭据”） | 第 5 项 |
| Q5 | 性能基线在本机跑 2.22 | 2.22 运行时会读写你本机的 2.x 数据目录（`%APPDATA%` 下的配置与 task.db）。建议：测前整目录备份、测后原样恢复（脚本自动做）。另外"1600 任务连续 2 小时"和"下载吞吐"需要登录账号和真实下载，建议由你运行我写好的脚本；时间不够就推迟到 P3 开始前（它们是 P3 的验收对照） | 第 7 项 |
| Q6 | **W1** 团队投入、3.0 目标时间、UI 由谁设计 | 【已定】团队两人：你（ScottSloan）负责后端验收，Collaborator IvanHanloth 负责前端 UI 验收；UI 由 Claude 主导设计，细则在 GUI 阶段补充；3.0 不设硬性目标时间，不紧急。报告中据此校准工期 | 第 9 项（P0 验收项） |
| Q7 | ADR-003、004、006 及 ADR-005 的提议部分 | P0 期间请你评审；我会把 P0 定下来的细节（lint 清单、glibc 基线等）回填进 ADR-004/005，然后由你决定是否改为"已接受" | 第 9 项（P0 验收项） |
| Q8 | 对外操作的授权方式 | 每次推送、建 PR、合并、打 tag、改仓库设置之前单独问你（默认）；或者你确认清单时一并授权 X1～X6 | 全部 |

## 2. 对外操作一览（每项执行前都需你同意）

| 编号 | 操作 | 发生在第几项 |
|---|---|---|
| X1 | 推送 orphan 分支 `next`（首个提交只有文档） | 1 |
| X2 | 推送 `feat/next-p0-skeleton`，创建 PR → `next`，CI 全绿后合并 | 2、3 |
| X3 | 给 `next` 设置分支保护（必须 PR、必须通过 CI 检查） | 3 之后 |
| X4 | 推送测试 tag `v3.0.0-alpha.0` → 观察 → 删除远端和本地 tag；期间签名 job 需要你在 GitHub 上批准 environment | 4 |
| X5 | 推送 `feat/next-p0-golden`（黄金样例、性能基线、CONTRIBUTING、阶段报告），创建 PR 并合并 | 5～9 |
| X6（可选） | 建 issue 标签 `next`、`v2`，里程碑 `3.0`、`3.1`（ADR-007 第 5 条）。issue 模板在 `main` 上，属于 2.x 仓库内容，**P0 不改**，留到 3.0 切换默认分支时一起做 | 任意 |

---

## 3. 逐项清单

### 第 1 项　建立 orphan 分支 `next` 并入文档

| 项 | 内容 |
|---|---|
| 仓库 / 分支 | 本地 `D:\Projects\Rust\Bili23-Downloader-Next`（新 `git init`，不碰 2.x 本地仓库）→ 远端 `ScottSloan/Bili23-Downloader` 的 `next` |
| 改动文件 | 新增 `.gitignore`（`_scratch/`、`target/`、`.cache/`、`node_modules/`、`__pycache__/`、`.venv/`）、`.gitattributes`（文本 LF、`*.ps1`/`*.bat` CRLF）、`.editorconfig`、`README.md`（简短说明：3.x 开发中、不可用、正式版请用 2.x）、`LICENSE`（从 2.x 复制 GPL v3 全文，读 2.x 不写）；并入现有 `CLAUDE.md`、`STATUS.md`、`docs/` |
| 命令 | `git init -b next` → `git remote add origin https://github.com/ScottSloan/Bili23-Downloader.git` → `git add` → `git status` 人工确认无 `_scratch/` → `git commit -m "📝 docs: 初始化 next 分支，并入 3.x 规划文档"` →（X1）`git push -u origin next` |
| 对外推送 | **是（X1）** |
| 验收 | `git ls-remote origin next` 有结果；`git log origin/next` 只有 1 个根提交、无父提交（与 2.x 历史无关）；`git ls-tree -r origin/next` 中没有 `_scratch/`；推送后 `gh run list --branch next` 无任何 2.x 工作流运行 |
| 风险 | 误提交 `_scratch/` 或敏感内容 → 提交前 `git status` 与 `git ls-files` 人工过目；全文 grep `SESSDATA|bili_jct|DedeUserID` 无命中 |
| 回滚 | 推送前：删 `.git` 重来。推送后：`git push origin --delete next`（分支独立，不影响 2.x） |

### 第 2 项　Cargo workspace 骨架

在分支 `feat/next-p0-skeleton` 上进行。

| 项 | 内容 |
|---|---|
| 改动文件 | `Cargo.toml`（workspace：`resolver = "3"`、`[workspace.package]` 版本 `3.0.0-alpha.0` / edition 2024 / `rust-version` / license / repository、`[workspace.dependencies]`、`[workspace.lints]`、profile）；`rust-toolchain.toml`（固定 `1.98.1`，components rustfmt、clippy）；`rustfmt.toml`；`crates/{domain,naming,store,platform,media}/`（每个只有 `Cargo.toml` + 带 crate 文档注释的 `lib.rs`，**不写业务代码**）；`xtask/`；`.cargo/config.toml`（`xtask` alias） |
| 空壳（依 Q3） | `apps/cli/`：`bili23-cli`，可执行文件 `bili23`，只实现 `bili23 --version`（不引入 clap，P4 再加）；`apps/gui/src-tauri/`：`bili23-gui`，Tauri 2 空窗口，identifier `com.scottsloan.bili23.next`，productName `Bili23 Downloader Next`；`apps/gui/shell-web/index.html` 静态页。两者都不依赖任何内部 crate |
| lints【提议】 | rust：`unsafe_code = "deny"`（不用 forbid，以便 platform 中逐处豁免并写注释）、`missing_docs = "warn"`；clippy：`pedantic` 整组 warn，放行 `module_name_repetitions`、`must_use_candidate`、`missing_errors_doc`、`missing_panics_doc`（后两项 P1 末复审）；CI 用 `-D warnings` 使之成为错误。最终清单回填 ADR-004 |
| MSRV【提议】 | `rust-version = "1.98"`，与固定工具链一致；升级工具链走单独 PR |
| `xtask check-deps` | 读 `cargo metadata`（用 `cargo_metadata` crate），规则写在 `xtask/deps-rules.toml`，实现 ADR-004 的 D1～D6：D1/D2 白名单、D3 禁用前端类 crate、D4 apps 只能依赖 app/domain、D5 适配器之间无环、D6 扫描非 platform crate 中的 `cfg(target_os` 并支持豁免登记。还没建的 crate（api、download、app…）规则先写好，届时自动生效 |
| `xtask check-compliance` | 实现 R5 §7：扫描范围、A1～G2 规则、deny/warn 两级、`fixtures/**` 单独规则集（A1、A2、F）、行内 `compliance-allow(<编号>)` + `xtask/compliance-allowlist.toml` 集中登记、拒绝"未登记的行内豁免"与"陈旧登记"。**A2** 只放框架和空的摘要表：摘要需要由你在本地对已知公开 App/TV appkey 计算后填入（我不收集这些值，ADR-000 R5）。规则自测用例用字符串拼接生成，避免测试文件本身命中 |
| 命令（本地） | `cargo install --locked cargo-deny cargo-nextest`（本机安装开发工具）；`cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo nextest run --workspace`；`cargo doc --workspace --no-deps`（`RUSTDOCFLAGS=-D warnings`）；`cargo xtask check-deps`；`cargo xtask check-compliance`；`cargo deny check` |
| 对外推送 | 否（推送归入第 3 项的 X2） |
| 验收 | 上述命令在本机 Windows 全部通过；**反向验证**：临时让 `bili23-domain` 依赖 tokio、在 naming 里写 `cfg(target_os = "windows")`、在某 crate 写入一条 deny 级关键字，分别确认 `check-deps` / `check-compliance` 失败且报错指明规则编号，然后撤销（xtask 的单元测试同时覆盖这些场景） |
| 风险 | Tauri 依赖图引入的 MPL / advisory 与 R4 初稿不一致 → 按实际命中逐条加例外，每条写理由和复审日期；pedantic 过严 → 允许在 P1 调整清单 |
| 回滚 | 本地分支，直接丢弃即可 |

`deny.toml`【提议】：全局 allow 取 R4 §3.5 的 13 项；`exceptions` 只为依赖图中**实际出现**的 MPL-2.0 crate 设置；本项目 crate 全部 `publish = false` 并用 `[licenses.private] ignore = true`；`[graph] targets` 限定 R4 列出的 7 个 target（R4 标注"未核实"，P0 实测确认）；`bans.deny = openssl / openssl-sys / native-tls`；`multiple-versions = "warn"`；`advisories.ignore` 只收录实际命中的条目，每条写理由与复审日期（cargo-deny 对未命中的 ignore 会告警，所以不预先照抄 R4 的整份清单）。

### 第 3 项　三平台 CI

| 项 | 内容 |
|---|---|
| 改动文件 | `.github/workflows/ci.yml`、`.github/workflows/release.yml`、`xtask` 中的产物清单子命令 `cargo xtask artifacts-manifest` |
| `ci.yml` 触发 | `push: branches: [next]`；`pull_request: branches: [next]`。**没有** `schedule`、**没有** `workflow_dispatch` |
| `ci.yml` 任务 | `lint`（ubuntu-22.04）：fmt、check-deps、check-compliance、cargo-deny；`test` 矩阵（windows-latest / macos-latest / ubuntu-22.04，`fail-fast: false`）：clippy、nextest、doc；Linux 安装 `libwebkit2gtk-4.1-dev` 等 Tauri 依赖；`concurrency` 取消同分支旧运行；`permissions: contents: read`；缓存用 `Swatinem/rust-cache` |
| `release.yml` 触发 | `push: tags: ['v3.*']` |
| `release.yml` 任务 | GUI 空壳 5 个 target（win x64 NSIS + 便携 zip；macOS arm64/x64 dmg；Linux x64/arm64 AppImage+deb+rpm）；CLI 7 个 target（win zip；macOS 2 个 tar.gz；Linux gnu/musl × x64/arm64，Linux 的独立 CLI 包用 musl）；**签名**：Windows 用 `signing` environment + `IvanHanloth/super-simply-sign`（主程序、CLI、安装包、卸载程序）；macOS 用 `apple_signing`，Hardened Runtime + 时间戳，**公证先提交、记录 submission ID、在独立步骤中轮询**并区分超时/被拒/通过，通过后 staple → `spctl` → 加 quarantine 模拟首次打开；Linux 生成 SHA-256；最后汇总 `SHA256SUMS` 与产物清单（文件名、架构、签名状态、公证状态、SHA-256）。只上传 Actions artifact（保留 7 天），**不创建 GitHub Release** |
| 便携 zip | ADR-005 要求附带 FFmpeg；ffmpeg-build 还没有 Release（E5），P0 的便携 zip **不含 FFmpeg**，记入推迟事项（P3 前补） |
| Action 版本 | `actions/*` 用主版本 tag（与 2.x 一致）；第三方 action（super-simply-sign、taiki-e/install-action、rust-cache 等）**按提交 SHA 固定** |
| 命令 | （X2）`git push -u origin feat/next-p0-skeleton` → `gh pr create --base next` → 等 CI → `gh pr merge --squash` |
| 对外推送 | **是（X2，合并后再做 X3）** |
| 验收 | PR 上 `lint` + 3 个 `test` 全绿；`gh run list --branch feat/next-p0-skeleton` 中只有 3.x 的 `CI`，没有 2.x 的 `quality`；合并后 `next` 上 push 触发的 CI 也全绿。`release.yml` 的验收放在第 4 项 |
| 风险 | macOS/Linux 首次构建失败（WebKitGTK、musl 交叉、AppImage 依赖）→ 在 PR 内迭代；签名 job 等待审批会让 run 挂起 → 只在 tag 时触发，不影响日常 CI |
| 回滚 | 关闭 PR；已合并则 revert PR |

X3：合并后用 `gh api -X PUT repos/ScottSloan/Bili23-Downloader/branches/next/protection` 设置"必须 PR + 必须通过 `lint`、`test (windows/macos/ubuntu)`"，不要求审批人数（你一人维护时不至于卡死自己）。回滚：`gh api -X DELETE …/protection`。

### 第 4 项　`v3.0.0-alpha.0` 测试 tag 实测

| 项 | 内容 |
|---|---|
| 命令 | （X4）在 `next` 最新提交上 `git tag -a v3.0.0-alpha.0 -m "🔖 测试 tag：验证不触发 2.x publish.yml，测完删除"` → `git push origin v3.0.0-alpha.0` → `gh run list --json workflowName,headBranch,event,status` 观察 → 你在 GitHub 上批准 `signing`、`apple_signing` → 等 `release.yml` 完成 → 下载 artifact 检查清单 → `git push origin --delete v3.0.0-alpha.0` + `git tag -d v3.0.0-alpha.0` |
| 对外推送 | **是（X4）**。tag 存在期间仓库的 tag 列表里可见（不会生成 Release） |
| 验收 | ① 该 tag 只触发了 `release.yml`，**没有** `publish.yml` 的运行（截取 `gh run list` 输出写进报告）；② 12 类产物齐全；Windows 产物签名有效（`signtool verify /pa`）；macOS 公证 Accepted、staple 成功、`spctl -a -vv` 通过；`SHA256SUMS` 与产物一致；③ tag 已从远端和本地删除（`git ls-remote --tags origin v3*` 无结果） |
| 风险 | 公证耗时超过预期 → 轮询步骤超时后可稍后重查 submission ID，不判失败；签名失败 → 未签名产物仍上传供排查；Certum 云签名次数/配额消耗（每个文件一次） |
| 回滚 | 删除 tag 即可；若签名部分未通过，你可选择：在 P0 内修复后用 `v3.0.0-alpha.1` 重测（同样测完删除），或把签名验证推迟到 P5 并记入第 4 节 |

### 第 5 项　黄金样例导出工具 `tools/golden-export/`

在分支 `feat/next-p0-golden` 上进行。

| 项 | 内容 |
|---|---|
| 只读取得 2.22 代码 | `git -C D:\Projects\Python\Bili23_Downloader_V2.2 archive 492b87eb` 解包到 `next` 检出目录下的 `.cache/oracle-492b87eb/`（已 gitignore）。**偏离 ADR-001 的"tag worktree"写法**：worktree 会在 2.x 的 `.git` 里写入元数据，`git archive` 只读，更严格；报告中记为有意偏离。v2.22.0 tag 打出后（E1）改用 tag |
| Python 环境 | 在 `.cache/oracle-venv/` 用 `python -m venv` 新建，按 2.x 的 `requirements.txt` 安装（含 PySide6，约数百 MB，需联网）。不复用 2.x 的 `.venv`。运行时加 `-B` 与 `PYTHONDONTWRITEBYTECODE=1`；Qt 用 `QT_QPA_PLATFORM=offscreen` |
| 目录 | `tools/golden-export/`：`README.md`、`pyproject.toml`、`samples.toml`（样例清单）、`golden_export/`（`oracle.py`、`redact.py`、`record.py`、`exporters/` 下按类别分文件）；输出到 `fixtures/golden/<类别>/` 与 `fixtures/api/<接口>/`，附 `fixtures/MANIFEST.json`（对照基准提交、工具版本、每个文件的 SHA-256） |
| 导出范围（只含 ADR-001"必须等价"类） | ① 13 类链接的解析结果（规范化树 JSON），用录制的响应回放给 2.x parser 得到；② 取流参数与可用流列表（5 种取流接口）；③ wbi 签名（固定 key 与时间戳）；④ 风控参数生成（buvid_fp、bili_ticket HMAC 等，固定输入）；⑤ 弹幕 XML 与 JSON（由录制的 seg.so protobuf 生成）；⑥ 字幕各格式；⑦ FFmpeg 产物流信息：用 lavfi 合成的音视频源（AVC/HEVC、AAC/FLAC、封面附件、章节、字幕）按 2.x 的各场景命令生成产物，导出 ffprobe 规范化 JSON（argv 只作参考一并保存）；⑧ 文件名清洗安全规则（非法字符、首尾空格和点、空路径段、保留名、长度） |
| 接口录制（依 Q4） | 只调用 R5 接口目录中登记的 Web 接口；样例全部是公开内容（`samples.toml` 列出，你可以替换）；请求间隔 ≥ 1 秒，总量控制在数百次以内。同一样例按“未登录 / 普通账号 / 大会员账号”三种身份分别录制，用于对比可用清晰度和取流结果。只获取登录账号在 Web 端本来就能播放的内容（ADR-000 R3、R4） |
| 测试账号凭据 | 存在本机 Windows 凭据管理器中，服务名 `bili23-next-dev`，条目 `test-normal` 和 `test-vip`（与 3.x 应用本身的服务名区分开）。录入方式：你在自己的终端运行 `python -m golden_export cred set test-vip`，在隐藏输入的提示符下粘贴 Cookie。**不要把 Cookie 发到对话里**。仓库、fixtures、日志、CI 中一律不出现；`cred show` 只显示是否已录入和录入日期，不回显内容。以后 P2 的 `cargo xtask smoke --live` 读同一处凭据 |
| 脱敏 | 请求侧：不保存 Cookie、`w_rid`、`wts`、buvid 等；响应侧：去掉/替换 `mid`、`uname`、`face`、`vip*`、`isLogin`、`wbi_img`、带签名的 CDN URL 查询串（保留结构，替换值）。`golden-export verify` 用规则扫描全部 fixture：发现 Cookie 形态、未替换的 mid、签名参数就失败；同时跑 `cargo xtask check-compliance` 的 fixtures 规则集 |
| 体积 | 单文件 ≤ 1 MB，`fixtures/` 合计 ≤ 20 MB，不用 LFS；媒体文件本身不入库，只入 ffprobe JSON |
| 命令 | `python -m golden_export prepare-oracle` → `record` → `export --all` → `verify` → `coverage` |
| 对外推送 | 否（归入 X5） |
| 验收 | ① `coverage` 报告：ADR-001 必须等价的 8 个类别每类至少 1 个样例，13 类链接、5 种取流接口逐一有样例，缺口显式列出；② `verify` 通过（无敏感信息、合规扫描通过）；③ 重跑 `export` 结果逐字节一致（可复现）；④ **2.x 仓库未被改动**：执行前后 `git -C <2.x> status --porcelain`、`rev-parse HEAD`、`worktree list` 完全一致，并在报告中贴出 |
| 可能的缺口 | 已购内容（课堂、会员购课程正片）只有在测试账号确实购买过时才能录制，否则只录试看部分并标为缺口；Dolby Vision 产物需要真实 DV 源，用大会员账号取得 DV 流后在本地合成，原始媒体不入库。仍无法覆盖的缺口经你同意后记入 STATUS 第 4 节 |
| 风险 | 2.x parser 与 Qt 或全局状态耦合，难以离线调用 → 在 oracle 副本上用最小桩（monkeypatch 网络层为回放），不改 2.x 源码；B 站风控拦截匿名请求 → 降速重试，仍失败则该样例标为缺口 |
| 回滚 | 工具与 fixtures 都在 `next` 分支内，删除目录即可；`.cache/` 可随时删除 |

### 第 6 项　（并入第 5 项）接口响应录制

已合并到第 5 项，不单列。

### 第 7 项　2.22 性能基线

| 项 | 内容 |
|---|---|
| 改动文件 | `tools/perf-baseline/`（Python 测量脚本 + 说明）；报告 `docs/research/R7-perf-baseline-v2.22.md`（硬件、系统版本、2.x 提交、每项方法与数值、重复次数、中位数） |
| 运行对象 | `.cache/oracle-492b87eb/` 中的 2.22 代码 + `oracle-venv`，**不在 2.x 仓库内运行** |
| 数据目录保护（依 Q5） | 脚本先把 2.x 的数据目录整体复制到 `.cache/perf-backup-<时间>/`，测完原样恢复并比对哈希；恢复失败时停止并提示，不删除备份 |
| 我在本机自动测的项 | 冷启动（进程启动 → 主窗口显示，10 次取中位数）；解析 1000+ 集的耗时与峰值内存（回放录制响应，排除网络波动；另测一次真实网络作参考）；已完成列表加载 1 万条记录（合成 task.db 数据）；合并时 CPU 与耗时（合成的 1080p 10 分钟音视频） |
| 需要你运行或推迟的项 | 1600 任务连续 2 小时（#509）、下载吞吐。我提供脚本与操作步骤，由你运行（可使用测试账号）；P0 内跑不了就推迟到 P3 开始前 |
| 平台 | 只有本机 Windows；macOS、Linux 基线推迟（无实机，ADR-005），记入第 4 节 |
| 对外推送 | 否（归入 X5） |
| 验收 | 报告中每项都有实测数值或明确的"推迟 + 原因"；数据目录恢复后哈希一致 |
| 风险 | 恢复失败导致你的 2.x 配置丢失 → 备份先于任何运行，恢复前不删备份；GUI 自动化测冷启动不稳定 → 用 2.x 自带的启动日志/首帧时间点，并重复多次 |
| 回滚 | 从 `.cache/perf-backup-*` 手动恢复 |

### 第 8 项　CONTRIBUTING

| 项 | 内容 |
|---|---|
| 改动文件 | `CONTRIBUTING.md`；`.github/pull_request_template.md`（含"是否访问他人数据"、"是否新增接口"勾选项，对应 R5 §7 R6 的人工评审） |
| 内容 | 合规红线 R1～R6（引用 ADR-000，越线需求一律不接受）；不接受的功能类别（TV 源、去水印、绕付费/会员/地区/DRM、非 Web 密钥、批量采集他人非公开数据）；分支与 PR 流程（ADR-007）；提交信息格式（gitmoji 中文）；本地检查命令；依赖规则与合规豁免的写法；不得提交真实 Cookie/令牌；黄金样例与脱敏要求；2.x 只读 |
| 验收 | 你通读确认；`check-compliance` 不扫描根目录 md，不受文中示例关键字影响 |

### 第 9 项　收尾：报告与看板

| 项 | 内容 |
|---|---|
| 改动文件 | `docs/phases/P0-report.md`；`STATUS.md` 第 1、2、3、4、6、8 节（第 6 节改写为 P1 的下一步）；`docs/porting-ledger.md`（如有 2.x 新修复）；ADR-004/005 回填 P0 定下的细节；`docs/adr/README.md` 按你的评审结果更新状态 |
| 报告内容 | 每项的验收结果与证据（命令输出摘录）；偏离计划之处（如 `git archive` 代替 worktree）；遗留问题；W1 结论与工期校准 |
| 对外推送 | **是（X5）**：随 `feat/next-p0-golden` 的 PR 一起合并 |
| 验收 | Plan 8.1 P0 行的三条验收标准：样例覆盖全部必须等价项（或经你同意推迟的缺口已写入第 4 节）；ADR-000～007 评审通过；W1 有结论 |

---

## 4. 执行顺序

1. 你确认本清单（含 Q1～Q8）→ 我把 STATUS.md 中 P0 改为"🔄 进行中"，填上会话链接与开始日期。
2. 第 1 项 → **X1**。
3. 第 2、3 项 → **X2** → **X3**。
4. 第 4 项 → **X4**（需要你在 GitHub 上批准签名 environment）。
5. 第 5、7、8 项（可交替进行）。期间你评审 ADR（Q7）、回答 W1（Q6）。
6. 第 9 项 → **X5**。

预计工期与 Plan 一致（2～3 周），其中黄金样例导出是最大的一块。
