# golden-export：2.22 黄金样例导出工具

ADR-001 规定，3.x 在"必须等价"的类别上要与 2.22 的行为一致。本工具从 2.22 导出这些类别的黄金样例，放到 `fixtures/`，供 3.x 的测试与差分工具读取。

## 只读原则

- 2.x 代码通过 `git archive <ref>` 解包到 `.cache/oracle-<sha>/`。这一步只读取 2.x 仓库的对象库，**不写 2.x 仓库的任何文件**（包括 `.git`）。解包前后会比对 2.x 仓库的 HEAD、工作区状态、worktree 列表和 stash，有任何不一致就停止。
- Python 环境在 `.cache/oracle-venv/` 中按 2.x 的 `requirements.txt` 单独建立，不复用 2.x 的 `.venv`。
- 运行 2.x 代码时：
  - Qt 的 AppDataLocation 重定向到 `.cache/oracle-appdata/<profile>/`，不会碰你真实的 2.x 数据目录；
  - 系统密钥库的服务名换成 `Bili23 Downloader (golden-export)`；
  - 会创建 task.db 的下载记录模块换成桩；
  - 不生成字节码（`-B`）。
- 对照基准默认是 `492b87eb`，可用环境变量 `BILI23_ORACLE_REF` 覆盖。v2.22.0 发布后改为 tag（STATUS E1）。

## 用法

```sh
cd tools/golden-export
python -m golden_export prepare-oracle          # 解包 2.22 代码并建立环境（首次约需下载 PySide6）
python -m golden_export cred set test-normal    # 录入测试账号 Cookie（隐藏输入，只存系统凭据库）
python -m golden_export cred set test-vip
python -m golden_export cred show
python -m golden_export record --identity anon  # 联网录制：anon / normal / vip
python -m golden_export export                  # 回放录制，导出全部黄金样例（不联网）
python -m golden_export export --only url,naming  # 只导出指定的纯函数类别（不回放录制）
python -m golden_export verify                  # 脱敏与体积复查
python -m golden_export fetch missing.jsonl --identity anon  # 按请求清单补录 3.x 独有的请求（P2）
# 公共选项（P2 真实冒烟用，输出不进仓库）：--samples smoke.toml --store .cache/smoke-<日期>/api --out .cache/smoke-<日期>/golden
python -m golden_export coverage                # 覆盖率报告，生成 fixtures/COVERAGE.md 与 MANIFEST.json
```

需要 2.x 代码的命令会自动切换到 `.cache/oracle-venv` 的解释器执行。

## 目录

| 路径 | 内容 |
|---|---|
| `samples.toml` | 样例清单：链接、类型、用哪些身份录制、是否录制取流与附加内容 |
| `fixtures/api/<身份>/<主机__路径>/<键摘要>.json` | 脱敏后的接口录制。请求键去掉了 wts、w_rid、dm_img_* 等每次都会变的参数 |
| `fixtures/golden/<类别>/<样例>.json` | 黄金样例：`{category, case, compare, input, output, notes}` |
| `fixtures/COVERAGE.md` | 覆盖率与缺口 |
| `fixtures/MANIFEST.json` | 对照基准、工具版本、每个文件的 SHA-256 |

`compare` 字段的取值：`exact` 表示 3.x 必须逐字节一致；`format` 表示只比对格式，例如依赖 Python 随机数序列的生成器。

## 类别（ADR-001 必须等价）

| 类别 | 来源 |
|---|---|
| `parse` | 13 类链接，回放录制的接口响应，跑 2.x 的 ParseWorker，得到规范化的树（episode_id 按出现顺序编号） |
| `streams` | 5 种取流接口，跑 2.x 的 Previewer，得到可用画质、编码、音质（不含 URL） |
| `wbi` | `enc_wbi`，使用虚构的密钥和固定时间戳 |
| `risk` | buvid_fp、bili_ticket 的 HMAC、ExClimbWuzhi 请求体、_uuid / b_lsid 的格式 |
| `sanitize` | 文件名清洗与路径规范化 |
| `danmaku` | protobuf → XML / JSON（合成数据与真实录制） |
| `subtitle` | srt / lrc / txt / json / ass（合成数据与真实录制） |
| `chapter` | view_points → ffmetadata |
| `ffmpeg` | 用 lavfi 合成输入，按 2.x 的各合并场景生成产物，导出 ffprobe 规范化结果 |

P1 新增的辅助类别（`exporters/p1.py`，P1 执行清单第 2 项）：

| 类别 | 来源 |
|---|---|
| `url` | 链接 → 解析类型（`url_pattern.py` 按顺序取首个命中）；另附各 parser 中不发请求的 ID 提取结果 `ids_reference`（仅参考） |
| `naming` | 12 条内置预设 + "以单视频下载"规则在 2.x 预览样本（单个 / 分P / 合集）下的渲染结果；2.x 命名测试中的用例。时间变量按导出机器本地时区渲染，偏移记在 `input.tz_offset_seconds` |

## 脱敏

脱敏规则见 `golden_export/redact.py`：
- 不保存请求头和 Cookie；
- 测试账号的 mid 替换为占位符；
- nav、spi、GenWebTicket 等接口的个人与设备字段替换为占位符；
- 客户端 IP 相关字段替换为占位符；
- CDN 地址和字幕地址的查询串整体替换；
- 活动页 HTML 只保留 `__INITIAL_STATE__` 一段。

`verify` 会独立复查一遍；凭据库中如果有测试账号，还会检查它们的 mid 有没有残留。

## 测试账号凭据

保存在 Windows 凭据管理器中，目标名为 `bili23-next-dev:test-normal` 和 `bili23-next-dev:test-vip`。不进仓库，不进 CI，不写日志。**不要把 Cookie 发到聊天、issue 或 PR 中。**
