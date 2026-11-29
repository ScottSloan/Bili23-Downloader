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

1. 用隔离的数据目录启动 2.22：`python tools/perf-baseline/perf.py gui perf-1600`。在这个实例中扫码登录测试账号；它的数据和你日常使用的 2.x 互不影响。
2. 另开一个终端，运行 `python tools/perf-baseline/perf.py monitor <PID>`（PID 在上一步的输出里）。它每 10 秒记录一次 RSS、句柄数、线程数、CPU，写到 `.cache/perf/monitor-<PID>.csv`。
3. 解析一个 1600 集以上的列表（例如大型收藏夹或番剧合集），全部加入下载。画质选最低档以减少流量。
4. 连续运行 2 小时，期间观察界面是否卡顿，并记下任务列表操作（暂停、继续、删除）的响应情况。
5. 结束后把 CSV 交给 P0/P3 会话，汇总进 R7。

### 下载吞吐

1. 同样用 `gui` 子命令启动，登录后选一个大会员 4K 或 1080P 高码率的视频，单任务下载。
2. 记录 2.x 界面显示的平均速度，并用 `monitor` 记录 CPU。测 3 次，取中位数，同时注明当时的网络环境（带宽、是否走代理）。
