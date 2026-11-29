# P0 阶段报告：基线与准备

| 项 | 内容 |
|---|---|
| 阶段 | P0 基线与准备 |
| 会话 | [P0：基线与准备（Bili23 3.x）](claude://claude.ai/epitaxy/local_b5fee55f-cb55-4cc8-9866-9fbf63220d43) |
| 起止 | 2026-11-28 ～ 2026-11-29 |
| 执行清单 | [P0-checklist.md](P0-checklist.md)（2026-11-28 确认；Q4、Q6 按维护者回复修改，其余按建议） |
| 结论 | **P0 完成**。各项都按验收方式通过；未通过的部分经维护者同意，作为推迟事项记入 STATUS 第 4 节。ADR 评审转为待决定事项 W15，截止到 P1 开始前 |

## 1. 完成了什么

| # | 清单项 | 结果 | 产出 |
|---|---|---|---|
| 1 | orphan 分支 `next`，并入文档 | ✅ | 根提交 `426d687`，与 2.x 历史无关；没有提交 `_scratch/`；新增 README、LICENSE（GPL v3）、`.gitignore`、`.gitattributes`、`.editorconfig` |
| 2 | Cargo workspace 骨架 | ✅ | domain / naming / store / platform / media 五个空 crate；`xtask`（`check-deps`、`check-compliance`、`artifacts-manifest`）；`rust-toolchain.toml`（1.98.1）；workspace lints；`deny.toml`；CLI 与 Tauri GUI 空壳 |
| 3 | 三平台 CI | ✅ | `ci.yml`：push 到 `next` 和 pull_request 时触发，跑 lint 与三平台 test。`release.yml`：只响应 `v3.*` tag，签名、公证、产物清单。PR [#510](https://github.com/ScottSloan/Bili23-Downloader/pull/510) squash 合并为 `686e4d4`。`next` 设置了分支保护 |
| 4 | `v3.0.0-alpha.0` 测试 tag | ✅ | 只触发了 3.x 的 Release，没有触发 2.x 的 `publish.yml`；12 类产物齐全，签名和公证通过；tag 已从远端和本地删除 |
| 5 | 黄金样例导出工具 | ✅（有推迟项） | `tools/golden-export/`；`fixtures/` 共 237 个文件、约 6.2 MB；覆盖率见 `fixtures/COVERAGE.md` |
| 6 | 接口录制 | ✅（并入第 5 项） | 未登录、普通账号、大会员三种身份，全部脱敏 |
| 7 | 2.22 性能基线 | ✅（有推迟项） | [R7-perf-baseline-v2.22.md](../research/R7-perf-baseline-v2.22.md)；`tools/perf-baseline/` |
| 8 | CONTRIBUTING | ✅ | `CONTRIBUTING.md`（合规红线、不接受的功能类别、流程）；`.github/pull_request_template.md`（合规自查） |
| 9 | 阶段报告与看板 | ✅ | 本文；STATUS.md 第 1、2、3、4、6、8 节 |

## 2. 验收结果与证据

### 2.1 Workspace 与依赖规则

- 本机（Windows）：`cargo fmt --check`、`clippy -D warnings`、`nextest`（14 个测试）、`doc -D warnings`、`check-deps`、`check-compliance`、`cargo deny check` 全部通过。
- **反向验证**：故意制造违规后，门禁都按预期失败，并报出规则编号：
  - `bili23-domain` 依赖 tokio → `[D1]` 两条（直接依赖不在白名单、闭包中出现禁止项）；
  - `bili23-cli` 依赖 `bili23-media` → `[D4]`；
  - naming 中写 `#[cfg(target_os = "windows")]` → `[D6]`；
  - media 中写入客户端标识关键字 → `[B1/deny]`。
- `cargo deny`：Tauri 依赖图中的 MPL-2.0 包与 R4 的预测一致，是 option-ext、cssparser、cssparser-macros、selectors、dtoa-short 这 5 个，已按 crate 设例外；没有命中任何安全公告；依赖图中没有 openssl 或 native-tls。

### 2.2 CI

- PR #510 的 `lint`、`test (windows-latest)`、`test (macos-latest)`、`test (ubuntu-22.04)` 第一次运行就全绿。
- PR 与 push 只触发了 3.x 的 `CI`，2.x 的 `Quality` 没有运行。

### 2.3 测试 tag 与签名（运行 46218060729）

| 产物 | 验证 |
|---|---|
| Windows 安装包、便携 zip 中的主程序、CLI | `signtool verify /pa` 通过 |
| macOS arm64 / x86_64 的 dmg | Developer ID 签名加 Hardened Runtime；公证 Accepted；装订票据；模拟首次打开的结果为 `accepted source=Notarized Developer ID` |
| macOS 的 CLI | 签名加 Hardened Runtime；按 zip 提交公证，结果 Accepted |
| Linux AppImage / deb / rpm | 需要的最高 glibc 为 `GLIBC_2.34`（低于基线 2.35）；deb 中带有 `/usr/bin/bili23` |
| Linux CLI | 静态 musl 链接 |

`SHA256SUMS` 与产物清单由 `cargo xtask artifacts-manifest` 生成。两种架构的公证轮询都只用了约 30 秒。

### 2.4 黄金样例

| 类别（ADR-001 必须等价） | 样例数 | 说明 |
|---|---:|---|
| parse：13 类链接 | 29 | 12 类有成功样例；lesson 只有失败样例（见第 4 节） |
| streams：5 种取流接口 | 13 | 投稿、番剧、音频有成功样例；课堂是 DRM 拒绝；会员购课程缺失 |
| wbi | 7 | 虚构的密钥，固定时间戳 |
| risk | 14 | buvid_fp、HMAC、ExClimbWuzhi 请求体、_uuid / b_lsid 的格式 |
| danmaku | 4 | 合成数据加真实录制 |
| subtitle | 31 | srt / lrc / txt / json / ass，合成数据加真实 CC 字幕 |
| chapter | 8 | 合成数据加真实分段章节 |
| ffmpeg | 19 | 合并（AVC / HEVC × AAC / FLAC / EC3 × MP4 / MKV）、封面（MP4 attached_pic / MKV 附件）、章节、字幕轨、FLV 分段、m4a→mp3、三种音频重封装 |
| sanitize | 19 | 保留字符、控制字符、路径穿越、首尾点与空格、空段等 |

- **可复现**：连续两次 `export` 的 `MANIFEST.json` 完全一致。
- **脱敏**：`verify` 报告 0 个问题，其中包括对两个测试账号 mid 的残留检查。录制中不含 Cookie、wts / w_rid、客户端 IP、CDN 地址上的签名参数。
- **2.x 只读**：执行前后，2.x 仓库的 HEAD 仍为 `492b87eb`，`git status --porcelain` 为空，worktree 列表不变。真实的 2.x 数据目录 `%APPDATA%\Bili23 Downloader` 修改时间仍为 2026-11-23。

### 2.5 性能基线（Windows）

| 指标 | 2.22 |
|---|---|
| 冷启动到首屏 | 中位数 1.433 s，常驻 181 MB |
| core 解析 1282 集 | 0.049 s，峰值 98 MB |
| 已完成列表 1 万条 | 首批 2.38 ms，全部读完 0.214 s |
| 1080p 10 分钟合并 | AVC+AAC→MP4 0.574 s；HEVC+FLAC→MKV 0.370 s |

### 2.6 Plan 8.1 中 P0 的验收标准

| 标准 | 结果 |
|---|---|
| 样例覆盖第 4 节所有"必须等价"项 | 8 个类别都有样例；13 类链接中 12 类、5 种取流接口中 3 种有成功样例。缺口经维护者同意推迟到 P2（STATUS 第 4 节） |
| ADR-000～007 评审通过 | 000、001、002、007 已接受；003、004、006 以及 005 的提议部分**尚未评审**。经维护者同意转为待决定事项 W15，截止到 P1 开始前。P0 定下的细节已回填到 ADR-004、ADR-005 |
| P1-7（团队投入）有结论 | ✅ W1 已定：两人团队。ScottSloan 负责后端验收，IvanHanloth 负责前端 UI 验收；UI 由 Claude 主导设计；3.0 不设硬性目标时间 |

## 3. 偏离计划的地方

| 偏离 | 原因 |
|---|---|
| 用 `git archive` 取得 2.22 代码，而不是 ADR-001 写的"tag worktree" | worktree 会往 2.x 的 `.git` 中写入元数据，archive 只读，更严格地满足"2.x 只读" |
| Python 环境另建在 `.cache/oracle-venv`，不复用 2.x 的 `.venv` | 彻底隔离 |
| Qt 的 AppDataLocation 重定向到 `.cache/oracle-appdata/<profile>`，而不是 2.x 测试所用的 `qttest` 目录 | `qttest` 目录与 2.x 自己的 pytest 共用，每轮测试都会被删除 |
| 独立 CLI 出 5 个 target，不是清单写的 7 个 | Linux 的独立 CLI 和 GUI 安装包附带的 CLI 都用静态 musl 版，不需要 gnu 版 |
| Windows 主程序命名为 `Bili23 Downloader Next.exe` | 按 ADR-004 的命名，用 `tauri.windows.conf.json` 的 `mainBinaryName` 实现；Linux、macOS 仍为 `bili23-gui` |
| NSIS 卸载程序未签名 | 需要 `signCommand` 钩子，ADR-005 本来就把它排在 P5 验证 |
| 便携 zip 不含 FFmpeg | ffmpeg-build 还没有 Release（E5） |
| FFmpeg 黄金样例用本机 FFmpeg 7.1.1 生成 | 2.x 随包的 FFmpeg 属于 Python-Static 运行时；3.x 将来改用 ffmpeg-build。比对时用同一版本的 FFmpeg 重新生成两边的产物即可 |
| 合规门禁规则 A2 的摘要表为空 | 摘要要由维护者在本地对已知的非 Web 端密钥计算，不由 AI 收集这些值（ADR-000 R5）。记为 W16 |

## 4. 遗留问题与推迟事项

| 事项 | 去向 |
|---|---|
| 课堂取流的成功样例（测试账号已购的课程是 DRM 内容，2.x 按 R3 拒绝） | 推迟到 P2：找一门不带 DRM 的课堂补录 |
| 会员购课程的解析与取流（未购买时返回"通用错误"） | 推迟到 P2：找一门已购或免费的课程补录 |
| Dolby Vision 产物的黄金样例 | 推迟到 P3：用大会员账号取得 DV 流后在本地合成，原始媒体不入库 |
| 1600 任务连续 2 小时、下载吞吐 | 推迟到 P3 开始前，由维护者用 `tools/perf-baseline` 手动测量 |
| 解析列表的 GUI 渲染性能；macOS / Linux 基线 | 推迟到 P5 |
| NSIS 卸载程序签名 | P5 |
| 安装包与便携版随附 FFmpeg | P3 前（E5） |
| issue 标签与里程碑（X6） | 可选，由维护者安排（W17） |

## 5. 过程中发现的 2.x 行为（已作为黄金样例保留，供 3.x 决定是否等价）

- `buvid_fp` 的十六进制输出不补前导零，样例中出现了 31 位的结果（`cookie.py:63-157`）。【提议】3.x 按"必须等价"原样复刻，因为服务端看到的就是这个值。
- `get_buvid_fp` 遇到非 ASCII 的 UA 会抛 `UnicodeEncodeError`（`cookie.py:154`）。
- 弹幕 protobuf 转成 dict 之后，`date` 是字符串（int64 经 `MessageToDict` 转换）；缺少 `uhash` 时 XML 中写 0。
- 未登录时，每周必看曾经返回 -352，稍后重试又成功了。空间稿件接口在请求密集时返回 412。【推断】3.x 的风控处理（ADR-003）应把这两类错误区分开。
- 已购课堂的取流被判定为 DRM，2.x 直接拒绝。这与 ADR-000 R3 一致，3.x 保持不变。

本阶段 2.x 没有新的修复（HEAD 仍为 `492b87eb`），`porting-ledger.md` 无需更新。

## 6. 工期校准（W1）

团队两人，3.0 不设硬性目标时间。Plan 估算的 10～13 个月继续作为参考，不作为承诺。P0 计划 2～3 周，实际 2 天完成，主要原因是规划阶段的调研产出（R1～R6）已经很完整。后续阶段的工期在各阶段开始时重新估算。

## 7. 给 P1 的提示

- 黄金样例的读取方式：`fixtures/golden/<类别>/<样例>.json`，`compare` 为 `exact` 时逐字节比对。P1 的 wbi、sanitize、danmaku、subtitle、chapter 都可以直接用这些样例写测试。
- 新建 crate 时，`xtask/deps-rules.toml` 中的规则会自动生效。`bili23-naming` 的直接依赖只允许 `bili23-domain` 和纯数据类 crate（serde、bitflags、thiserror、uuid）；要加时间库（W2），先在 `pure.pure_data` 中登记。
- `cargo xtask check-compliance` 会扫描 `crates/`、`apps/`、`xtask/`、`tools/`、`.github/`。Web 端的签名常量（wbi 重排表等）放进 `bili23-api` 之前，要先写好行内豁免和集中登记。
- 测试账号凭据在本机凭据管理器的 `bili23-next-dev:test-normal` 和 `bili23-next-dev:test-vip`，P2 的 `xtask smoke --live` 读这里。
