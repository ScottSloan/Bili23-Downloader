# P1 执行清单（core 基础）

> 状态：**已完成（2026-11-29）**。2026-11-29 确认，Q1～Q12、W3～W5 全部按建议；Q11 取默认：每次对外操作前单独确认。执行结果见 [P1-report.md](P1-report.md)。
> 依据：STATUS.md 第 6 节草案；Plan 8.1 P1 行；P0-report 第 7 节；ADR-001/002/003/004/006；设计草案 02；R1 §3、§5；R5 §1.4、§2、§7.3。
> 编写日期：2026-11-29。会话：[P1：core 基础（Bili23 3.x）](claude://claude.ai/epitaxy/local_19a0c215-544d-4f18-a832-0843fb11ee36)。

## 0. 现状核实【事实】

| 项 | 结果 |
|---|---|
| 本地仓库 | `next` @ `7243370`，工作区干净，与远端同步 |
| workspace | `crates/{domain,naming,store,platform,media}` 都是空 crate（`[dependencies]` 为空）；`xtask` 有 `check-deps`、`check-compliance`、`artifacts-manifest`；CI 有 `lint` 与三平台 `test` 两个 job，**没有覆盖率统计** |
| 依赖规则 | `xtask/deps-rules.toml` 中 `pure.pure_data = [serde, bitflags, thiserror, uuid]`；适配器之间的直接依赖默认不允许（`allowed_edges = []`）；`cfg(target_os…)` 只允许出现在 `bili23-platform`、`bili23-gui` |
| 本机工具 | rustc 1.98.1；已装 cargo-deny、cargo-nextest；**未装** cargo-llvm-cov；oracle 环境 `.cache/oracle-492b87eb/`（含 `src/` 与 `test/`）与 `.cache/oracle-venv/`（orjson 3.12、protobuf）可用 |
| 黄金样例 | 237 个。P1 直接用得上的：`wbi` 7、`sanitize` 19、`danmaku` 4、`subtitle` 31、`chapter` 8、`ffmpeg` 19；`parse` 29 个的 `input.url` / `input.type` 可以顺带作为 URL 识别的用例。`risk` 14、`streams` 13、`parse` 的树结构属于 P2 |

### 0.1 读文档时发现、会影响 P1 的问题

| # | 问题 | 依据 | 处理 |
|---|---|---|---|
| F1 | **wbi 与 URL 识别没有落脚的 crate**。Plan 8.1 把两者列在 P1，R5 §1.4 建议放在 `api::wbi`；但 ADR-004 §2 规定 P1 只建 5 个 crate，`bili23-api` 到 P2 才建 | Plan 8.1；ADR-004 §2；R5 §1.4 | 见 Q1 |
| F2 | **sanitize 样例用的是 2.x 的规则语法**（例如 `{t:%H:%M}`、`{n:?>4}`、`{a}\{b}`），3.x 的命名语法已重新设计，不能直接喂给 3.x 渲染器 | `fixtures/golden/sanitize/*.json` | 测试先经 `import_v2`（草案 02 §9.1）转写成 3.x 规则，再渲染比对 `parts`。这样也顺带验收了转换工具 |
| F3 | 有 2 个 sanitize 样例与草案 02 §5.3 的 3.x 新规则直接冲突：`windows_reserved_name`（2.x 输出 `CON`，3.x 规定改写为 `CON_`）、`long_title`（2.x 原样输出 900 字节，3.x 规定单段不超过 255 字节） | `sanitize/windows_reserved_name.json`、`sanitize/long_title.json`；草案 02 §5.3 | 登记为有意差异，见 Q4 |
| F4 | 草案 02 §9.1 说"不带格式的时间变量转写为 `{pub_time\|date:YYYY-MM-DD_HH-mm-ss}`，与 2.22 的默认格式一致"，但 2.22 实际输出是 `2026-03-07 12_34_56`（`str(datetime)` 后冒号被清洗），两者并不一致 | `sanitize/datetime_default.json`；2.x `util/format/file_name.py:71-77` | 见 Q4 |
| F5 | **2.x 的 JSON 产物保留服务端的键顺序**（字幕 JSON 是 `dumps(data, indent=2)` 原样输出），而黄金样例的 `input` 和 `fixtures/api/` 录制都是按键排序后写盘的，原始顺序已经丢失，3.x 从样例输入无法逐字节复现键顺序 | 2.x `parse/additional/subtitles.py:163-164`；`tools/golden-export/golden_export/writer.py:31` | 见 Q3 |
| F6 | 2.x 导出样例时用的是 orjson（浮点写法如 `1e-7`，与标准库的 `1e-07` 不同） | 2.x `util/common/_json.py`；oracle-venv 中有 orjson 3.12 | 3.x 的 JSON 输出按 orjson 的写法对齐，列为风险项（第 6 项） |
| F7 | 草案 02 §5 的渲染管线把 NFC 规范化放在平台限制（截断）**之后**。NFC 可能改变字符串长度（个别字符会展开），截断后再做 NFC 可能重新超限 | 草案 02 §5 第 7、8 步 | 调换为"先 NFC，再做平台限制"，见 Q4 |
| F8 | 草案 02 §9 中 FirstOf 一般形式（多分支、分支中含字面量）的文本语法仍是"待定"，但 AST 与文本必须一一对应 | 草案 02 §9、§12 | 见 Q12 |
| F9 | 草案 02 §11 的"调研中列出的 10 个用户用例"在仓库中找不到出处 | 全文检索 docs/ | 【推断】改用 2.x 自带测试中的用例（`test/test_file_name.py`、`test_rule_template.py`、`test_naming_rules.py`、`test_task_naming_snapshot.py`，读 `.cache` 中的只读副本）加 12 条内置预设，导出为新的 `naming` 黄金类别，见 Q2 |
| F10 | 2.x 的 URL 识别没有独立的黄金样例，只有 `parse` 样例中的 29 条 URL；2.x 的规则是"19 条正则按顺序，先匹配先得"（`util/common/data/url_pattern.py:4-24`），裸文本 `BV…`、`ep…` 等边界情况全靠顺序 | 2.x `url_pattern.py`、`test/test_url_pattern.py` | 导出新的 `url` 黄金类别，见 Q2 |

## 1. 需要你先拍板的事项

| # | 事项 | 我的建议 | 影响 |
|---|---|---|---|
| Q1 | **wbi 与 URL 识别放在哪个 crate**（F1） | **在 P1 提前建立 `bili23-api`，但只放 `url`、`wbi` 两个纯函数模块**，不引入 reqwest / tokio。理由：这两者是 B 站协议知识，按 R5 应集中在 `api` 中；放进 domain 会让 domain 承担协议逻辑，放进 naming / media 不合职责。登记方式：这是"引入阶段"的调整，不改变 ADR-004 的架构结论，所以**只在 P1 报告"偏离计划"中登记**，不新开 ADR。如果你认为需要，我改为新开一份很短的 ADR-009 | 第 5 项 |
| Q2 | **扩展黄金样例导出工具**（F9、F10）：新增 `url`、`naming` 两个类别 | 同意扩展。两个类别都只调用 2.x 的纯函数，**不联网、不需要账号**；继续遵守 P0 的只读校验（导出前后比对 2.x 的 HEAD、状态、worktree）。`url`：约 40 条（29 条 parse URL + `test_url_pattern.py` 的用例 + 若干边界：无协议头、`m.` 域名、大小写、带 query/fragment、裸 `BV`/`av`/`ep`/`ss`/`md`/`am`/`au`、多条链接混在一段文本中），输出 2.x 的分类；能在不发请求的前提下提取的 ID 一并导出。`naming`：12 条内置预设 + "以单视频下载"规则，按 2.x 的预览样本（`naming_convention.py` 的 SUPPORTED_SHAPES：单个 / 分P / 合集）渲染，再加上 2.x 命名相关测试中的用例 | 第 2 项 |
| Q3 | **JSON 产物的比对口径**（F5） | 弹幕 JSON、字幕 JSON 按"**语义相等 + 格式规则一致**"比对：解析后比较值（对象键顺序不计），另外逐项检查缩进 2 空格、非 ASCII 不转义、浮点写法与 orjson 一致。其余产物（XML、srt、lrc、txt、ass、ffmetadata、wbi query）仍逐字节比对。3.x 在实现中用 `serde_json` 的 `preserve_order` 保留服务端键顺序，行为与 2.x 一致，只是样例无法证明这一点 | 第 1、6 项 |
| Q4 | **sanitize 的处理与草案 02 的三处修正**（F3、F4、F7） | ① `windows_reserved_name`、`long_title` 登记为**有意差异**（3.x 新增的平台限制），写入 `porting-ledger` 的"有意差异"表和测试的差异登记文件；其余 17 个逐字节一致。② `import_v2` 把不带格式的时间变量转写为 `{t\|date:YYYY-MM-DD HH_mm_ss}`，与 2.22 的实际输出逐字节一致；同时修正草案 02 §9.1 那一行的文字。③ 渲染管线改为"……→ 6 路径段规范化 → 7 NFC → 8 平台限制"。②③ 写进草案 02（升 v0.3） | 第 4 项 |
| Q5 | **覆盖率的口径与工具** | 工具用 `cargo-llvm-cov`（只在 `ubuntu-22.04` 上跑一个新 job `coverage`），**不上传到任何外部服务**，结果写进 job summary。门槛按 crate **逐个**计算行覆盖率 ≥ 80%，适用于"纯逻辑 crate"：`bili23-domain`、`bili23-naming`、`bili23-api`（P1 只有纯模块）、`bili23-media`（P1 只有纯函数部分）。`bili23-store`、`bili23-platform` 含 IO，只统计、不设门槛。逐 crate 判定由新的 `cargo xtask coverage-gate` 读取 llvm-cov 的 JSON 完成（llvm-cov 自带的 `--fail-under-lines` 只能判总数）。`coverage` job 跑通后加入 `next` 的必需检查（对外操作 X6） | 第 1 项 |
| Q6 | **ID 在哪里生成** | `bili23-domain` 只定义带前缀的 ID 类型（解析、显示、serde），**不生成 ID**；UUIDv7 的生成放到 P2 的 `bili23-app`。这样 domain 连随机数和系统时钟都不碰，`uuid` 只开 `serde` feature | 第 3 项 |
| Q7 | **凭据存储的实现** | 用 `keyring` crate，服务名 `com.scottsloan.bili23.next`（ADR-002）。Linux 选纯 Rust 的 Secret Service 后端（基于 zbus），保证将来静态 musl 的 CLI 仍能构建；系统没有 Secret Service 时**明确报错，不回落到明文文件**。Windows 便携模式用 DPAPI 加密后存进 `data\` 下的文件（ADR-002 §6），需要 `windows-sys` 和一处 `unsafe` 豁免。测试：内存后端在所有平台跑；真实后端的往返测试用独立的测试服务名 `com.scottsloan.bili23.next.test`，CI 上 Windows、macOS 运行，Linux 标 `#[ignore]`（runner 上没有 Secret Service），本机手动运行 | 第 8 项 |
| Q8 | **配置 schema v1 的范围与冻结时机** | ① 配置文件**只存用户改过的值**，内置默认值在代码里（R1 §4 第 11 条），读取时合并。② v1 只放 P1～P3 已能确定的键（分组按 R1 §3.0），其余按"只增不改、新键带默认值"陆续加入，不升版本。③ **3.0 发布前 v1 允许破坏性修改且不写迁移**，3.0 发布时冻结，此后任何破坏性修改都要升版本并提供迁移。④ 迁移框架在 P1 用一个仅测试可见的虚构 v0→v1 迁移验证（备份、链式迁移、拒绝读取更高版本）。⑤ 写回配置时用 `toml_edit` 保留用户的注释和排版（ADR-003 选 TOML 的理由就是方便手改） | 第 7 项 |
| Q9 | **弹幕 ASS** | P1 不做，放到 P3 与附加内容一起实现。它在 ADR-001 中属于"仅参考"（字体度量无法复刻），也没有黄金样例；P1 只做必须等价的 XML 与 JSON | 第 6 项 |
| Q10 | **风控纯函数**（buvid_fp、bili_ticket 的 HMAC、ExClimbWuzhi，14 个样例） | 留在 P2。Plan 8.1 的 P1 没有列它们；它们包含 Web 端的公开常量，按 R5 §7.3 需要和网络层一起登记合规豁免，P2 一并处理更自然 | 第 5 项 |
| Q11 | **对外操作的授权方式** | 与 P0 相同：每次推送、建 PR、合并、改仓库设置之前单独问你（默认）；或者你在确认本清单时一并授权 X1～X7 的"推送功能分支 + 建 PR"，合并仍逐个问你 | 全部 |
| Q12 | **FirstOf 一般形式的文本语法**（F8） | 用方括号：`[分支1\|分支2\|…]`，从左到右取第一个能完整渲染的分支；字面量中的 `[`、`]` 写成 `[[`、`]]` 转义。`\|` 在文件名中本来就非法（会被清洗），所以不需要转义。`{a ?? b}` 作为两个单变量时的简写保留。例如合集默认规则可以写成 `{collection_title}/<{section_title}/>[{parent_title}\|{leaf_title}]/<P{p\|pad:2}->{leaf_title}` | 第 4 项 |

## 2. 本阶段要定的 W3～W5（草案 02 §12 第 2、5、6 项）

| # | 事项 | 我的建议 | 落地位置 |
|---|---|---|---|
| W3 | 时间变量的默认时区 | **系统本地时区**（与 2.x 一致），按日期规则正确处理夏令时。配置项 `naming.timezone = "local"`，可改为 `UTC+8` 或 `UTC`；单条规则还能用 `tz` 格式化器覆盖。实现：`bili23-naming` 里的 `jiff` 只开不做 IO 的 feature，本地时区由 `bili23-platform` 读取系统时区后，作为 `jiff::tz::TimeZone` 传入渲染上下文（D2）。测试一律使用固定偏移，结果不依赖 CI 机器的时区 | naming、platform、store |
| W4 | 附加文件限定词的默认值 | 同意草案：**首次运行时按界面语言写入配置，之后不随语言改变**。中文界面：弹幕 `弹幕`、元数据 `info`；其他语言：弹幕 `danmaku`、元数据 `info`。字幕默认**不加**限定词，只用语言代码（`stem.zh-CN.srt`）。限定词允许留空（#505：留空即为 `stem.ass`）。CLI 没有界面语言时按系统语言判断，判断不了就用英文值。core 不出文案（ADR-006），这里写入的是配置的默认值，不是界面文案 | store、naming |
| W5 | "兼容 260 路径"是否默认开启 | **默认开启，三个平台一致**（草案 02 §5.3 的"默认按最严格规则处理"）。预算按**完整绝对路径**计算（下载根目录 + 相对路径），上限 240 个 UTF-16 单元。根目录本身已经超出预算时，不报错，给出一条警告诊断。关闭后只保留单段 255 的限制；底层写文件始终使用长路径前缀（P3） | naming、store |

## 3. 对外操作一览（每项执行前都需你同意，见 Q11）

| 编号 | 操作 | 发生在第几项 |
|---|---|---|
| X1 | 推送 `feat/next-p1-testkit`，建 PR → `next`，CI 全绿后合并 | 1、2 |
| X2 | 推送 `feat/next-p1-domain`，建 PR，合并 | 3 |
| X3 | 推送 `feat/next-p1-naming`，建 PR，合并 | 4 |
| X4 | 推送 `feat/next-p1-api-media`，建 PR，合并 | 5、6 |
| X5 | 推送 `feat/next-p1-store-platform`，建 PR，合并 | 7、8 |
| X6 | 修改 `next` 的分支保护：把 `coverage` 加入必需检查 | X1 合并之后 |
| X7 | 推送 `docs/next-p1-report`（阶段报告、看板、ledger、草案 02 v0.3），建 PR，合并 | 9 |

所有 PR 都是 squash 合并，提交信息用 gitmoji 格式（例如 `✨ feat: P1 domain 领域类型`）。不打 tag，不触发发布工作流。

## 4. 逐项清单

### 第 1 项　测试基础设施：黄金样例框架、覆盖率、依赖登记

分支 `feat/next-p1-testkit`。

| 项 | 内容 |
|---|---|
| 改动 | **新 crate `crates/testkit`（`bili23-testkit`，`publish = false`，只作 dev-dependency）**：`fixtures_root()`；`load(category) -> Vec<Case>`（`Case { category, case, compare, input, output, notes }`）；三种断言：`exact`（逐字节，失败时给出首个差异位置与上下文）、`format`、`json_semantic`（Q3）；差异登记文件 `crates/testkit/golden-diffs.toml`（每条：样例、类别、性质 `intended` / `bug`、理由、porting-ledger 锚点）。规则：**未登记的失败 → 测试失败；已登记但实际已通过 → 也失败**（防止登记过期）。每个类别的测试遍历目录下的全部样例，不靠手工列举，所以新增样例自动纳入 |
| | `xtask/deps-rules.toml`：`pure_data` 增加 `jiff`、`unicode-normalization`、`serde_json`（ErrorCode 的 `context` 用 `Map<String, Value>`）；新增一条小规则 **T1**：`bili23-testkit` 只允许出现在 dev-dependencies 中，由 `check-deps` 检查 |
| | 根 `Cargo.toml` 的 `[workspace.dependencies]`：登记本阶段所有新依赖（见下表），`jiff` 写为 `default-features = false, features = ["std"]` |
| | `xtask/src/coverage.rs` + `xtask/coverage-rules.toml`：`cargo xtask coverage-gate <llvm-cov.json>`，按 crate 计算行覆盖率，对 Q5 中的 4 个 crate 执行 ≥ 80% 门槛，其余只打印 |
| | `.github/workflows/ci.yml`：新增 job `coverage`（ubuntu-22.04；装 cargo-llvm-cov 与 nextest；`cargo llvm-cov nextest --workspace --exclude bili23-gui --exclude bili23-cli --json --output-path target/llvm-cov.json`；`cargo xtask coverage-gate target/llvm-cov.json`；摘要写入 `$GITHUB_STEP_SUMMARY`）。不设 schedule（ADR-007） |
| 黄金样例 | 框架自测：用 `wbi/basic.json` 等样例验证加载和三种断言；用临时构造的样例验证差异登记的两条规则 |
| 命令 | `cargo install --locked cargo-llvm-cov`（本机）；`cargo fmt --check`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo nextest run --workspace`；`cargo xtask check-deps`；`cargo xtask check-compliance`；`cargo deny check`；`cargo llvm-cov nextest … --json` + `cargo xtask coverage-gate` |
| 验收 | 上述命令本机通过；CI 四个 job（lint、三平台 test、coverage）全绿。**反向验证**：把某个 crate 的门槛临时调到 100% → `coverage-gate` 失败并指出 crate；在 naming 的 normal 依赖里加 `bili23-testkit` → `check-deps` 报 `[T1]`；对 `jiff` 打开 `tz-system` feature 写进 naming → 文档中说明靠评审把关（feature 统一化使 check-deps 无法区分，见风险） |
| 风险 | ① cargo 的 feature 统一化：platform 打开 `jiff` 的 `tz-system` 后，同一次构建里 naming 链接到的 jiff 也带着这个 feature。naming 自己不调用，D2 的"不做 IO"靠代码约束 + 评审保证；`check-deps` 检查的是依赖闭包，不检查 feature。② llvm-cov 在 Tauri crate 上需要 WebKitGTK，所以排除 GUI 与 CLI 空壳。③ coverage job 增加 CI 时长约数分钟 |
| 回滚 | 功能分支，丢弃即可；合并后 revert PR；X6 可以在仓库设置中撤销 |
| 对外推送 | 是（X1，和第 2 项一起） |

本阶段计划新增的依赖（都写进 `[workspace.dependencies]`，许可证都在 deny.toml 的白名单内，以 `cargo deny check` 实测为准）：

| 依赖 | 用于 | 说明 |
|---|---|---|
| `jiff` | domain、naming、platform | 时间（W2）。domain / naming 只开 `std`；platform 开 `tz-system`（Windows 上配合 `tzdb-bundle-platform`） |
| `bitflags`、`serde`、`serde_json`、`thiserror` | domain 等 | 已在白名单中（serde_json 新增） |
| `unicode-normalization` | naming | NFC |
| `md-5`、`url`、`percent-encoding`、`regex` | api | wbi 的 md5、URL 解析、与 Python `urlencode` 对齐的编码 |
| `prost` | media | 弹幕 protobuf。手写 `#[derive(prost::Message)]` 结构体，**不用 prost-build**（避免依赖 protoc） |
| `toml`、`toml_edit`、`schemars` | store | 类型化读取、保留注释写回、导出 `config.schema` |
| `dirs`、`keyring`、`windows-sys` | platform | 基础目录、凭据、DPAPI |
| `insta`、`proptest`、`tempfile`、`base64`（dev） | 测试 | 快照、属性测试、临时目录、解码样例中的 base64 |

### 第 2 项　黄金样例导出工具扩展（Q2）

和第 1 项同一个分支。

| 项 | 内容 |
|---|---|
| 改动 | `tools/golden-export/golden_export/exporters/pure.py`：新增 `url`、`naming` 两个导出器；`tools/golden-export/samples.toml`：URL 用例清单；`README.md` 的类别表；重新生成 `fixtures/COVERAGE.md`、`fixtures/MANIFEST.json`。新文件：`fixtures/golden/url/*.json`（约 40 个）、`fixtures/golden/naming/*.json`（约 40～60 个） |
| 数据来源 | 只读调用 `.cache/oracle-492b87eb/src` 中的 `url_pattern.py`、`FileNameFormatter`、`naming_convention.py` 的预览样本；用例取自 `.cache/oracle-492b87eb/test/` 的副本。不读 2.x 仓库工作区，不联网 |
| 命令 | `python -m golden_export export`（只跑新类别时加一个 `--only url,naming` 选项，本项顺带实现）；`python -m golden_export verify`；`python -m golden_export coverage`；连续导出两次比对 MANIFEST |
| 验收 | 两次导出的 MANIFEST 完全一致；`verify` 0 个问题；2.x 仓库 HEAD 仍为 `492b87eb`、`git status --porcelain` 为空、worktree 列表不变；`check-compliance` 的 fixtures 规则集通过；已有 237 个样例的 SHA-256 不变 |
| 风险 | 2.x 的预览样本依赖 Qt 的翻译层（`source_title` 等是界面译文）→ 导出时固定 `zh_CN`，并在 notes 中注明；有些 ID 提取写在 parser 里、必须发请求 → 只导出分类，不导出 ID |
| 回滚 | 删除新增的两个目录并恢复 MANIFEST |
| 对外推送 | 是（X1） |

### 第 3 项　`bili23-domain`：领域类型

分支 `feat/next-p1-domain`。

| 项 | 内容 |
|---|---|
| 模块 | `ids`：`SessionId` `NodeId` `TaskId` `OperationId` `MediaItemId` `LoginId`，带类型前缀的字符串（`ses_…`、`tsk_…`），内含 UUID；只能从已有 UUID 构造（Q6）。`content`：`ContentKind`（`ugc` / `pgc` / `cheese` / `lesson` / `audio`）、条目形态、来源类型、12 个命名上下文，以及按 R1 §4 第 3 条把 2.x 的 `badge` 拆开后的 `Availability` 与 `ItemFlags` 位标记（bitflags）。`source_key`：`SourceKey` 枚举与规范字符串 `bili:ugc:{aid}:{cid}`、`bili:pgc:ep:{ep_id}`、`bili:cheese:ep:{ep_id}`、`bili:lesson:{course_id}:{section_id}`（R1 C1）、`bili:audio:{sid}`，解析与显示双向。`link`：13 类链接的 `LinkKind` 与识别结果类型（识别逻辑在 api）。`quality`：画质、音质、编码的**唯一码表**（R1 C8），稳定代码以 2.x 内部键为基础（`DOLBY_VISION`、`HDR`、`4K`、`1080P60`、`HI_RES`、`DOLBY_ATMOS`、`AVC`/`HEVC`/`AV1` 等）。`error`：`ErrorCode`（ADR-006 §6 的全部前缀与示例码）、`ErrorCategory`、`CoreError`、类别到 CLI 退出码的映射。`event`：事件封套 `{ schema_version, seq, ts, scope, kind, payload }`、`Scope`、四类事件的分类、`kind` 的点分 snake 字符串映射；payload 只定义 P1 能确定的骨架，P2/P3 按"只增不改"补充 |
| 依赖 | `serde`、`serde_json`、`bitflags`、`thiserror`、`uuid`（只开 `serde`）、`jiff`（只开 `std`，用于时间戳类型） |
| 黄金样例 | `parse/*.json` 的 `input.type` 与 `LinkKind` 的字符串形式一一对应（13 类全覆盖） |
| 测试 | 单元测试；`proptest`：SourceKey、ID 的"显示 → 解析"往返；`insta` 快照：全部错误码字符串、全部事件 `kind` 字符串、退出码映射（以后改动必须在 PR 中显式更新快照，守护 ADR-006"永不改义、永不复用"） |
| 命令 | `cargo nextest run -p bili23-domain`；`cargo tree -p bili23-domain -e normal`；`cargo xtask check-deps` |
| 验收 | `check-deps` 的 D1 通过；`cargo tree -e normal` 中没有 tokio、文件系统、网络、SQLite 类 crate（ADR-004"验证方式"：domain 与 naming 能在没有 tokio 的环境下编译并通过测试）；行覆盖率 ≥ 80% |
| 风险 | 码表和事件 payload 定得过早，P2/P3 要改 → 3.0 发布前允许调整，但每次调整都会体现在快照差异里，便于评审 |
| 回滚 | revert PR |
| 对外推送 | 是（X2） |

### 第 4 项　`bili23-naming`：命名引擎

分支 `feat/next-p1-naming`。依赖第 3 项。

| 项 | 内容 |
|---|---|
| 模块 | `ast`（`NamingRule`、`PathSegment`、`Fragment`：Literal / Var / Optional / FirstOf，嵌套上限 8 层）；`text`（文本语法的解析器与规范打印器，含 Q12 的 FirstOf 语法；诊断带字符区间）；`formatter`（`date` 受限 token、`tz`、`pad`、`offset`、`truncate`、`replace`、`upper`/`lower`、`default`）；`catalog`（变量目录：沿用 2.x 的 40 个变量并按草案 02 §4.2 调整，每个变量带类型、分组、i18n 键、可用性矩阵、示例值、求值时机、since）；`render`（草案 02 §5 的管线，按 Q4③ 调整顺序）；`sanitize`（字段与字面量清洗、路径段规范化，必须等价）；`limits`（Windows 保留名、单段 255 字节 / 255 UTF-16 单元、W5 的 240 预算、确定性截断加 `…`）；`preview`（逐片段 trace 与诊断：空结果、批量重名、超长截断、不可用变量、保留名改写）；`validate`（严格校验）；`import_v2`（草案 02 §9.1，含 Q4② 的修正）；`defaults`（草案 02 §9 的 12 条默认规则 + "以单视频下载"）；`dispatch`（媒体形态 > 来源 > 结构，返回选中的上下文和原因）；`group`（产物组：最终基名、限定词、冲突时整组改名为 `stem (n)`；"文件是否存在"由调用方以回调传入，naming 不碰文件系统） |
| 依赖 | `bili23-domain`、`serde`、`thiserror`、`jiff`（只开 `std`）、`unicode-normalization` |
| 黄金样例 | `sanitize/` 19 个：经 `import_v2` 转写后渲染，比对 `parts`；17 个逐字节一致，2 个登记为有意差异（Q4①）。`naming/` 全部（第 2 项新增）：12 条内置预设 + 单视频规则，在单个 / 分P / 合集三种样本下与 2.x 的渲染结果一致 |
| 测试 | 草案 02 §11 的验收要点：①见上；②`proptest`：任意合法 AST 满足"AST → 文本 → AST"相等，任意可解析文本满足"文本 → AST → 文本"稳定；③时间缺失时 `<{fav_time\|date:YYYY}>` 整段丢弃；④保留名、超长段、超长完整路径、NFC 的单元测试（结果与运行平台无关）；⑤主文件冲突时附加文件一起改名、限定词不随界面语言变化；⑦收藏夹中混有投稿、番剧、课程时，分派结果和原因都正确。⑥（固化与求值时机）在 P1 只提供可序列化的规则快照类型，任务层的验证放在 P3 |
| 命令 | `cargo nextest run -p bili23-naming`；`cargo tree -p bili23-naming -e normal`；`cargo xtask check-deps` |
| 验收 | **2.x 全部内置预设能被 `import_v2` 无损转写，渲染结果与 2.x 一致**（Plan 8.1 的验收项）；sanitize 必须等价的部分 100% 通过；D2 通过；行覆盖率 ≥ 80% |
| 风险 | ① 文本语法在 U1/U2 做可视化编辑器时又要改 → AST 是主模型、文本只是视图，改语法不影响已保存的规则；规则带 `schema_version`。② 截断和 UTF-16 计数的边界错误 → 属性测试覆盖"截断后永不超限、结果确定"。③ 2.x 的预览样本里混有界面译文 → 只影响 naming 样例的字面内容，导出时固定语言 |
| 回滚 | revert PR |
| 对外推送 | 是（X3） |

### 第 5 项　`bili23-api`（仅纯模块）：URL 识别与 wbi 签名（Q1）

分支 `feat/next-p1-api-media`。依赖第 3 项。

| 项 | 内容 |
|---|---|
| 改动 | 新 crate `crates/api`（`bili23-api`），根 `Cargo.toml` 登记；`deps-rules.toml` 的 `adapters` 中已有它，无需修改 |
| `url` 模块 | `recognize(text) -> Vec<RecognizedLink>`：从一段文本中找出全部链接并分类（13 类），能直接从 URL 得到的 ID 一并提取（BV / av、ep / ss / md、am / au、mid、列表 ID、收藏夹 ID……）。实现上先用 `url` crate 结构化解析主机和路径，再处理裸文本 ID；顺序与 2.x 的 19 条规则保持一致。`b23.tv` / `bili2233.cn` 只识别为短链，展开要发请求，放到 P2 |
| `wbi` 模块 | `mixin_key(img_key, sub_key)`；`sign(params, wts) -> query`：加入 `wts`、按键排序、过滤 `!'()*`、与 Python `urllib.parse.urlencode` 逐字节一致的编码（空格为 `+`、十六进制大写）、md5 得到 `w_rid`。重排表只在这个文件中定义一份（R5 §8.1 第 1 条） |
| 合规 | 跑 `check-compliance`。【推断】wbi 重排表是一串整数，不会命中任何规则；如果命中，按 R5 §7.3 写行内豁免并在 `compliance-allowlist.toml` 集中登记，附上理由 |
| 黄金样例 | `wbi/` 7 个逐字节一致；`url/`（第 2 项新增）全部；`parse/` 29 条 URL 的分类 |
| 验收 | 上述样例 100% 通过，差异（如果有，例如 3.x 对 2.x 漏识别的写法做了改进）逐条登记；`bili23-api` 的依赖闭包中没有 reqwest / tokio；行覆盖率 ≥ 80% |
| 风险 | 2.x 的正则有不严谨之处（例如 `www.bilibili` 中的 `.` 没有转义、裸文本 `ep123` 会误中普通单词）→ 按"分类结果必须等价"处理，3.x 想改进的写法一律登记为有意差异并请你确认 |
| 回滚 | revert PR |
| 对外推送 | 是（X4，和第 6 项一起） |

### 第 6 项　`bili23-media`（纯函数部分）：弹幕、字幕、章节、FFmpeg argv

和第 5 项同一个分支。

| 项 | 内容 |
|---|---|
| 模块 | `danmaku`：手写的 prost 消息结构 → 解码 seg.so → 条目列表 → XML（对齐 2.x `danmaku_xml.py`：非法字符过滤、毫秒转秒的写法、缺少 `uhash` 时写 0）/ JSON（对齐 `MessageToDict` 的语义：int64 转为字符串、默认值省略）。`subtitle`：srt / lrc / txt / json / ass（ass 使用 2.x 的默认字幕样式，对齐 `subtitle_ass.py`）。`chapter`：view_points → ffmetadata（转义、空隙回退、无效项跳过、`to=0` 的末项补到时长）。`ffmpeg::argv`：合并、封面（MP4 attached_pic / MKV 附件）、章节、字幕轨、FLV 分段、m4a→mp3、三种音频重封装的 argv 构造，输出 `Vec<OsString>`；路径原样由调用方传入，**不写任何 `cfg`**（D6） |
| 依赖 | `prost`、`serde`、`serde_json`（开 `preserve_order`）、`thiserror` |
| 黄金样例 | `danmaku/` 4 个、`subtitle/` 31 个、`chapter/` 8 个：XML、srt、lrc、txt、ass、ffmetadata 逐字节一致，JSON 按 Q3 比对。`ffmpeg/` 19 个：CI 中只做 argv 的快照测试（argv 属于"仅参考"）；**产物比对在本机手动运行**：`cargo nextest run -p bili23-media --run-ignored only -E 'test(ffmpeg_products)'`，用与样例相同的 FFmpeg 7.1.1，按 2.x 导出器的方式用 lavfi 合成输入，执行 3.x 构造的 argv，再把 ffprobe 的规范化结果与样例的 `probe` 逐字节比对。结果写进 P1 报告 |
| 验收 | 前三类 100% 通过；`ffmpeg` 19 个在本机产物比对中 100% 一致（这是 P1"必须等价样例 100% 通过"中唯一不在 CI 中运行的部分，原因是 CI 上没有固定版本的 FFmpeg，随包 FFmpeg 要等 E5）；行覆盖率 ≥ 80% |
| 风险 | ① JSON 浮点写法与 orjson 不一致（F6）→ 必要时自写一个按 orjson 规则输出浮点的格式化器；② ffprobe 的规范化输出受 FFmpeg 版本影响 → 固定用 7.1.1，版本不符时测试直接跳过并说明原因；③ ass 字幕的样式、时间精度（厘秒）取整方式要和 Python 一致 |
| 回滚 | revert PR |
| 对外推送 | 是（X4） |

### 第 7 项　`bili23-store`：配置 schema v1 与迁移框架（Q8）

分支 `feat/next-p1-store-platform`。依赖第 3 项。

| 项 | 内容 |
|---|---|
| 模块 | `config`：`ConfigV1`（分组按 R1 §3.0：`app`、`parse`、`download`、`stream`、`postprocess`、`attachments.*`、`naming`、`library`、`network`、`media.ffmpeg`、`update`；P1 只放已能确定的键，包括 W3～W5 的 `naming.timezone`、`naming.qualifiers.*`、`naming.compat_260`）；代理密码不进配置（R1 §4 第 10 条，存凭据库）。`migrate`：`schema_version` 检测 → 迁移链 → 迁移前备份为 `config.toml.v{旧版本}.{时间}.bak` → 写回；读到**更高版本**的配置时报 `CFG_` 错误、不覆盖文件。`io`：原子写（临时文件 + rename）、用 `toml_edit` 保留注释、"只存覆盖值"。`schema`：用 `schemars` 导出 JSON Schema（供将来的 `config.schema` 查询），并做快照测试 |
| 边界 | store 不依赖 platform（D5 不允许适配器之间直接依赖），配置目录作为参数传入，由 P2 的 `bili23-app` 组合。SQLite 部分留到 P3 |
| 黄金样例 | 无（配置格式属于"不对照"，ADR-001） |
| 测试 | 临时目录中的读写往返；虚构 v0→v1 迁移的备份与链式执行；更高版本拒绝读取；损坏的 TOML 给出带行号的 `CFG_INVALID`；手写注释在 `config.set` 之后仍然保留；默认值不写进文件 |
| 验收 | 测试通过；覆盖率只统计（Q5）；JSON Schema 快照已入库 |
| 风险 | `toml_edit` 与类型化结构双向同步的复杂度 → 只在写回时用 `toml_edit` 做"按键路径更新"，读取统一走 serde |
| 回滚 | revert PR |
| 对外推送 | 是（X5，和第 8 项一起） |

### 第 8 项　`bili23-platform`：路径与凭据（Q7）

和第 7 项同一个分支。

| 项 | 内容 |
|---|---|
| `paths` 模块 | ADR-002 §2 表格的**唯一实现**：配置、数据、缓存、日志四个根目录；`--data-dir` 参数与 `BILI23_DATA_DIR` 环境变量的覆盖；Windows 便携模式（exe 同目录有 `portable` 标记文件时，全部放进 `data\`）；优先级为 参数 > 环境变量 > 便携模式 > 系统目录。核心是一个纯函数 `compute(基础目录, 覆盖选项)`，三平台的期望结果都能在任意平台上测试；`dirs` 只用来取基础目录，拼接规则自己实现（ADR-002） |
| `secret` 模块 | `SecretStore` trait（`get` / `set` / `delete`，按账号键区分）；`KeyringStore`（服务名 `com.scottsloan.bili23.next`）；`DpapiFileStore`（Windows 便携模式，`unsafe` 逐处豁免并写注释）；`MemoryStore`（测试用）。**不读取、不修改** 1.x / 2.x 的凭据条目（服务名 `Bili23 Downloader`），也不触碰 P0 存测试账号用的 `bili23-next-dev:*` 条目 |
| `tz` 模块 | 读取系统本地时区，返回 `jiff::tz::TimeZone`，供 naming 渲染（W3） |
| 黄金样例 | 无 |
| 测试 | `paths::compute` 覆盖三平台 × 四种覆盖方式；凭据：内存后端全平台跑，真实后端用测试服务名 `com.scottsloan.bili23.next.test`，Windows / macOS 在 CI 跑往返，Linux 标 `#[ignore]`；DPAPI 往返只在 Windows 上跑。ubuntu 的 test job 增加一步 `cargo check -p bili23-platform --target x86_64-unknown-linux-musl`，提前确认静态 musl 构建不会被凭据后端拖垮 |
| 验收 | 测试三平台通过；`check-deps` 的 D6 通过（平台条件编译只出现在 platform 中）；覆盖率只统计 |
| 风险 | ① macOS runner 的钥匙串可能是锁定状态 → 真实后端测试失败时改为 `#[ignore]`，并在报告中说明；② keyring 的 Linux 纯 Rust 后端会引入 zbus 及其异步依赖 → platform 本来就是适配器，允许；musl 检查兜底；③ "根目录与 Tauri path API 一致"的断言需要 Tauri，放到 P5（记入推迟事项） |
| 回滚 | revert PR；测试服务名下残留的凭据条目由测试自行清理，必要时手动在凭据管理器中删除 `com.scottsloan.bili23.next.test` |
| 对外推送 | 是（X5） |

### 第 9 项　收尾：复审、文档、报告、看板

分支 `docs/next-p1-report`。

| 项 | 内容 |
|---|---|
| lint 复审 | ADR-004 §5 约定 P1 结束时复审暂时放行的 `must_use_candidate`、`missing_errors_doc`、`missing_panics_doc`：按 P1 的实际代码给出"恢复 / 继续放行"的结论，恢复的项在同一 PR 中修完 |
| 文档 | 每个公开 API 有文档注释，`cargo doc -D warnings` 通过；草案 02 升 v0.3（Q4②③、Q12、W3～W5 的结论）；`porting-ledger.md` 登记全部有意差异（sanitize 2 条，以及 URL 识别中经你确认的改进）；STATUS 第 4 节新增推迟事项（Tauri 路径一致性断言 → P5、弹幕 ASS → P3、风控纯函数 → P2） |
| 报告 | `docs/phases/P1-report.md`：完成了什么、Plan 8.1 验收标准逐项对照（附 CI 运行链接、覆盖率数字、FFmpeg 本机比对结果）、偏离计划的地方（Q1 等）、遗留问题、给 P2 的提示 |
| 看板 | STATUS.md 第 1、2、3、4、6、8 节：P1 改为 ✅；W3～W5 移出第 3 节；第 6 节改写为 P2 的下一步 |
| 对外推送 | 是（X7） |

## 5. 与 Plan 8.1 验收标准的对应

| 验收标准 | 由哪一项保证 | 证据 |
|---|---|---|
| 必须等价的黄金样例 100% 通过 | 第 4、5、6 项；第 1 项的差异登记规则 | CI 测试结果；`golden-diffs.toml` 中只有 `intended` 且经你确认的条目；FFmpeg 本机比对记录。P1 范围内的类别：wbi、sanitize、danmaku、subtitle、chapter、ffmpeg；parse / streams / risk 属于 P2 |
| 命名引擎能表达 2.x 全部内置预设 | 第 2、4 项 | `naming` 样例全部通过 |
| `domain` 不依赖 IO | 第 3 项 | `check-deps` D1；`cargo tree -e normal` |
| 三平台全绿 | 全部 | 每个 PR 的 CI |
| 纯逻辑 crate 覆盖率 ≥ 80% | 第 1 项 | `coverage` job 与 `coverage-gate` 输出 |

## 6. 执行顺序

1. 你确认本清单（含 Q1～Q12、W3～W5）→ 我把 STATUS.md 中 P1 改为"🔄 进行中"，填上会话链接与开始日期（这次改动随 X1 的 PR 一起提交）。
2. 第 1、2 项 → **X1** → **X6**。
3. 第 3 项 → **X2**。
4. 第 4 项 → **X3**。
5. 第 5、6 项 → **X4**。
6. 第 7、8 项 → **X5**。第 4～8 项只依赖第 3 项，互相之间没有依赖，第 3 项合并后可以交替推进，必要时用子代理并行写测试。
7. 第 9 项 → **X7**。

工期：Plan 估算 5～7 周。P0 实际比估算快得多，但 P1 是第一个写业务代码的阶段，工作量主要在命名引擎和格式转换的逐字节对齐上。我按上面的顺序推进，每个 PR 合并时向你报告进度。
