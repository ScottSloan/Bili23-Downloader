# P1 阶段报告：core 基础

| 项 | 内容 |
|---|---|
| 阶段 | P1 core 基础 |
| 会话 | [P1：core 基础（Bili23 3.x）](claude://claude.ai/epitaxy/local_19a0c215-544d-4f18-a832-0843fb11ee36) |
| 起止 | 2026-11-29 ～ 2026-11-29 |
| 执行清单 | [P1-checklist.md](P1-checklist.md)（2026-11-29 确认；Q1～Q12、W3～W5 全部按建议） |
| 结论 | **P1 完成**。Plan 8.1 的五条验收标准全部满足；有意差异 D6～D9 经维护者确认。详见第 2 节 |

## 1. 完成了什么

| # | 清单项 | PR | 结果 |
|---|---|---|---|
| 1 | 测试基础设施 | [#513](https://github.com/ScottSloan/Bili23-Downloader/pull/513)（`a5e194b`） | `bili23-testkit`（样例读取、`exact` / `json_semantic` 断言、已知差异登记 `golden-diffs.toml`）；`check-deps` 新增规则 T1；`cargo xtask coverage-gate`；CI 新增 `coverage` job，并已加入 `next` 的必需检查（X6） |
| 2 | 黄金样例导出工具扩展 | #513 | golden-export 0.2.0：新增 `url`（64 个）、`naming`（50 个）两个辅助类别与 `export --only`；样例总数 237 → 351 |
| 3 | `bili23-domain` | [#514](https://github.com/ScottSloan/Bili23-Downloader/pull/514)（`c2301c8`） | 带前缀的 ID、内容维度枚举与位标记、SourceKey、13 类链接的结果类型、画质 / 音质 / 编码唯一码表、错误码与退出码、事件封套与 18 种事件；契约快照 |
| 4 | `bili23-naming` | [#515](https://github.com/ScottSloan/Bili23-Downloader/pull/515)（`cdb34c8`） | AST 与文本语法、格式化器、变量目录、渲染管线（清洗、规范化、NFC、平台限制）、预览与诊断、严格校验、`import_v2`、默认规则、分派、产物组；草案 02 升 v0.3 |
| 5 | `bili23-api`（仅纯模块） | [#516](https://github.com/ScottSloan/Bili23-Downloader/pull/516)（`ec3280b`） | URL 识别（分类 + ID 提取）、wbi 签名 |
| 6 | `bili23-media`（纯函数） | #516 | 弹幕 protobuf 解码与 XML / JSON、字幕五种格式、章节 ffmetadata、FFmpeg argv 构造；本机 FFmpeg 产物比对测试 |
| 7 | `bili23-store` | [#517](https://github.com/ScottSloan/Bili23-Downloader/pull/517)（`bfe3f85`） | 配置 schema v1、迁移框架（版本检查、备份、逐级迁移）、保留注释的写回、JSON Schema |
| 8 | `bili23-platform` | #517 | 路径（ADR-002 的唯一实现）、凭据（系统凭据库 + Windows 便携版 DPAPI 文件）、本地时区；CI 增加 musl 目标检查 |
| 9 | 收尾 | 本 PR | lint 复审、`# Errors` / `# Panics` 文档、本报告、STATUS、清单状态 |

## 2. 验收结果（Plan 8.1 P1 行）

### 2.1 必须等价的黄金样例 100% 通过

P1 范围内的"必须等价"类别（ADR-001），以及辅助类别：

| 类别 | 样例数 | 结果 | 运行位置 |
|---|---:|---|---|
| `wbi` | 7 | 7 条逐字节一致 | CI |
| `sanitize` | 19 | 17 条逐字节一致；2 条为有意差异 D6（Windows 保留名）、D7（单段 255 字节） | CI |
| `danmaku` | 4 | 4 条一致（XML 逐字节，JSON 按清单 Q3 比对） | CI |
| `subtitle` | 31 | 31 条一致（srt / lrc / txt / ass 逐字节，JSON 按 Q3 比对） | CI |
| `chapter` | 8 | 8 条逐字节一致 | CI |
| `ffmpeg`（产物） | 19 | 19 条 ffprobe 规范化结果一致 | **本机**（FFmpeg 7.1.1，`tests/ffmpeg_products.rs`） |
| `ffmpeg`（argv，仅参考） | 19 | 19 个场景与 2.x 的 `argv_reference` 逐项相同 | CI |
| `url`（辅助） | 64 | 63 条分类一致；1 条为有意差异 D9（裸 ID 要求词边界） | CI |
| `naming`（辅助） | 50 | 46 条一致；4 条为有意差异 D8（跨目录层嵌套的可选段） | CI |
| `parse` 中的链接 | 29 | 全部识别为正确类型 | CI |

【已定】D6～D9 已经维护者确认（2026-11-29），登记在 `docs/porting-ledger.md` 与 `crates/testkit/golden-diffs.toml`。测试框架保证：未登记的失败、过期的登记、指向不存在样例的登记都会让测试失败。

`parse`（解析树）、`streams`（取流）、`risk`（风控参数）三个类别属于 P2（清单 Q10）。

### 2.2 命名引擎能表达 2.x 全部内置预设

2.x 的 12 条内置预设加"以单视频下载"规则，经 `import_v2` 转写后，在 2.x 预览样本的全部形态下（共 22 个 `preset_*` 样例）渲染结果与 2.x 一致，没有登记任何差异（`crates/naming/tests/golden.rs` 的 `naming_golden` 断言了这一点）。

### 2.3 `domain` 不依赖 IO

`cargo tree -p bili23-domain -e normal` 中只有 serde、serde_json、bitflags、thiserror、uuid、jiff 及其过程宏依赖；`check-deps` 的 D1 通过。naming 同样满足 D2。

### 2.4 三平台全绿

#513～#517 的 lint、三平台 test、coverage 全部通过。#517 中 macOS 的钥匙串真实往返测试 `keyring_store_roundtrip` 在 CI 上实际运行并通过（没有被跳过），清单 Q7 的预案不需要启用。

### 2.5 纯逻辑 crate 覆盖率 ≥ 80%

| crate | 行覆盖率 | 门槛 |
|---|---:|---|
| `bili23-domain` | 99.84% | 80% |
| `bili23-naming` | 99.44% | 80% |
| `bili23-api` | 100.00% | 80% |
| `bili23-media` | 99.72% | 80% |
| `bili23-store` | 97.17% | 只统计 |
| `bili23-platform` | 95.40% | 只统计 |
| `bili23-testkit` | 95.48% | 只统计 |

【注意】统计口径是各 crate `src/` 下的全部行，包含 `#[cfg(test)]` 单元测试模块本身，数字偏高。门槛由 CI 的 `coverage` job 按 crate 逐个执行。

### 2.6 测试数量

workspace 共 147 个测试：domain 23、naming 48、api 9、media 17（另有 1 个本机运行的 FFmpeg 产物测试）、store 16、platform 9、testkit 7、xtask 17。naming 的属性测试每次 512 例。

## 3. 偏离计划的地方

| 偏离 | 原因 | 去向 |
|---|---|---|
| `bili23-api` 提前到 P1 建立 | 清单 Q1：wbi 与 URL 识别是 B 站协议知识，按 R5 应放在 api 中。ADR-004 §2 的"P1 只建 5 个 crate"属于引入阶段的安排，不改变架构结论，所以只在本报告登记，不新开 ADR | 本节 |
| 文本语法的转义：除花括号外改用反斜杠 | Q12 原定用 `[[` `]]` 转义方括号，但它与"嵌套的 FirstOf 紧跟在开括号之后"（`[[{a}\|{b}]\|{c}]`）无法区分；`<<` `>>` 对嵌套可选段也有同样的问题 | 草案 02 v0.3 |
| 合集默认规则改为 `<{parent_title}/>` | 草案 02 v0.2 的 `{parent_title ?? leaf_title}/` 在单P时会取到 `leaf_title`，反而多出同名目录，与【已定】的意图相反。由测试 `v3_defaults_render_on_v2_samples` 发现并守护 | 草案 02 v0.3 |
| 草案 02 的其他更正 | `import_v2` 中不带格式的时间变量转写为 `date:YYYY-MM-DD HH_mm_ss`（v0.2 写的格式与 2.22 实际输出不符）；游离的 `<` 也是丢弃（v0.2 写的"当普通文本"与 2.x 测试不符）；NFC 放在截断之前（Q4③）；保留名在主名后加 `_` | 草案 02 v0.3 |
| 覆盖目录与便携模式的子目录结构 | 【推断】ADR-002 只写了"子目录结构与第 2 节一致"，实现为同一根目录下的 `config/`、`data/`、`cache/`、`logs/` | `crates/platform/src/paths.rs`；如需改动，P2 组合 app 时一并调整 |
| 凭据库直接使用 `keyring-core` 与各平台 store | keyring 已升到 4.x，其文档明确建议应用不要依赖 `keyring` 本身，而是依赖 `keyring-core` 与需要的 store crate；这样也不用全局默认 store | `crates/platform/Cargo.toml` |
| serde_json 开启 `float_roundtrip` | 风险 F6 的实际根因在读取：默认解析不保证正确舍入，读入的值差 1 ulp，重新输出后与 2.x（orjson）不一致，而且连"值相等"的检查也被骗过。开启后两个 AI 字幕样例恢复一致 | `crates/media`、`crates/testkit` |
| 快照对 JSON 键排序 | media 打开的 `preserve_order` 经 cargo 的 feature 统一化影响到了 store 的 JSON Schema 快照；快照改为对键排序，不再依赖构建中的 feature 组合 | `crates/store/tests/config_store.rs` |
| FFmpeg 产物比对只在本机运行 | 与清单一致：CI 上没有固定版本的 FFmpeg，随包 FFmpeg 要等 E5 | 第 2.1 节 |
| 修正 P0 留下的 MANIFEST | `fixtures/MANIFEST.json` 中 17 个接口录制文件的哈希已过期（文件内容与提交一致，P0 时清单没有随最后一次脱敏刷新）。黄金样例本身的哈希都没有变化 | #513 |
| 远端的功能分支没有删除 | 删除分支没有事先获得授权，被权限拦下。已合并的 `feat/next-p1-testkit`、`feat/next-p1-domain`、`feat/next-p1-naming`、`feat/next-p1-api-media`（以及合并后的 `feat/next-p1-store-platform`）仍留在远端 | STATUS 第 3 节 W18 |

### 3.1 lint 复审（ADR-004 §5 约定在 P1 结束时进行）

| lint | P1 命中 | 结论 |
|---|---:|---|
| `missing_errors_doc` | 19 处 | **恢复**。全部补上具体的 `# Errors` 说明 |
| `missing_panics_doc` | 9 处 | **恢复**。全部补上 `# Panics` 说明（包括"不会 panic"的理由） |
| `must_use_candidate` | 81 处 | **继续放行**。几乎都是简单的纯函数与构造器，逐个加 `#[must_use]` 收益很低；理由写在根 `Cargo.toml` |

## 4. 遗留问题

| 事项 | 去向 |
|---|---|
| Linux 上的 Secret Service 真实往返测试：CI runner 没有 Secret Service，标为 `#[ignore]`，需要在 Linux 本机手动运行一次 | 维护者在 Linux 本机运行 `cargo nextest run -p bili23-platform --run-ignored all` |
| 风控纯函数（buvid_fp、bili_ticket 的 HMAC、ExClimbWuzhi，14 个样例）、解析树、取流 | P2（清单 Q10） |
| 弹幕 ASS | P3（清单 Q9） |
| "根目录与 Tauri path API 一致"的断言 | P5 |
| `must_use_candidate` 是否在 3.0 前收紧 | 3.0 发布前复审 |

## 5. 过程中的发现

- 【事实】2.x 的 URL 分类没有词边界，`javascript` 会被当成投稿链接（D9）。
- 【事实】2.x 的 `datetime` 默认格式是 `str(datetime)` 后清洗冒号，即 `2026-03-07 12_34_56`（`file_name.py:71-77`）。
- 【事实】2.x 的 `MessageToDict` 省略默认值，XML 输出时再用 `entry.get(…, 默认值)` 补回：`mode` 为 0 的弹幕在 XML 中写成 1，`color` 为 0 时写成 16777215。3.x 原样复刻（必须等价）。
- 【事实】2.x 的字幕 ASS 中，含换行的字幕内容原样写入 `Dialogue` 行，这会让 ASS 解析器把第二行当成新的一行。3.x 按"必须等价"复刻，是否修正留待 P3 讨论（属于 2.x 的缺陷）。
- 【推断】feature 统一化会让纯逻辑 crate 在完整构建中也带上 platform 打开的 `jiff` `tz-system`、media 打开的 `serde_json` `preserve_order`。纯逻辑 crate 不调用这些能力，D2 的"不做 IO"靠代码约束与评审保证；快照与语义比对已改成不受影响的写法。

本阶段 2.x 没有新的提交（HEAD 仍为 `492b87eb`），`porting-ledger.md` 只新增了有意差异 D6～D9。

## 6. 工期

Plan 估算 5～7 周，实际 1 天完成。P0 已经备好了黄金样例与导出工具，P1 的工作量主要在逐字节对齐 Python 的格式化细节上（银行家舍入、`strip` 的空白集合、浮点 `repr`、orjson 的浮点写法）。

## 7. 给 P2 的提示

- **开始前**：W16（合规门禁 A2 的摘要表）要在 `bili23-api` 加入网络层之前由维护者填好。
- `bili23-api` 已经存在，P2 在其中加入 HTTP 客户端、风控、登录、parser、取流。`url::recognize` 返回的 `LinkTarget` 已经包含 parser 需要的 ID；短链展开、`md` 换 season、活动页解析、列表播放页的 sid 判定都留给 P2。
- `wbi::sign` 的密钥由调用方传入，P2 从 nav 接口获取并按 R5 §8.1 设置刷新策略。
- 风控黄金样例（`fixtures/golden/risk/`，14 个）可以直接用 `bili23-testkit` 写测试；`compare = "format"` 的 `uuid_b_lsid_format` 只比对格式。
- 组合层（`bili23-app`）要把三样东西接起来：`bili23-platform::paths::resolve` 给出目录，`bili23-store::ConfigStore` 读配置，`bili23-platform::tz::local_time_zone` 给 naming 提供时区。
- `ErrorCode` 与 `EventKind` 有契约快照，新增码时要在 PR 中显式更新快照；`NET_*` 的细分按 ADR-006 待定事项与 2.x 的 `NetworkErrorKind` 对齐。
- ADR-006 写的是 `parse.add_urls`，草案 01 和 R5 写的是 `parse.add_sources`，P2 定稿。
- SourceKey 中"只有 bvid 的未展开条目"（R1 C10）在 P2 随列表接口一起确认。
