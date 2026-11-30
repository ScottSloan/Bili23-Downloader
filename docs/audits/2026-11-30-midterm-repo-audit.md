# 开发半期仓库审计（2026-11-30，P3 完成、P4 开始前）

> 范围：`next` 分支 @ `1391f94c`（`git pull` 后为最新）。**只读审计**：没有执行 `git rm`、没有修改 `.gitignore`、没有删除文件、没有改写历史，本文件也没有提交。
> 文中【事实】为命令输出，【推断】为据此得出的判断，【提议】为待你批准的动作。

## 0. 统计方法与工具说明

- 【事实】本机没有 tokei、cloc（也没有 scc）。按要求**没有擅自安装**。本报告的行数来自一个临时 Python 脚本（放在系统临时目录，不在仓库中），规则如下：
  - 文件清单：已跟踪用 `git ls-files`；工作区用目录遍历（排除 `.git/`）。
  - 二进制判定：前 8 KB 含 `\0` 即视为二进制，不计行数。
  - 空行：去空白后为空；注释行：Rust/TS/JS 的 `//`、`/* */`，Python/TOML/YAML 的 `#`，Python 的 docstring 只计首行（Python 注释数偏低，不影响结论）；JSON、Markdown、`.snap` 不区分注释，非空行全部记为"代码/内容行"。
  - Rust 测试拆分：
    1. **`tests/` 目录**：路径中含 `tests/` 段的 `.rs`，以及 `crates/testkit/` 整个 crate（只被测试依赖）；
    2. **`#[cfg(test)]` 模块**：在 `src/` 下找 `#[cfg(test)]`，跳过紧随的属性行，从下一个 `mod/fn/impl` 起按花括号配对到块结束，整块计为测试行（去掉字符串字面量和 `//` 注释后再数括号）。`#[cfg(test)] mod x;`、`#[cfg(test)] use …` 这类单行不计块。
    3. 抽查：`crates/api/src/replay.rs` 共 359 行，`#[cfg(test)]` 在第 217 行，脚本算出 143 行 = 359 − 217 + 1，吻合。全仓库 121 个文件含 `#[cfg(test)]`（127 处），`#[test]`/`#[tokio::test]` 约 444 个。
- 【提议】如需与 tokei 对照复核，请批准 `cargo install tokei`（只装到本机 cargo bin，不改仓库）。预计 tokei 的 Rust 代码行会与本文相差 1–2%（它把 doc 注释 `///` 也计为注释，规则与本文一致），对结论无影响。

---

## A. 总览

### A.1 两套口径

| 口径 | 文件数 | 文本总行数 | 总大小 |
|---|---:|---:|---:|
| **git 已跟踪（以此为准）** | **718** | **243,644** | **10,859,837 B（10.36 MiB）** |
| 整个工作区（不含 `.git/`） | 187,474 | 1,497,133 | 95,973,039,671 B（约 89.4 GiB） |
| 　其中 `target/`（已忽略） | 186,732 | 1,248,317 | 95,961,646,724 B |
| 　其中其他已忽略/未跟踪 | 24 | 5,172 | 约 521 KB（见 D.5） |

【推断】工作区的 99.99% 是 `target/` 编译产物，已被 `.gitignore` 正确排除；不在讨论范围内。下文全部按已跟踪口径。

### A.2 按语言（已跟踪）

| 语言 / 类型 | 文件数 | 总行数 | 代码/内容行 | 注释行 | 空行 | 大小 |
|---|---:|---:|---:|---:|---:|---:|
| JSON（fixtures 为主） | 411 | 166,857 | 166,857 | 0 | 0 | 6.45 MiB |
| Rust | 182 | 55,571 | 46,430 | 5,843 | 3,298 | 1.85 MiB |
| Markdown | 41 | 7,806 | 6,171 | — | 1,635 | 851 KB |
| Cargo.lock | 1 | 6,148 | 5,573 | 0 | 575 | 143 KB |
| Python | 21 | 2,893 | 2,301 | 134 | 458 | 124 KB |
| TOML | 28 | 2,003 | 1,526 | 226 | 251 | 64 KB |
| insta 快照 `.snap` | 7 | 792 | 792 | 0 | 0 | 24 KB |
| YAML（工作流） | 2 | 776 | 618 | 61 | 97 | 36 KB |
| 纯文本（LICENSE、chapter.txt） | 2 | 687 | 564 | 0 | 123 | 35 KB |
| 点文件（.gitignore/.gitattributes/.editorconfig） | 3 | 65 | 53 | 0 | 12 | 1 KB |
| ASS 字幕样例 | 2 | 24 | 20 | 0 | 4 | 1 KB |
| HTML（GUI 占位页） | 1 | 22 | 22 | 0 | 0 | 0.5 KB |
| 二进制：媒体样本（m4s/m4a/flv） | 8 | — | — | — | — | 743 KB |
| 二进制：图片（png/ico/icns/jpg） | 9 | — | — | — | — | 79 KB |

### A.3 按顶层目录

| 目录 | 文件数 | 总行数 | 代码/内容行 | 占总行数 |
|---|---:|---:|---:|---:|
| `fixtures/` | 421 | 166,874 | 166,846 | **68.5%** |
| `crates/` | 186 | 52,949 | 44,287 | 21.7% |
| 根目录文件（Cargo.lock、STATUS.md、LICENSE 等 14 个） | 14 | 7,428 | 6,577 | 3.0% |
| `docs/` | 33 | 7,173 | 5,691 | 2.9% |
| `tools/` | 26 | 3,951 | 3,152 | 1.6% |
| `xtask/` | 15 | 3,515 | 2,904 | 1.4% |
| `apps/` | 19 | 959 | 839 | 0.4% |
| `.github/` | 3 | 793 | 629 | 0.3% |
| `.cargo/` | 1 | 2 | 2 | 0.0% |

### A.4 按类别（核心表）

| 类别 | 文件数 | 行数 | 占比 | 大小 |
|---|---:|---:|---:|---:|
| **手写生产源码**：Rust（`crates/*/src`、`apps/*` 的非测试部分） | 140¹ | **32,915** | 13.5% | 约 1.1 MiB |
| 手写生产源码：前端（`apps/gui/shell-web/index.html` 占位页） | 1 | 22 | 0.0% | 0.5 KB |
| 测试：`src/` 内 `#[cfg(test)]` 模块 | （121 个文件内） | 8,833 | 3.6% | — |
| 测试：`tests/` 目录 + `crates/testkit` + insta `.snap` | 39 | 11,561 | 4.7% | 388 KB |
| 工具：xtask、golden-export（Python）、perf-baseline、ffmpeg.lock.toml | 36 | 7,005² | 2.9% | 265 KB |
| 生成文件：`Cargo.lock`、`fixtures/MANIFEST.json`、`fixtures/COVERAGE.md` | 3 | 6,611 | 2.7% | 195 KB |
| 第三方 / vendor | 0 | 0 | 0% | 0 |
| 构建产物 | 0 | 0 | 0% | 0 |
| 文档（docs/、根目录 md、LICENSE、PR 模板） | 39 | 8,203 | 3.4% | 869 KB |
| **数据：接口录制** `fixtures/api/` | 110 | **97,100** | **39.9%** | 2.79 MiB |
| **数据：黄金样例** `fixtures/golden/` | 293 | **69,155** | **28.4%** | 3.60 MiB |
| 数据：其他 fixtures（`products/`、`v3/`、`ffmpeg-inputs/` 中的文本） | 7 | 156 | 0.1% | 5 KB |
| 配置 / CI（Cargo.toml、tauri.conf、deny、xtask 规则、workflows 等） | 34 | 2,083 | 0.9% | 86 KB |
| 二进制 / 媒体 | 16 | — | — | 821 KB |
| **合计** | **718** | **243,644** | 100% | 10.36 MiB |

¹ 这 140 个 `.rs` 文件里同时含生产代码和 `#[cfg(test)]` 模块，行数已拆开。
² 其中 xtask 自身的 `#[cfg(test)]` 643 行。

### A.5 有效手写生产代码

| Rust 部分 | 代码行 | 注释行 | 空行 | 合计 |
|---|---:|---:|---:|---:|
| **生产（crates/*/src + apps，去掉 `#[cfg(test)]`）** | **25,916** | 4,871 | 2,128 | 32,915 |
| `src/` 内 `#[cfg(test)]` | 8,287 | 122 | 424 | 8,833 |
| `tests/` 目录 + testkit | 9,625 | 605 | 539 | 10,769 |
| xtask 非测试 | 2,022 | 226 | 163 | 2,411 |
| xtask `#[cfg(test)]` | 580 | 19 | 44 | 643 |
| **Rust 合计** | 46,430 | 5,843 | 3,298 | 55,571 |

**有效手写生产代码 ≈ 25,938 行**（Rust 生产代码行 25,916 + 前端占位 22；不含注释、空行、测试、工具、生成文件、数据）。
按 crate（生产部分，含注释与空行）：

| crate | 生产行 | `#[cfg(test)]` 行 | `tests/` 行 |
|---|---:|---:|---:|
| `crates/api` | 8,413 | 3,689 | 1,563 |
| `crates/app` | 5,599 | 534 | 2,619 |
| `crates/naming` | 3,595 | 1,472 | 376 |
| `crates/download` | 3,521 | 245 | 1,984 |
| `crates/library` | 3,078 | 336 | 1,068 |
| `crates/domain` | 2,954 | 979 | 121（+ 6 个 .snap） |
| `crates/media` | 2,470 | 881 | 1,137 |
| `crates/store` | 1,488 | 324 | 269（+ 1 个 .snap） |
| `crates/platform` | 1,032 | 339 | 0 |
| `apps/cli` | 747 | 34 | 0 |
| `apps/gui/src-tauri` | 18 | 0 | 0 |
| `crates/testkit`（测试支撑） | — | — | 1,632 |

【推断】测试代码（20,394 行）与生产代码（32,915 行）之比约 0.62，属于正常偏高的测试密度，符合"黄金样例驱动重写"的路线。

---

## B. 10 万行从哪里来

### B.1 行数最多的前 20 个目录

叶子目录（只算目录下的直接文件）：

| 目录 | 文件数 | 行数 | 占比 | 大小 |
|---|---:|---:|---:|---:|
| `fixtures/golden/parse/` | 34 | 38,426 | 15.8% | 1,199 KB |
| `fixtures/api/anon/api.bilibili.com__pgc__view__web__season/` | 3 | 19,486 | 8.0% | 514 KB |
| `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/` | 7 | 18,420 | 7.6% | 490 KB |
| `fixtures/golden/subtitle/` | 31 | 15,117 | 6.2% | 1,162 KB |
| `fixtures/api/normal/api.bilibili.com__pgc__view__web__season/` | 1 | 9,739 | 4.0% | 257 KB |
| `fixtures/api/vip/api.bilibili.com__pgc__view__web__season/` | 1 | 9,739 | 4.0% | 257 KB |
| 根目录 | 14 | 7,428 | 3.0% | 220 KB |
| `crates/app/src/` | 17 | 6,133 | 2.5% | 221 KB |
| `crates/naming/src/` | 15 | 5,067 | 2.1% | 159 KB |
| `crates/api/src/` | 11 | 4,267 | 1.8% | 138 KB |
| `crates/domain/src/` | 15 | 3,933 | 1.6% | 128 KB |
| `crates/download/src/` | 11 | 3,766 | 1.5% | 133 KB |
| `fixtures/api/anon/api.bilibili.com__x__space__wbi__arc__search/` | 2 | 3,608 | 1.5% | 119 KB |
| `fixtures/api/normal/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/` | 1 | 3,488 | 1.4% | 68 KB |
| `fixtures/api/vip/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/` | 1 | 3,488 | 1.4% | 68 KB |
| `crates/library/src/` | 8 | 3,414 | 1.4% | 125 KB |
| `crates/api/src/parse/` | 15 | 3,389 | 1.4% | 124 KB |
| `crates/media/src/` | 13 | 3,351 | 1.4% | 109 KB |
| `fixtures/golden/cdn/` | 17 | 3,235 | 1.3% | 172 KB |
| `xtask/src/` | 10 | 3,054 | 1.3% | 104 KB |

累计口径（含子目录，前 3 级）：`fixtures/` 166,874（68.5%）> `fixtures/api/` 97,100（39.9%）> `fixtures/golden/` 69,155（28.4%）> `crates/` 52,949（21.7%）> `fixtures/api/anon/` 49,855（20.5%）> `fixtures/golden/parse/` 38,426 > `fixtures/api/normal/` 24,944 > `fixtures/api/vip/` 22,301 > `fixtures/golden/subtitle/` 15,117 > `crates/api/` 13,711 > `crates/app/` 8,794 > `docs/` 7,173 > `crates/download/` 5,777 > `crates/naming/` 5,467 > `crates/media/` 4,521 > `crates/library/` 4,509 > `crates/domain/` 4,208 > `tools/` 3,951 > `xtask/` 3,515 > `crates/store/` 2,774。

### B.2 行数最多的前 30 个文件

| # | 行数 | 大小 | 类别 | 文件 |
|---:|---:|---:|---|---|
| 1 | 9,739 | 257 KB | 接口录制 | `fixtures/api/normal/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 2 | 9,739 | 257 KB | 接口录制 | `fixtures/api/vip/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 3 | 9,734 | 257 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__pgc__view__web__season/55a94f6dacf3f0e3.json` |
| 4 | 9,734 | 257 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 5 | 7,574 | 207 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/fdeb81237af33741.json` |
| 6 | 6,148 | 143 KB | 生成（锁文件） | `Cargo.lock` |
| 7–11 | 4,538 ×5 | 148 KB ×5 | 黄金样例 | `fixtures/golden/parse/bangumi_{ep.anon,md.anon,ss.anon,ss.normal,ss.vip}.json` |
| 12 | 4,465 | 118 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/e3e838ea8c9a9c84.json` |
| 13 | 3,699 | 95 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/3b9f903f0f20de7c.json` |
| 14 | 3,494 | 232 KB | 黄金样例 | `fixtures/golden/subtitle/real_video_multi_p.normal.ai-zh.json` |
| 15 | 3,494 | 232 KB | 黄金样例 | `fixtures/golden/subtitle/real_video_multi_p.vip.ai-zh.json` |
| 16 | 3,488 | 68 KB | 接口录制 | `fixtures/api/normal/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/970af9d5d86eab0f.json` |
| 17 | 3,488 | 68 KB | 接口录制 | `fixtures/api/vip/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/970af9d5d86eab0f.json` |
| 18 | 3,442 | 107 KB | 黄金样例 | `fixtures/golden/parse/video_497_multi.anon.json` |
| 19 | 2,165 | 58 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/426af96cc034a2a7.json` |
| 20 | 2,022 | 63 KB | 黄金样例 | `fixtures/golden/parse/video_ugc_season.anon.json` |
| 21 | 1,856 | 62 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__space__wbi__arc__search/ae5bfd05f5e79446.json` |
| 22 | 1,752 | 58 KB | 接口录制 | `fixtures/api/anon/api.bilibili.com__x__space__wbi__arc__search/269e8dd94d44e53e.json` |
| 23 | 1,355 | 37 KB | 接口录制 | `fixtures/api/anon/www.bilibili.com__audio__music-service-c__web__song__of-menu/e7a11c99b0dd8c22.json` |
| 24 | 1,301 | 52 KB | 生产源码 | `crates/app/src/pipeline.rs` |
| 25 | 1,236 | 37 KB | 接口录制 | `fixtures/api/normal/api.bilibili.com__x__v2__history__toview__web/7661d307a80cd01a.json` |
| 26 | 1,178 | 42 KB | 生产源码 | `crates/library/src/lib.rs` |
| 27 | 1,128 | 40 KB | 生产源码 | `crates/download/src/engine.rs` |
| 28 | 1,101 | 28 KB | 生产源码 | `crates/api/src/endpoints.rs` |
| 29 | 1,068 | 33 KB | 测试 | `crates/library/tests/library.rs` |
| 30 | 1,060 | 31 KB | 黄金样例 | `fixtures/golden/parse/festival.anon.json` |

前 30 个文件里 24 个是 fixtures JSON，合计约 10.6 万行（占全部行数的 44%）。

### B.3 单个大文件、重复、生成文件

- 【事实】**JSON 按缩进 1 格逐值换行保存**（golden-export 统一 `json.dumps(..., indent=1)`），一个数组元素、一个键值对各占一行。fixtures 平均每行约 45 字节。因此 **fixtures 的"行数"主要反映的是格式，而不是复杂度**：7.5 MB 的数据被摊成 16.7 万行。
- 【事实】最大的单个文件按字节是 `fixtures/golden/danmaku/real_video_single.anon.json`（900,974 B，只有 17 行，内容是 base64 编码的弹幕 protobuf 分段，被 `crates/api/tests/extras_replay.rs` 逐字节比对）。按行数是 4 份 `pgc/view/web/season` 录制（每份约 9.7k 行，番剧整季的完整响应）。
- 【事实】**多身份副本**：同一个用例在 anon / normal / vip 三种身份下各存一份。
  - `fixtures/golden/`：30 组多身份用例，"除最大一份外"的副本共 **23,114 行**。例如 `subtitle/real_video_multi_p.{normal,vip}.ai-zh.json` 的 diff 只有 4 行；`parse/bangumi_ss.{anon,vip}.json` 的 diff 只有 8 行。
  - `fixtures/api/`：29 组同一请求键的多身份录制，副本共 **36,026 行**；其中 **18 组的 blob 哈希完全相同**（git 只存一份，不增加仓库体积，只增加工作区行数）。
  - 合计约 **5.9 万行**（占 fixtures 的 35%）属于"跨身份的近似或完全重复"。【推断】这是黄金样例方法本身的结果（按身份分别对照 2.x 的输出），不是误提交。
- 【事实】`fixtures/ffmpeg-inputs/part1.flv` 与 `part2.flv` blob 完全相同（各 131 KB），`ffmpeg_products.rs` 用它们测试 concat。
- 【事实】**Rust 代码的复制粘贴很少**：以"连续 8 个非空非注释行、去空白后完全相同、窗口长度 ≥200 字符"为准，全仓库只有 46 个重复窗口，估计涉及不到 400 行：
  - 测试里居多：`crates/app/tests/pipeline.rs` 内部 14 处，`app/tests/media.rs` ↔ `sessions.rs` 8 处，`api/tests/{p3_golden,parse_golden,streams_golden}.rs` 之间 7 处——都是测试夹具的搭建代码；
  - 生产代码里：`crates/api/src/parse/{bangumi,cheese,lesson}.rs` 之间 8 处（三类 PGC/课程解析的分集展开），`api/src/playurl/{mod,urls}.rs` 3 处，`api/src/auth.rs` ↔ `risk/manager.rs` 1 处。【提议】这属于 P4 之后可选的小重构，不是仓库清理项，不列入 E 节。
- 【事实】**没有生成的 Rust 代码**：`git grep -i "@generated|DO NOT EDIT|auto-generated"` 只命中 `Cargo.lock`。生成文件只有 `Cargo.lock`、`fixtures/MANIFEST.json`、`fixtures/COVERAGE.md`（后两者由 `python -m golden_export coverage` 生成，见 `tools/golden-export/README.md:30`），以及测试生成的 7 个 insta 快照。
- 【事实】最大的生产源码文件是 `crates/app/src/pipeline.rs`（1,301 行），没有超过 1,500 行的源文件。

### B.4 排除之后还剩多少

| 口径 | 行数 |
|---|---:|
| 已跟踪总行数 | 243,644 |
| − fixtures（数据 166,411 + 生成清单 463） | 76,770 |
| − 文档 8,203、配置/CI 2,083、Cargo.lock 6,148 | 60,336 |
| − 工具 7,005 | 53,331 |
| − 测试 20,394 | **32,937**（生产源码，含注释与空行） |
| − 注释 4,871、空行 2,128 | **25,938**（有效手写生产代码） |

### B.5 结论：10 万行主要来源

1. **主要来源是测试数据，不是代码**：`fixtures/` 占 166,874 行（**68.5%**），其中接口录制 97,100 行、黄金样例 69,155 行。即便把 fixtures 全部拿掉，仓库也只剩约 7.7 万行，不到 10 万。
2. fixtures 行数被两个因素放大：**缩进格式**（逐值换行，平均每行 45 字节）和**多身份副本**（约 5.9 万行是 anon/normal/vip 之间的近似或完全重复）。按字节计，fixtures 只有 7.5 MB。
3. Rust 代码总计 55,571 行，其中**测试 20,394 行 + 工具 3,054 行**，真正的生产代码 32,915 行，**有效代码 25,938 行**。按 P0～P3 的范围（9 个 crate + CLI 骨架）看属于正常体量，没有发现生成代码、vendor 代码或大段复制粘贴。
4. 其余是文档（8,203）、`Cargo.lock`（6,148）、工具（7,005）、配置/CI（2,083）。

---

## C. 不必要文件检查

检查方法：对 `git ls-files` 的路径做逐段匹配（`(^|/)<名字>(/|$)`）与扩展名匹配；"必要"的判断依据列在"证据"一栏。

| 路径或模式 | 是否被跟踪 | 文件数 | 总大小 | 判断 | 证据 | 建议 |
|---|---|---:|---:|---|---|---|
| `node_modules/` | 否 | 0 | 0 | — | `git ls-files` 无匹配；`.gitignore:11` 已忽略 | 保留现状 |
| `dist/`、`build/`、`out/` | 否 | 0 | 0 | — | 无匹配。但 `release.yml:301,513,638` 会在仓库根写 `dist/`，`.gitignore` 未覆盖 | 补 `.gitignore`（E.P0-1） |
| `target/` | 否 | 0 | 0 | — | `.gitignore:5` `/target/`；工作区 186,732 个文件、约 89 GiB | 保留现状 |
| `bin/`、`obj/` | 否 | 0 | 0 | — | 无匹配 | 保留现状 |
| `coverage/`、`lcov.info`、`*.profraw` | 否 | 0 | 0 | — | 无匹配；覆盖率输出在 `target/llvm-cov.json`（`release.yml:79`） | 预防性补 `.gitignore` |
| `.next/`、`.nuxt/` | 否 | 0 | 0 | — | 无匹配；前端不是 Next/Nuxt | 无需处理 |
| `__pycache__/`、`*.pyc` | 否 | 0 | 0 | — | `.gitignore:14-15`；工作区有 `tools/golden-export/golden_export/__pycache__/`（73 KB）、`_scratch/__pycache__/`，均已忽略 | 保留现状 |
| `.venv/`、`venv/` | 否 | 0 | 0 | — | `.gitignore:16` 只覆盖 `.venv/`，未覆盖 `venv/` | 预防性补 `.gitignore` |
| `.pytest_cache/`、`.mypy_cache/`、`.ruff_cache/` | 否 | 0 | 0 | — | 无匹配；`.gitignore` 未覆盖 | 预防性补 `.gitignore` |
| `.cache/` | 否 | 0 | 0 | — | `.gitignore:8` `/.cache/`；当前为空目录 | 保留现状 |
| 日志 `*.log` | 否 | 0 | 0 | — | 无匹配；`.gitignore` 未覆盖 | 预防性补 `.gitignore` |
| `tmp/`、`temp/`、`*.tmp` | 否 | 0 | 0 | — | 无匹配 | 预防性补 `.gitignore` |
| 备份 `*.bak`、`*.orig`、`*.rej`、`*.swp`、`*~` | 否 | 0 | 0 | — | 无匹配 | 预防性补 `.gitignore` |
| insta 待审快照 `*.snap.new`、`*.pending-snap` | 否 | 0 | 0 | — | 无匹配；`.gitignore` 未覆盖，`cargo insta test` 失败时会在 `tests/snapshots/` 旁生成 | 补 `.gitignore`（E.P0-1） |
| `.DS_Store`、`Thumbs.db` | 否 | 0 | 0 | — | `.gitignore:21-22` | 保留现状 |
| IDE 配置 `.vscode/`、`.idea/` | 否 | 0 | 0 | — | `.gitignore:19-20` | 保留现状 |
| `.claude/settings.local.json` | 否 | 0 | 0 | — | 只被**你个人的**全局忽略文件覆盖（`~/.config/git/ignore:1`）；仓库 `.gitignore` 未覆盖，其他贡献者可能误提交 | 补 `.gitignore`（E.P0-1） |
| 压缩包 `*.zip/*.tar/*.gz/*.7z/*.rar` | 否 | 0 | 0 | — | 无匹配 | 无需处理 |
| 可执行/库 `*.exe/*.dll/*.so/*.dylib/*.pdb` | 否 | 0 | 0 | — | 无匹配；`apps/gui/src-tauri/binaries/` 下的 sidecar exe 已被 `.gitignore:31` 忽略 | 保留现状 |
| 凭据 `*.cookie`、`cookies*.txt`、`.env*` | 否 | 0 | 0 | — | `.gitignore:25-28`；`git grep -i "SESSDATA\|bili_jct\|DedeUserID\|buvid3\|refresh_token\|access_key" -- fixtures` 无命中 | 保留现状 |
| 图片 `apps/gui/src-tauri/icons/*`（png×5、ico、icns） | **是** | 7 | 78 KB | 必要 | `tauri.conf.json` 打包图标 | 保留 |
| 图片 `fixtures/ffmpeg-inputs/cover.{png,jpg}` | **是** | 2 | 1 KB | 必要 | `ffmpeg_products.rs` 的封面嵌入用例 | 保留 |
| 媒体 `fixtures/ffmpeg-inputs/*.m4s/*.m4a/*.flv` | **是** | 8 | 743 KB | 必要 | P3 清单 Q9 决定入库；`crates/media/tests/ffmpeg_products.rs` 读取；`release.yml` 的 `ffmpeg-products` 端到端测试使用；`.gitattributes:10-12` 已标 binary | 保留 |
| 　其中 `part2.flv`（与 `part1.flv` 字节相同） | **是** | 1 | 131 KB | 需确认 | 同一 blob `1c2bd143…`，git 只存一份 | 见 E.P1-1 |
| 数据 `fixtures/api/**`（接口录制） | **是** | 110 | 2.79 MiB | 必要 | `crates/api/src/replay.rs:115-140` 按身份目录整体建索引；`replay.rs:245` 校验文件名与请求摘要一致；`app/tests/{pipeline,sessions,media}.rs`、`api/tests/*_replay.rs` 回放 | 保留 |
| 　其中多身份同键副本 | **是** | 29 组 | — | 需确认 | 18 组完全相同，11 组近似 | 见 E.P1-3 |
| 数据 `fixtures/golden/**`（黄金样例） | **是** | 293 | 3.60 MiB | 必要 | `crates/testkit/src/lib.rs:106` 按类别 `read_dir` 读取；15 个类别都能在测试中找到读取点（如 parse→`api/tests/golden.rs:126`、naming→`naming/tests/golden.rs:169`、ffmpeg→`media/tests/ffmpeg_products.rs:604`、danmaku/subtitle→`api/tests/extras_replay.rs:59,105`、cdn/stream_select/parse_interactive→`api/tests/p3_golden.rs`） | 保留 |
| 　其中多身份近似副本 | **是** | 30 组 | — | 需确认 | 见 B.3 | 见 E.P1-2 |
| `fixtures/golden/ffmpeg-diffs.toml`、`crates/testkit/golden-diffs.toml` | **是** | 2 | 约 6 KB | 必要 | 已知差异登记（`ffmpeg_products.rs:373`） | 保留 |
| `fixtures/products/*.json`、`fixtures/v3/ffmpeg/source_key.json` | **是** | 3 | 4 KB | 必要 | 3.x 新增场景的期望（`ffmpeg_products.rs:489`） | 保留 |
| 生成：`fixtures/MANIFEST.json`、`fixtures/COVERAGE.md` | **是** | 2 | 52 KB | 需确认（建议保留） | 由 `golden_export coverage` 生成（`coverage.py:94`），记录对照基准 `492b87eb` 与每个文件的 SHA-256；Rust 测试不读取 | 见 E.P1-4 |
| 生成：`Cargo.lock` | **是** | 1 | 143 KB | 必要 | 二进制应用的 workspace 必须锁版本；CI 用 `--locked`（`release.yml:79`） | 保留 |
| 生成：insta `*.snap` | **是** | 7 | 24 KB | 必要 | insta 约定入库；`domain/tests/contract_snapshots.rs`、`store/tests/config_store.rs` | 保留 |
| 生成代码（Rust） | 否 | 0 | 0 | — | 无 `@generated` 标记；`apps/gui/src-tauri/gen/`（317 KB）已被 `.gitignore:35` 忽略 | 保留现状 |
| `vendor/`、`third_party/` | 否 | 0 | 0 | — | 无匹配；没有 `[patch]` 指向本地路径的 vendored crate | 无需处理 |
| `tools/golden-export/`（Python） | **是** | 23 | 134 KB | 必要 | 重新生成 fixtures 的唯一工具（ADR-001 脱敏规则在 `redact.py`） | 保留 |
| `tools/perf-baseline/` | **是** | 2 | 29 KB | 需确认（建议保留） | P3 推迟的长测仍要用它（`STATUS.md:97`；`crates/app/tests/perf.rs:7`） | 见 E.P1-5 |
| `_scratch/` | 否 | 0 | 0 | — | `.gitignore:2`；工作区 10 个文件 29 KB | 保留现状 |
| `LICENSE`（35 KB）、`docs/research/R1-field-dictionary.md`（81 KB） | **是** | 2 | 116 KB | 必要 | 许可证与调研产出物 | 保留 |

【结论】**没有发现被误跟踪的构建产物、依赖、缓存、日志、临时文件、vendor 代码或凭据**。被跟踪的二进制只有 16 个（图标与 FFmpeg 测试媒体，共 821 KB），都有明确用途。

---

## D. 大文件与历史

### D.1 已跟踪文件中最大的前 30 个（按字节）

| # | 大小 | 行数 | 文件 |
|---:|---:|---:|---|
| 1 | 900,974 | 17 | `fixtures/golden/danmaku/real_video_single.anon.json` |
| 2 | 263,124 | 9,739 | `fixtures/api/vip/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 3 | 263,112 | 9,739 | `fixtures/api/normal/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 4 | 263,027 | 9,734 | `fixtures/api/anon/api.bilibili.com__pgc__view__web__season/7b1e00561957a794.json` |
| 5 | 263,024 | 9,734 | `fixtures/api/anon/api.bilibili.com__pgc__view__web__season/55a94f6dacf3f0e3.json` |
| 6 | 237,710 | 3,494 | `fixtures/golden/subtitle/real_video_multi_p.normal.ai-zh.json` |
| 7 | 237,707 | 3,494 | `fixtures/golden/subtitle/real_video_multi_p.vip.ai-zh.json` |
| 8 | 218,154 | 17 | `fixtures/api/anon/api.bilibili.com__x__v2__dm__wbi__web__seg.so/7e63d22cbe8a7090.json` |
| 9 | 212,197 | 7,574 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/fdeb81237af33741.json` |
| 10 | 169,204 | — | `fixtures/ffmpeg-inputs/a_ec3.m4s` |
| 11 | 151,371 | 4,538 | `fixtures/golden/parse/bangumi_md.anon.json` |
| 12 | 151,357 | 4,538 | `fixtures/golden/parse/bangumi_ss.normal.json` |
| 13 | 151,353 | 4,538 | `fixtures/golden/parse/bangumi_ss.anon.json` |
| 14 | 151,351 | 4,538 | `fixtures/golden/parse/bangumi_ss.vip.json` |
| 15 | 151,346 | 4,538 | `fixtures/golden/parse/bangumi_ep.anon.json` |
| 16 | 146,921 | 6,148 | `Cargo.lock` |
| 17 | 134,302 | — | `fixtures/ffmpeg-inputs/part1.flv` |
| 18 | 134,302 | — | `fixtures/ffmpeg-inputs/part2.flv` |
| 19 | 120,581 | 4,465 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/e3e838ea8c9a9c84.json` |
| 20 | 113,677 | — | `fixtures/ffmpeg-inputs/v_avc.m4s` |
| 21 | 109,400 | 3,442 | `fixtures/golden/parse/video_497_multi.anon.json` |
| 22 | 97,653 | 3,699 | `fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view/3b9f903f0f20de7c.json` |
| 23 | 82,827 | 636 | `docs/research/R1-field-dictionary.md` |
| 24 | 77,020 | 775 | `docs/00-refactor-research-plan.md` |
| 25 | 70,587 | — | `fixtures/ffmpeg-inputs/v_hevc.m4s` |
| 26 | 69,973 | 3,488 | `fixtures/api/normal/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/970af9d5d86eab0f.json` |
| 27 | 69,973 | 3,488 | `fixtures/api/vip/aisubtitle.hdslb.com__bfs__ai_subtitle__prod__…/970af9d5d86eab0f.json` |
| 28 | 65,324 | 13 | `fixtures/api/anon/www.bilibili.com__festival__2022bnj/84e7018f14cc5fd4.json` |
| 29 | 64,654 | 2,022 | `fixtures/golden/parse/video_ugc_season.anon.json` |
| 30 | 63,226 | 1,856 | `fixtures/api/anon/api.bilibili.com__x__space__wbi__arc__search/ae5bfd05f5e79446.json` |

【推断】没有超过 1 MB 的已跟踪文件；最大的 900 KB 文件在 pack 中压缩后约 256 KB。不需要 Git LFS。

### D.2 `.git` 大小与 `git count-objects -vH`

```text
$ du -sh .git
39M     .git

$ git count-objects -vH
count: 2201
size: 6.38 MiB
in-pack: 22738
packs: 2
size-pack: 26.72 MiB
prune-packable: 162
garbage: 0
size-garbage: 0 bytes
```

【推断】有 2,201 个松散对象（6.38 MiB）和 162 个可清理的重复松散对象，属于日常提交积累，`git gc` 可以收拢；这是本地维护，不影响远端，也不在本次清理范围内。

### D.3 历史中的大文件：区分 `next` 与整个仓库

| 口径 | 提交数 | blob 数 | 未压缩合计 | 磁盘（压缩后）合计 |
|---|---:|---:|---:|---:|
| `next` 可达（`git rev-list --objects next`） | 48 | 1,019 | 16.0 MB | **4.99 MB** |
| 全部 refs（`--all`，含 2.x 的 main、classic、refactor/quality-baseline 与 75 个 tag） | 1,660 | 11,494 | 307.4 MB | 30.2 MB |
| 只属于 2.x 的 blob | — | 10,475 | 291.4 MB | **25.3 MB** |

- 【事实】`next` 是 orphan 分支：`git merge-base origin/next origin/main` 无结果，根提交 `426d687d`。
- 【事实】**`next` 历史中没有"已删除但仍留在历史里"的文件**：`next` 历史中出现过的全部路径都还在当前 HEAD 中（`comm -23` 结果为 0）。`next` 历史中最大的 blob 就是 D.1 中当前仍在使用的 fixtures，其次是 `Cargo.lock` 的 10 余个历史版本（每版约 145 KB，压缩后约 40 KB）。
- 【事实】整个仓库最大的历史 blob 都属于 2.x，不在 `next` 中：

| 未压缩 | 压缩后 | 路径（2.x 历史） |
|---:|---:|---|
| 5,949,966 | 2,483,693 | `aria2c.exe` |
| 4,462,080 | 1,891,337 | `aria2c.exe`（另一版本） |
| 1,429,315 | 685,841 | `src/static/graph.html`（共 8 个版本，其余多为增量） |
| 1,409,385 | 593,978 | `src/static/viz-standalone.js` |
| 887,233 | 887,055 | `assets/play.png` |
| 725,050 / 721,128 / 716,876 | 115,566 / 126,635 / 203,127 | `src/res/resources_rc.py`（3 个版本） |

【推断】克隆仓库时 2.x 历史贡献约 25 MB 压缩对象，其中 `aria2c.exe` 两个版本约 4.4 MB。按 CLAUDE.md "2.x 仓库只读、不改动 2.x"的约束，这部分**不应在 3.x 工作中改写**，只作记录（E.P2-1）。

### D.4 `.gitignore` 是否缺少常见规则

现有规则（`.gitignore` 共 35 行）已覆盖：`/_scratch/`、`/target/`、`/.cache/`、`node_modules/`、`__pycache__/`、`*.py[cod]`、`.venv/`、`.vscode/`、`.idea/`、`.DS_Store`、`Thumbs.db`、凭据（`*.cookie`、`cookies*.txt`、`.env`、`.env.*`）、Tauri 的 `binaries/`、`legal/`、`gen/`。

缺少的规则（`git check-ignore --no-index` 逐个验证，均未命中仓库 `.gitignore`）：

| 缺少的规则 | 风险来源 | 优先级 |
|---|---|---|
| `/dist/`、`/downloaded/`、`/verification.tsv` | `release.yml:301,513,638,658,666` 在仓库根写这些产物；本地复现发布步骤时会留下 | 高 |
| `*.snap.new`、`*.pending-snap` | insta 断言失败时生成的待审快照 | 高 |
| `.claude/settings.local.json` | 目前只靠你个人的全局忽略文件；仓库根已有 `.claude/` 目录 | 高 |
| `*.log`、`*.tmp`、`*.bak`、`*.orig`、`*.rej`、`*.swp`、`*~` | 通用临时/备份文件 | 中 |
| `venv/`、`.pytest_cache/`、`.mypy_cache/`、`.ruff_cache/` | golden-export 是 Python 工具 | 中 |
| `*.profraw`、`lcov.info`、`/coverage/` | `cargo llvm-cov` 的其他输出方式 | 低 |
| `apps/gui/**/dist/` | P5 前端构建产物（Vite 默认输出 `dist/`） | 低（P5 前补即可） |

### D.5 `git status --ignored`

```text
!! _scratch/
!! apps/gui/src-tauri/binaries/
!! apps/gui/src-tauri/gen/
!! target/
!! tools/golden-export/golden_export/__pycache__/
```

【事实】没有未跟踪（`??`）文件；被忽略的只有以上 5 项：`target/`（约 89 GiB）、`apps/gui/src-tauri/gen/`（317 KB）、`apps/gui/src-tauri/binaries/`（136 KB，一个 CLI sidecar exe）、`tools/golden-export/golden_export/__pycache__/`（73 KB）、`_scratch/`（50 KB）。`.cache/` 与 `.claude/` 为空目录。【推断】忽略规则工作正常，没有大量游离的未跟踪产物。`target/` 的体积可以用 `cargo clean` 回收（本地操作，与仓库无关）。

---

## E. 清理计划（全部为草案，均未执行）

### P0：明确不必要、可安全处理 —— **1 项**

【事实】**没有需要 `git rm --cached` 停止跟踪的文件**。唯一的 P0 项是预防性地补全 `.gitignore`，不涉及删除任何已跟踪文件。

**P0-1 补全 `.gitignore`**（风险：无；影响：只阻止今后误提交）

```diff
 # Rust
 /target/
+# cargo llvm-cov 的其他输出方式
+*.profraw
+lcov.info
+/coverage/
+
+# insta 待审快照
+*.snap.new
+*.pending-snap
+
+# 发布流程在仓库根留下的产物（release.yml）
+/dist/
+/downloaded/
+/verification.tsv

 # Python
 __pycache__/
 *.py[cod]
 .venv/
+venv/
+.pytest_cache/
+.mypy_cache/
+.ruff_cache/

 # 编辑器与系统
 .vscode/
 .idea/
 .DS_Store
 Thumbs.db
+*.swp
+*~
+
+# 日志、临时与备份文件
+*.log
+*.tmp
+*.bak
+*.orig
+*.rej
+
+# Claude Code 的本地设置（项目级 .claude/ 中可共享的文件仍可入库）
+.claude/settings.local.json
```

命令草案（**不要执行，待批准**）：

```powershell
# 1. 按上面的 diff 编辑 .gitignore 后，确认没有任何已跟踪文件被新规则命中（应无输出）
git ls-files -ci --exclude-standard
# 2. 在 P4 分支上提交（遵循"每阶段一个 PR"，随 P4 的 PR 一起推送）
git add .gitignore
git commit -m "🙈 chore: 补全 .gitignore（insta 待审快照、发布产物、日志与 Python 缓存）"
```

### P1：需要确认是否为运行时/测试依赖 —— **5 项**（建议均为"保留"）

| # | 对象 | 现状与证据 | 选项 | 建议 |
|---|---|---|---|---|
| P1-1 | `fixtures/ffmpeg-inputs/part2.flv` | 与 `part1.flv` 字节相同（blob `1c2bd143…`）；`ffmpeg_products.rs:43-44,190,207,254` 用两者测 concat；git 只存一份，**仓库体积 0 增量**，只多占 131 KB 工作区 | A. 保留；B. 删除 part2，测试中复制 part1 | **保留**（收益几乎为零，还要改测试与 2.x 导出器对照） |
| P1-2 | `fixtures/golden/` 的多身份近似副本（30 组，23,114 行） | 2.x 在不同身份下的输出，测试逐身份对照；pack 中靠增量压缩，磁盘成本很小 | A. 保留；B. 改 golden-export 与 testkit，只存"基准 + 差异" | **保留**（属于测试设计，改动面大；只影响行数统计） |
| P1-3 | `fixtures/api/` 的多身份同键录制（29 组，36,026 行；18 组完全相同） | `ReplayTransport::open` 按身份目录建索引（`replay.rs:115-140`），缺一份即回放失败；完全相同的 18 组 git 只存一份 | A. 保留；B. 回放时按 anon 回落共享 | **保留**（B 会削弱"按身份回放"的隔离性） |
| P1-4 | `fixtures/MANIFEST.json`、`fixtures/COVERAGE.md`（生成文件） | 由 `golden_export coverage` 生成；记录对照基准 `492b87eb`、工具版本与每个 fixture 的 SHA-256，是 fixtures 来源的凭证；Rust 测试不读 | A. 保留；B. 停止跟踪，改为发布时生成 | **保留**（溯源价值高于 52 KB 的成本） |
| P1-5 | `tools/perf-baseline/`（`perf.py` + README） | 只在 2.22 上运行；但 P3 推迟的"1600+ 任务 2 小时长测"仍按它的 README"3.x 一侧"执行（`STATUS.md:97`） | A. 保留；B. 长测有结论后归档到 docs | **保留**，至少到该推迟项关闭 |

如果你对某项选 B，命令草案（**不要执行**）：

```powershell
# P1-1 选 B：先改 ffmpeg_products.rs 在临时目录复制 part1.flv 为 part2.flv，再：
git rm fixtures/ffmpeg-inputs/part2.flv
# P1-4 选 B：先在 .gitignore 加 /fixtures/MANIFEST.json 与 /fixtures/COVERAGE.md，再：
git rm --cached fixtures/MANIFEST.json fixtures/COVERAGE.md
# P1-2、P1-3 选 B：需要先改 golden-export 与 testkit 的格式，不是单条命令能完成的，应作为单独的设计任务
```

### P2：历史中的大文件（需要改写历史，**禁止自动执行**）—— **1 项**

| # | 对象 | 证据 | 建议 |
|---|---|---|---|
| — | `next` 自身的历史 | 48 个提交、1,019 个 blob、压缩后 4.99 MB；历史中没有已删除的文件，最大的 blob 都是当前仍在用的 fixtures | **无需处理** |
| P2-1 | 2.x 历史中的 `aria2c.exe`（2 版）、`src/static/graph.html`（8 版）、`src/static/viz-standalone.js`、`assets/play.png`、`src/res/resources_rc.py`（3 版） | 只属于 2.x 的 blob 共 10,475 个、压缩后 25.3 MB，以上几项约 7 MB | **不建议执行**：改写会影响 2.x 的 `main`、`classic` 和 75 个 tag，违反 CLAUDE.md"2.x 只读、不改动 2.x"；所有协作者都要重新克隆 |

命令草案（**禁止自动执行**；仅供记录，执行前需另行决策并全员通知）：

```powershell
# 仅当未来决定瘦身整个仓库时才考虑；需要 git-filter-repo，且必须在全新的镜像克隆中操作
git clone --mirror https://github.com/ScottSloan/Bili23-Downloader.git bili23-mirror.git
cd bili23-mirror.git
git filter-repo --invert-paths --path aria2c.exe --path src/static/graph.html --path src/static/viz-standalone.js --path assets/play.png
# 之后需要强推所有分支与 tag（git push --force --mirror），并让所有协作者重新克隆
```

【提议】与其改写历史，不如让只需要 3.x 的协作者使用单分支克隆，代价可降到约 5 MB：

```powershell
git clone --single-branch --branch next --no-tags https://github.com/ScottSloan/Bili23-Downloader.git
```

---

## 附：复现命令

```powershell
git ls-files | Measure-Object                       # 已跟踪文件数
git count-objects -vH                               # 对象统计
git status --ignored --porcelain                    # 忽略与未跟踪
git rev-list --objects next | git cat-file --batch-check='%(objecttype) %(objectname) %(objectsize) %(objectsize:disk) %(rest)'
git ls-files -s | Sort-Object { ($_ -split '\s+')[1] }   # 查完全相同的 blob
```

行数统计脚本没有入库；如需复核，请批准安装 tokei 后运行 `tokei --files --sort lines`（tokei 默认读取 `.gitignore`，与"已跟踪"口径基本一致）。

---

## F. 执行记录（2026-11-30，经你批准）

| 项 | 结果 |
|---|---|
| P0-1 补全 `.gitignore` | 已执行。新增 insta 待审快照、llvm-cov 输出、发布流程在仓库根的产物、Python 缓存、日志 / 临时 / 备份文件、`.claude/settings.local.json` 等规则；`git ls-files -ci --exclude-standard` 无输出 |
| 清理 `target/` | 已执行 `cargo clean`：删除 186,698 个文件，释放 89.4 GiB。清理前把 P3 会话留在 `target/p3-scripts/` 的一次性脚本与日志（34 个文件，283 KB）移到了已忽略的 `_scratch/p3-scripts/` |
| P1-2、P1-3、P1-4、P1-5 改判：停止跟踪 | 你决定黄金样例、接口录制、golden-export、perf-baseline 只留在本地。`git rm --cached` 了 410 个文件（`fixtures/api/` 110、`fixtures/golden/` 除 `ffmpeg/` 外的 273、`MANIFEST.json`、`COVERAGE.md`、`tools/golden-export/` 23、`tools/perf-baseline/` 2），本地文件全部保留，并写入 `.gitignore`。仍入库：`fixtures/ffmpeg-inputs/`、`fixtures/golden/ffmpeg/`、`fixtures/golden/ffmpeg-diffs.toml`、`fixtures/products/`、`fixtures/v3/`、`tools/ffmpeg.lock.toml`（发布构建与 `ffmpeg-products` 端到端测试要用） |
| 测试改为缺数据即跳过 | `bili23-testkit` 新增 `fixtures_present` 与 `require_fixtures!`；32 个读本地数据的测试在开头调用它。设置 `BILI23_REQUIRE_FIXTURES=1` 时缺数据改为失败 |
| xtask | `check-compliance` 跳过本地不存在的文件的集中登记（否则 CI 中 `redact.py` 的登记会被判为陈旧）；`smoke` 在缺少 golden-export 时给出明确提示 |
| 文档 | 新增 `fixtures/README.md`；CONTRIBUTING.md 第 7、8 节与 CLAUDE.md 的测试约定同步更新 |
| docs/ 过程文档 | 你决定开发期保留，3.0 正式版发布前停止跟踪 STATUS、phases、research、design、Plan、porting-ledger，只保留 ADR 与 `ffmpeg-components.md`（后者被 `crates/media/src/components.rs:12` 的 `include_str!` 编译进程序，必须入库）。已记入 STATUS.md 第 4 节 |
| CI 与发布流程（你的后续决定，ADR-009） | CI 只做静态检查：`ci.yml` 三平台作业去掉 `cargo nextest`（clippy `--all-targets`、文档、musl 检查保留；作业名 `test (…)` 不变，仍是分支保护的必需检查）；`release.yml` 删除构建前的 `coverage`、`ffmpeg-products`、`library-realfs` 三个作业，构建只依赖 `version`。新增 `cargo xtask pre-release`，发布前在本机一次跑完：组件核对、全量测试与覆盖率门槛（`BILI23_REQUIRE_FIXTURES=1`、`BILI23_REQUIRE_FFMPEG=1`）、CLI 与 GUI 的测试、媒体库真实文件系统（可用 `--skip-realfs` 跳过）。CLAUDE.md、CONTRIBUTING.md、STATUS.md、`fixtures/README.md` 与相关注释同步修改；ADR-005 标注 §3 第 5 条被取代 |
| 验证 | 模拟克隆（只含会推送的文件）中：check-deps、check-compliance、check-endpoints 通过，全量测试 435 个通过（依赖本地数据的测试跳过），覆盖率门槛通过；fmt 与 clippy 首轮发现 3 处问题（`smoke.rs` 格式、两处宏写在函数内 `use` 之前、一个测试超过 100 行），修正后在本仓库中 fmt、check-deps、check-compliance、check-endpoints、cargo-deny、clippy（含 `bili23 dev`）、`cargo doc -D warnings` 全部通过。本仓库中设置 `BILI23_REQUIRE_FIXTURES=1` 运行全量测试：435 个通过，没有跳过；覆盖率门槛通过（api 98.3%、app 85.2% 等）。`cargo xtask pre-release` 已编译并通过 clippy，没有完整运行过（会跑全量测试并往回收站放测试文件，留到发布前再运行） |
| 提交 | 按你的决定在分支 `chore/midterm-audit` 上提交，单独提 PR 合入 `next`。已推送的数据仍留在 Git 历史中，按审计建议暂不改写历史（内容已脱敏，无凭据；改写需要强推受保护分支，且 PR 引用仍会保留旧对象） |
