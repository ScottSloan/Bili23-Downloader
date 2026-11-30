# perf-baseline：2.22 性能基线

在 2.22 上测量启动、解析、列表、合并等性能指标，作为 3.x 的对照（Plan 第 4 节："都有实测数值，3.x 不能比它差"）。结果报告见 [docs/research/R7-perf-baseline-v2.22.md](../../docs/research/R7-perf-baseline-v2.22.md)。

## 隔离

- 被测的是 `.cache/oracle-<sha>/` 中的 2.22 只读副本（由 `tools/golden-export` 的 `prepare-oracle` 生成），在 `.cache/oracle-venv` 中运行。
- 数据目录重定向到 `.cache/oracle-appdata/perf-*`，**不读写**你真实的 2.x 数据目录 `%APPDATA%\Bili23 Downloader`。
- 允许生成 `.pyc`（都写在 `.cache/` 内），这样更接近 2.x 发行版预编译的情况。

## 自动测量

```sh
python tools/perf-baseline/perf.py all
```

| 子命令 | 测什么 |
|---|---|
| `startup` | 冷启动：从进程创建到主窗口第一次绘制，11 次（第 1 次单列，其余取中位数） |
| `parse-large` | 解析 1282 集番剧（名侦探柯南（中配），`ss33415`）的耗时与峰值内存。回放录制的响应，排除网络因素 |
| `completed` | 已完成列表 1 万条记录：第一批读取、全部分批读完，以及带着这份数据库的冷启动 |
| `merge` | 1080p 10 分钟的 AVC+AAC→MP4 与 HEVC+FLAC→MKV 合并：耗时与 CPU 时间 |

结果写到 `.cache/perf/results.json`。

## 手动测量（需要登录与真实下载）

这两项要用测试账号做真实下载，并且耗时较长，由维护者手动运行。

### 1600 任务连续运行 2 小时（#509 场景）

#509 的场景是**经代理下载**时，隧道握手失败的连接永久占住连接池（porting-ledger 第 19 行），所以这项测试要开着 HTTP 代理跑。结果是 P3 验收"1600 任务连续 2 小时以上不卡、峰值内存不高于 2.22"的 2.22 一侧对照。所有命令都在仓库根目录运行。

**准备**

- 2.22 的隔离副本：`.cache/oracle-venv` 与 `.cache/oracle-<sha>/` 要存在；没有时先在 `tools/golden-export` 下运行 `python -m golden_export prepare-oracle`。
- 磁盘：给下载留 40 GB 以上（最低画质下每个视频约十几到几十 MB）。
- 代理：本机运行一个 HTTP 代理（例如 `127.0.0.1:7890`）。

**步骤**

1. 用隔离的数据目录启动 2.22：`python tools/perf-baseline/perf.py gui perf-1600`。输出中有 PID。数据目录是 `.cache/oracle-appdata/perf-1600`，和你日常使用的 2.x 互不影响。
2. 在这个实例的设置中修改并记下：
   - **下载目录**：单独的文件夹（例如 `D:\perf-1600`），测完整个删除；
   - **代理**："手动"指向本机代理，或"跟随系统"；
   - **默认画质**：最低档，减少流量；
   - 其余保持默认，但要记下同时下载数与合并并行数。

   登录可选：公开投稿的低画质不需要登录。如果登录，用测试账号扫码，不要用主账号（1600 个任务的请求量可能触发风控）。
3. 另开一个终端运行 `python tools/perf-baseline/perf.py monitor <PID>`。它每 10 秒记录一次 RSS、句柄数、线程数、CPU 与子进程数（FFmpeg），写到 `.cache/perf/monitor-<PID>.csv`；2.22 退出后自动停止。
4. 解析一个投稿超过 1600 个的**公开** UP 主空间（不要用他人的私有列表，ADR-000 R6），用按页范围的自动解析（每页 40 个，约 40 页），把全部条目加入下载。记下全部加入完成的时间，2 小时从这一刻算起。
5. 连续运行 2 小时以上，期间记录：
   - 有没有出现**全部任务停住、速度一直为 0**（#509 的症状；2.22 已由 `27bd63cd` 修复，预期不会出现）；
   - 每隔约 30 分钟对几个任务做暂停、继续、删除，记下界面响应快慢与有无卡顿；
   - 有没有任务报错，大致是什么错误。
6. 结束后关闭 2.22（监控随之停止），删除下载目录。把下面这些交给 P3 会话，汇总进 R7 第 3 节：
   - CSV（只含资源数据，没有账号信息）；
   - 开始与结束时间；
   - 代理模式与并发设置；
   - 第 5 步的观察记录。

### 下载吞吐

测单个任务下载时 2.22 能跑到多快，以及下载期间的 CPU 占用。P3 会用同一个视频、同样的网络与 3.x 对照。

**准备**

- 只开这一个 2.22 实例，其他占用网络的程序都关掉：`monitor` 的网络两列统计的是整台机器的接收量。
- **直连，不走代理**；也不要开 TUN 模式的代理或 VPN，否则同一份流量会经过虚拟网卡被重复计算。
- 选一个时长 10 分钟以上、码率高的公开投稿（文件几百 MB 到 1 GB，速度才稳定）。大会员测试账号选 4K 或 1080P 高码率，普通测试账号选 1080P；只选 Web 端本来就能播放的清晰度（ADR-000 R4）。3 次都用同一个视频、同一档画质。
- 先用测速网站测一次带宽并记下，同时注明是有线还是 Wi-Fi。

**步骤**

1. `python tools/perf-baseline/perf.py gui perf-throughput`，在这个实例中用测试账号扫码登录。设置中：
   - 下载目录指向单独的文件夹；
   - 代理设为"禁用"；
   - 不开限速；
   - 其余保持默认，记下分段下载线程数（默认 4）与同时下载数（默认 1）。
2. 另开一个终端运行 `python tools/perf-baseline/perf.py monitor <PID> 2`（每 2 秒采样一次）。CSV 中：
   - `net_recv_mb_s`：每个采样间隔内的平均接收速度（MB/s）；
   - `net_recv_mb`：从开始采样起累计接收的 MB 数；
   - `cpu_percent`：2.22 进程的 CPU 占用。
3. 下载 3 次，每次：
   1. 解析这个视频，只勾选它，开始下载；
   2. 记下开始时间、进度到 100% 开始合并的时间、最终文件大小（合并耗时第 2.4 节已测，不计入）；
   3. 删除任务和文件，下一次提示"已下载过"时选重新下载。

   两次之间隔几十秒，CSV 中就能看出三段明显的下载区间。
4. 关闭实例，监控随之停止。把 CSV、每次的时间与文件大小、视频的 BV 号与画质、测速带宽、分段线程数交给 P3 会话，汇总进 R7：每次的吞吐取下载区间内 `net_recv_mb_s` 的平均值（也可以用文件大小 ÷ 下载时间核对），3 次取中位数，同时给出下载期间的 CPU 占用。

## 3.x 一侧（P3 验收，第 B10 批）

3.x 在 P3 没有 GUI，用开发版 CLI 的 `bili23 dev download` 驱动（P3 清单 Q15）。先构建一次 release 版（含 `dev`），并取得随包 FFmpeg：

```powershell
cargo build --release -p bili23-cli --features dev
$env:BILI23_FFMPEG_DIR = (cargo xtask ffmpeg fetch)
```

### 1600+ 任务经代理连续 2 小时以上（与第 "1600 任务连续运行 2 小时" 节对照）

先开采样（等待 `bili23` 进程出现后每 2 秒采样一次），再在另一个终端启动下载。`--data-dir` 用一个持久目录，中断后用同一目录重新运行即可续传：

```powershell
python tools/perf-baseline/perf.py monitor-name bili23 2
```

```powershell
target/release/bili23 dev download "https://space.bilibili.com/<UP 主 mid>" --load-all 200 --qn 16 --max-tasks 3 --proxy http://127.0.0.1:<端口> --dir .cache/p3-long/out --data-dir .cache/p3-long/data --jsonl > .cache/p3-long/events.jsonl
```

- 判定（P3 清单 Q16 ①）：连续运行 2 小时以上（不满 2 小时就再加一个空间继续跑）；任意 5 分钟窗口内都有任务完成或有字节进账（不停摆）；`monitor` 记录的峰值工作集不高于 457.6 MB（R7 §2.5）；`events.jsonl` 中每个任务的最终状态都出现过；
- 风控（412）会让整个队列按 ADR-003 暂停，长测计时扣除暂停时间并如实记录；
- 结束后删除 `.cache/p3-long/out`（预计 30～60 GB），保留 `events.jsonl` 与 `monitor-*.csv` 做统计。

### 下载吞吐（与第 "下载吞吐" 节交替测量）

与 2.22 在同一时间段交替各测 3 次（2.22 → 3.x → 2.22 → …），同一个视频、大会员测试账号、直连：

```powershell
python tools/perf-baseline/perf.py monitor-name bili23 2
```

```powershell
target/release/bili23 dev download "https://www.bilibili.com/video/BV1R1e4zKEh1" --identity vip --qn 125 --max-tasks 1 --dir .cache/p3-tput/out-1
```

- `--qn 125`（4K HDR 真彩）与 2.22 测量时的画质一致；不带时"自动"会选到账号可用的最高档（8K）。默认的 `--select auto` 只下载链接指向的这一个稿件（它属于一个合集）；
- 判定（Q16 ②）：吞吐中位数不低于 2.22（8.92 MB/s），进程 CPU 不高于 2.22，峰值工作集与 2.22 的 268.6 MB 比较；
- 每次结束后删除输出目录。

### 真实产物比对（P3 清单 Q17）

两边各按同一份清单下载（2.22 用隔离实例手动操作，3.x 用 `dev download`），然后：

```powershell
cargo xtask probe-diff .cache/probe-<日期>/v2 .cache/probe-<日期>/v3 --pairs .cache/probe-<日期>/pairs.toml --report .cache/probe-<日期>/report.md
```

产物与报告都只放在 `.cache/` 下，报告中的差异逐条归类后写进 P3 报告（只写统计与类别）。
