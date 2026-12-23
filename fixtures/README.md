# fixtures：测试数据

自 2026-11-30（开发半期审计）起，这里的数据分两类：

| 路径 | 是否入库 | 用途 |
|---|---|---|
| `ffmpeg-inputs/` | 入库 | FFmpeg 产物比对的输入媒体（P3 清单 Q9） |
| `golden/ffmpeg/`、`golden/ffmpeg-diffs.toml` | 入库 | FFmpeg argv 与产物的 2.x 对照；发布前的 `cargo xtask pre-release` 要用 |
| `v3/` | 入库 | 3.x 新增场景的期望值（测试读取，例如 `v3/ffmpeg/source_key.json`） |
| `products/` | 入库 | 3.x 真实产物的流信息记录（P3 B10 的 ffprobe 规范化结果），供人工对照，不被测试读取 |
| `golden/` 的其余类别 | **只留在本地** | 2.x 黄金样例（由 `tools/golden-export` 导出） |
| `api/` | **只留在本地** | 接口录制，供 `ReplayTransport` 回放 |
| `MANIFEST.json`、`COVERAGE.md` | **只留在本地** | golden-export 生成的清单与覆盖率 |

只留在本地的部分已写进 `.gitignore`，`tools/golden-export/` 与 `tools/perf-baseline/` 同样只留在本地。

**2.x 对照基准**：黄金样例自 2026-12-04 起按 v2.22.0 tag（`bef5a5ec`，2.x 的最后一个版本）导出，`MANIFEST.json` 的 `oracle_ref` 记录导出时的基准；此前按开发分支的冻结点 `492b87eb` 导出。两次导出之间只有 `golden/url/`、`golden/cdn/` 有变化，入库的 `golden/ffmpeg/` 逐字节不变（ADR-001 文末"v2.22.0 发布后的注记"）。接口录制 `api/` 不受影响，没有重录。

依赖本地数据的测试在开头写 `bili23_testkit::require_fixtures!(…)`：

- CI 和新克隆中没有这些数据，相应测试**跳过**（输出"跳过：缺少只留在本地的测试数据"）；
- 本地数据齐全时照常运行；
- 想确保一个都不跳过，运行前设置 `BILI23_REQUIRE_FIXTURES=1`，缺数据时测试会失败；发布前运行的 `cargo xtask pre-release` 会自动设置它。
- 这个变量只管本地数据。FFmpeg 产物比对、任务流水线端到端与 CLI 端到端（`apps/cli/tests/e2e.rs`，要开 `dev` feature 运行；没有设 `BILI23_FFMPEG_DIR` 时退回 PATH 中的 FFmpeg）另看 `BILI23_FFMPEG_DIR` 与 `BILI23_REQUIRE_FFMPEG=1`，媒体库真实文件系统测试要 `BILI23_REAL_FS=1` 才运行；阶段收尾与发布前都用 `cargo xtask pre-release`（阶段收尾可加 `--skip-realfs`），它会把这些一起设好。

CI 不运行测试（[ADR-009](../docs/adr/ADR-009-local-tests-and-fixtures.md)），全部测试都在本机运行。

新增的测试如果读 `golden/`（`ffmpeg/` 除外）或 `api/`，也要加上 `require_fixtures!`。

## 在没有本地数据的机器上恢复

只留在本地的数据到 2026-11-30 为止都在 Git 历史里（`d0298a2f` 删除了它们），可以这样恢复（2026-12-23 实际做过）：

1. 从 `d0298a2f^` 取出 `fixtures/` 与 `tools/golden-export/`，只复制没有入库、本地也没有的文件；
2. `golden/url/`、`golden/cdn/` 要按 v2.22.0 重新导出：本仓库就有这个 tag，设 `BILI23_V2_REPO` 为本仓库路径、`BILI23_ORACLE_REF=v2.22.0`。历史里的 `exporters/p3.py` 还在用已经取消的"地区"，要先去掉；`exporters/p1.py` 要补上 `e_bv_adjacent_han`、`e_bv_after_word` 两个用例（输入见 `crates/testkit/golden-diffs.toml`）；
3. 完整导出还会改写另外几类，**不要保留**：`golden/ffmpeg/` 入库，而导出用的是 PATH 中的 FFmpeg；`golden/naming/`、`golden/parse/` 含本机时区，不在 UTC+8 的机器上导出会不同。
