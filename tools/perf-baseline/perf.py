"""
2.22 性能基线（Plan 第 4 节"性能敏感点与启动路径"）。

在 .cache/oracle-<sha>/ 的 2.22 副本上测量，数据目录重定向到 .cache/oracle-appdata/perf-*，
不读写你真实的 2.x 数据目录。用法（任意 Python 均可，脚本会切换到 oracle-venv）：

    python tools/perf-baseline/perf.py all          # 自动测量的全部项目
    python tools/perf-baseline/perf.py startup      # 冷启动
    python tools/perf-baseline/perf.py parse-large  # 1282 集番剧的解析耗时与内存（回放录制）
    python tools/perf-baseline/perf.py completed    # 已完成列表 1 万条记录
    python tools/perf-baseline/perf.py merge        # 1080p 10 分钟音视频合并

结果写到 .cache/perf/results.json。需要登录与真实下载的项目（1600 任务连续 2 小时、
下载吞吐）见同目录 README.md 的手动步骤。
"""

from __future__ import annotations

from pathlib import Path
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
GOLDEN = REPO / "tools" / "golden-export"
sys.path.insert(0, str(GOLDEN))

from golden_export import paths, oracle  # noqa: E402

OUT = paths.CACHE / "perf"
RESULTS = OUT / "results.json"
LARGE_URL = "https://www.bilibili.com/bangumi/play/ss33415"
PERF_RECORDINGS = paths.CACHE / "perf-recordings"
STARTUP_RUNS = 11


def _venv_python() -> str:
    return str(oracle.venv_python())


def _in_venv() -> bool:
    return Path(sys.prefix).resolve() == paths.VENV.resolve()


def _child(args: list[str], env_extra: dict | None = None, timeout=600) -> dict:
    """在 oracle-venv 中运行本脚本的子命令，返回其写出的 JSON。允许生成 .pyc（都在 .cache/ 内）。"""
    result_file = OUT / f"child-{time.time_ns()}.json"
    env = dict(os.environ, **(env_extra or {}))
    env.pop("PYTHONDONTWRITEBYTECODE", None)
    proc = subprocess.run([_venv_python(), str(Path(__file__)), *args, str(result_file)], env=env,
                          timeout=timeout)
    # 子进程测完会立即 os._exit，Qt 的后台线程偶尔在进程拆除时触发访问冲突，退出码因此非零；
    # 结果在退出前已经写好，所以以结果文件为准
    if not result_file.exists():
        raise RuntimeError(f"子进程 {args[0]} 没有写出结果（退出码 {proc.returncode}）")
    data = json.loads(result_file.read_text(encoding="utf-8"))
    result_file.unlink()
    return data


def _save(key: str, value):
    OUT.mkdir(parents=True, exist_ok=True)
    data = json.loads(RESULTS.read_text(encoding="utf-8")) if RESULTS.exists() else {}
    data[key] = value
    data["_environment"] = environment()
    RESULTS.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8", newline="\n")
    print(json.dumps({key: value}, ensure_ascii=False, indent=1))


def environment() -> dict:
    import psutil  # 仅在 oracle-venv 中可用时导入
    info = {
        "os": platform.platform(),
        "cpu": platform.processor(),
        "cpu_count_logical": os.cpu_count(),
        "memory_gb": round(psutil.virtual_memory().total / 2**30, 1),
        "python": platform.python_version(),
        "oracle_sha": oracle.resolve_ref(paths.ORACLE_REF),
    }
    ff = shutil.which("ffmpeg")
    if ff:
        info["ffmpeg"] = subprocess.run([ff, "-version"], capture_output=True, text=True).stdout.splitlines()[0]
    return info


# ---------------------------------------------------------------------------
# 冷启动：进程创建 → 主窗口第一次绘制
# ---------------------------------------------------------------------------
def startup(profile: str = "perf-startup") -> dict:
    runs = []
    for _ in range(STARTUP_RUNS):
        runs.append(_child(["_startup_child", profile]))
        time.sleep(1.0)
    first, rest = runs[0], runs[1:]
    total = [r["first_paint_s"] for r in rest]
    return {
        "method": "进程创建（psutil.create_time）到主窗口第一次 Paint 事件；共 "
                  f"{STARTUP_RUNS} 次，第 1 次单列（含 .pyc 生成与磁盘冷缓存），其余取中位数",
        "profile": profile,
        "first_run_s": first["first_paint_s"],
        "median_s": round(statistics.median(total), 3),
        "min_s": round(min(total), 3),
        "max_s": round(max(total), 3),
        "interpreter_to_import_s_median": round(statistics.median(r["interpreter_s"] for r in rest), 3),
        "rss_mb_median": round(statistics.median(r["rss_mb"] for r in rest), 1),
    }


def _startup_child(profile: str, result_file: str):
    import psutil
    from golden_export import bootstrap
    proc = psutil.Process()
    t_script = time.time()
    os.environ["QT_QPA_PLATFORM"] = "windows" if sys.platform == "win32" else os.environ.get("QT_QPA_PLATFORM", "")
    bootstrap.boot(oracle.current(), profile=profile)

    import main as m
    from PySide6.QtCore import QObject, QEvent, QTimer

    app = m.Application([sys.argv[0]])
    app.setup_app()
    from gui.interface.main_window import MainWindow
    app.window = MainWindow()

    class FirstPaint(QObject):
        def eventFilter(self, obj, ev):
            if ev.type() == QEvent.Type.Paint:
                finish()
            return False

    def finish():
        mem = proc.memory_info()
        Path(result_file).write_text(json.dumps({
            "first_paint_s": round(time.time() - proc.create_time(), 3),
            "interpreter_s": round(t_script - proc.create_time(), 3),
            "rss_mb": round(mem.rss / 2**20, 1),
        }), encoding="utf-8")
        os._exit(0)

    f = FirstPaint()
    app.window.installEventFilter(f)
    QTimer.singleShot(15000, finish)  # 兜底
    app.exec()


# ---------------------------------------------------------------------------
# 大解析：回放 1282 集番剧
# ---------------------------------------------------------------------------
def parse_large() -> dict:
    if not PERF_RECORDINGS.exists():
        r = _child(["_record_large"], timeout=300)
        print("已录制大解析样例：", r)
    r = _child(["_parse_large_child"])
    return {
        "method": f"回放录制的 {LARGE_URL}（名侦探柯南（中配））响应，排除网络因素；"
                  "首次计时包含模块导入，之后 5 次取中位数；内存取进程峰值工作集",
        "episodes": r["episodes"],
        "first_parse_s": r["first"],
        "median_parse_s": r["median"],
        "peak_wset_mb": r["peak_wset_mb"],
        "rss_after_mb": r["rss_after_mb"],
    }


def _record_large(result_file: str):
    from golden_export import net
    net.STORE_ROOT = PERF_RECORDINGS
    from golden_export.session import Session
    s = Session("anon", "record")
    r = s.parse(LARGE_URL)
    Path(result_file).write_text(json.dumps({"errors": r["errors"]}), encoding="utf-8")


def _parse_large_child(result_file: str):
    import psutil
    from golden_export import net
    net.STORE_ROOT = PERF_RECORDINGS
    from golden_export.session import Session
    s = Session("anon", "replay")

    def leaves(n):
        return 1 if not n["children"] else sum(leaves(c) for c in n["children"])

    times, eps = [], 0
    for _ in range(6):
        t = time.perf_counter()
        r = s.parse(LARGE_URL)
        times.append(time.perf_counter() - t)
        eps = leaves(r["tree"])
    mem = psutil.Process().memory_info()
    Path(result_file).write_text(json.dumps({
        "episodes": eps, "first": round(times[0], 3), "median": round(statistics.median(times[1:]), 3),
        "peak_wset_mb": round(getattr(mem, "peak_wset", mem.rss) / 2**20, 1),
        "rss_after_mb": round(mem.rss / 2**20, 1),
    }), encoding="utf-8")


# ---------------------------------------------------------------------------
# 已完成列表 1 万条
# ---------------------------------------------------------------------------
def completed() -> dict:
    r = _child(["_completed_child", "perf-completed-10k"], timeout=900)
    s = startup("perf-completed-10k")
    return {
        "method": "在隔离的 task.db 中写入 10000 条已完成任务；测量第一批（BATCH_SIZE=100）读取、"
                  "全部分批读完的耗时，以及带着这份数据库的冷启动",
        **r,
        "startup_with_10k": {k: s[k] for k in ("first_run_s", "median_s", "min_s", "max_s", "rss_mb_median")},
    }


def _completed_child(profile: str, result_file: str):
    from golden_export import bootstrap
    bootstrap.boot(oracle.current(), profile=profile)
    from util.download.task.manager import task_manager
    from util.download.task.info import TaskInfo
    from util.common.enum import DownloadStatus, DownloadType
    from util.parse.episode.tree import Attribute

    if task_manager.db_manager.count_tasks(completed=True) < 10000:
        batch = []
        for i in range(10000):
            ti = TaskInfo()
            ti.Basic.task_id = f"perf-{i:05d}"
            ti.Basic.show_title = f"性能基线样例标题 {i:05d}"
            ti.Basic.completed_time = 1_700_000_000 + i
            ti.Download.total_size = (i % 997) * 1_048_576
            ti.Download.status = DownloadStatus.COMPLETED
            ti.Download.type = DownloadType.VIDEO | DownloadType.AUDIO
            ti.Episode.attribute = Attribute.VIDEO_BIT
            ti.Episode.uploader = f"UP{i % 50}"
            batch.append(ti)
        t = time.perf_counter()
        task_manager.db_manager.add_tasks(batch, completed=True)
        insert_s = time.perf_counter() - t
    else:
        insert_s = None

    t = time.perf_counter()
    rows = task_manager.query_completed_batch("completed_time", False, 100)
    first_batch = time.perf_counter() - t
    t = time.perf_counter()
    total, after = 0, None
    while True:
        rows = task_manager.query_completed_batch("completed_time", False, 100, after)
        total += len(rows)
        if len(rows) < 100:
            break
        after = rows[-1][:2]
    full = time.perf_counter() - t
    Path(result_file).write_text(json.dumps({
        "rows": total, "insert_10k_s": round(insert_s, 3) if insert_s else None,
        "first_batch_ms": round(first_batch * 1000, 2), "full_scan_s": round(full, 3),
    }), encoding="utf-8")
    os._exit(0)


# ---------------------------------------------------------------------------
# 合并：1080p 10 分钟
# ---------------------------------------------------------------------------
def merge() -> dict:
    r = _child(["_merge_child"], timeout=1800)
    return {"method": "lavfi 合成 1080p25 10 分钟 AVC / HEVC 视频与 AAC / FLAC 音频（fMP4 分片），"
                      "按 2.x 的 merge_video_audio 生成命令并执行 5 次，取中位数；CPU 为 ffmpeg 子进程的用户态 + 内核态时间",
            **r}


def _merge_child(result_file: str):
    import psutil
    from golden_export import bootstrap
    bootstrap.boot(oracle.current(), profile="perf-merge")
    from util.ffmpeg.command import FFmpegCommand

    ff = shutil.which("ffmpeg")
    work = paths.CACHE / "perf" / "merge"
    work.mkdir(parents=True, exist_ok=True)
    frag = ["-movflags", "frag_keyframe+empty_moov+default_base_moof", "-f", "mp4"]
    v = ["-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=25:duration=600"]
    a = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=600"]
    inputs = {
        "v_avc.m4s": [*v, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "50", *frag],
        "v_hevc.m4s": [*v, "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                       "-x265-params", "log-level=error", *frag],
        "a_aac.m4s": [*a, "-c:a", "aac", "-b:a", "192k", *frag],
        "a_flac.m4s": [*a, "-c:a", "flac", "-strict", "-2", *frag],
    }
    for name, args in inputs.items():
        if not (work / name).exists():
            subprocess.run([ff, "-hide_banner", "-loglevel", "error", "-y", *args, str(work / name)], check=True)

    def measure(cmd):
        argv = cmd.build()
        walls, cpus = [], []
        for _ in range(5):
            t = time.perf_counter()
            p = psutil.Popen([ff, "-hide_banner", "-loglevel", "error", *argv[1:]])
            cpu = 0.0
            while p.poll() is None:
                try:
                    ct = p.cpu_times()
                    cpu = ct.user + ct.system
                except psutil.Error:
                    pass
                time.sleep(0.02)
            walls.append(time.perf_counter() - t)
            cpus.append(cpu)
        return {"wall_s_median": round(statistics.median(walls), 3),
                "cpu_s_median": round(statistics.median(cpus), 3),
                "output_mb": round(Path(argv[-1]).stat().st_size / 2**20, 1)}

    res = {
        "sizes_mb": {k: round((work / k).stat().st_size / 2**20, 1) for k in inputs},
        "avc_aac_mp4": measure(FFmpegCommand.merge_video_audio(str(work / "v_avc.m4s"), str(work / "a_aac.m4s"),
                                                               str(work / "o1.mp4"))),
        "hevc_flac_mkv": measure(FFmpegCommand.merge_video_audio(str(work / "v_hevc.m4s"), str(work / "a_flac.m4s"),
                                                                 str(work / "o2.mkv"), hevc=True)),
    }
    Path(result_file).write_text(json.dumps(res), encoding="utf-8")
    os._exit(0)


# ---------------------------------------------------------------------------
# 手动测量的辅助：用隔离的数据目录启动 2.22 GUI；进程资源采样
# ---------------------------------------------------------------------------
def _gui_child(profile: str, _unused: str = ""):
    """正常启动 2.22（数据目录为 .cache/oracle-appdata/<profile>），供手动的长时间测试使用。"""
    from golden_export import bootstrap
    os.environ["QT_QPA_PLATFORM"] = "windows" if sys.platform == "win32" else os.environ.get("QT_QPA_PLATFORM", "")
    bootstrap.boot(oracle.current(), profile=profile)
    sys.modules.pop("util.parse.episode.download_history", None)  # 手动测试需要真实的下载记录
    import main as m
    m._main()


def gui(profile: str = "perf-manual"):
    env = dict(os.environ)
    env.pop("PYTHONDONTWRITEBYTECODE", None)
    p = subprocess.Popen([_venv_python(), str(Path(__file__)), "_gui_child", profile], env=env)
    print(f"已启动 2.22（PID {p.pid}），数据目录：{paths.CACHE / 'oracle-appdata' / profile}")
    print(f"另开一个终端运行：python {Path(__file__)} monitor {p.pid}")
    p.wait()


def _resolve_target(p):
    """Windows 上 venv 的 python.exe 只是启动器，真正运行 2.22 的是它启动的子进程（基础解释器）。
    传入的 PID 是启动器时，改为跟踪那个子进程；否则采到的只是启动器本身（约 10 MB、2 个线程）。"""
    import psutil
    try:
        is_shim = Path(p.exe()).resolve().is_relative_to((paths.VENV / "Scripts").resolve())
    except (psutil.Error, OSError, ValueError):
        return p
    if not is_shim:
        return p
    for _ in range(50):
        kids = [c for c in p.children() if c.name().lower().startswith("python")]
        if kids:
            print(f"PID {p.pid} 是 venv 的启动器，改为跟踪它启动的 2.22 进程 PID {kids[0].pid}")
            return kids[0]
        time.sleep(0.2)
    return p


def _net_recv_bytes() -> int:
    """全系统所有网卡的累计接收字节数（不含环回接口）。下载吞吐按它在两次采样之间的增量计算。"""
    import psutil
    return sum(c.bytes_recv for name, c in psutil.net_io_counters(pernic=True).items()
               if "loopback" not in name.lower())


def monitor(pid: str, interval: str = "10"):
    """每隔 interval 秒记录一次 RSS、峰值工作集（Windows）、句柄数、线程数、CPU，以及全系统的网络接收量，
    写到 .cache/perf/monitor-<pid>.csv。

    `net_recv_mb` 是从开始采样起全系统累计接收的 MB 数，`net_recv_mb_s` 是上一个采样间隔内的平均接收速度
    （MB/s）。这两列统计的是**整台机器**而不是 2.22 进程，测下载吞吐时要关掉其他占用网络的程序。
    """
    import csv
    import psutil
    p = _resolve_target(psutil.Process(int(pid)))
    path = OUT / f"monitor-{p.pid}.csv"
    with open(path, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["elapsed_s", "rss_mb", "peak_wset_mb", "handles", "threads", "cpu_percent", "children",
                    "net_recv_mb", "net_recv_mb_s"])
        t0 = time.time()
        p.cpu_percent()
        net0 = net_prev = _net_recv_bytes()
        t_prev = t0
        while p.is_running():
            try:
                mem = p.memory_info()
                now, net = time.time(), _net_recv_bytes()
                rate = (net - net_prev) / 2**20 / (now - t_prev) if now > t_prev else 0.0
                w.writerow([round(now - t0), round(mem.rss / 2**20, 1),
                            round(getattr(mem, "peak_wset", 0) / 2**20, 1),
                            getattr(p, "num_handles", lambda: -1)(), p.num_threads(),
                            p.cpu_percent(), len(p.children(recursive=True)),
                            round((net - net0) / 2**20, 1), round(rate, 2)])
                f.flush()
                net_prev, t_prev = net, now
            except psutil.NoSuchProcess:
                break
            time.sleep(float(interval))
    print(f"采样结束：{path}")


def monitor_name(name: str = "bili23", interval: str = "2", timeout: str = "600"):
    """等待名为 name 的进程出现（例如 3.x 的 `bili23` / `bili23.exe`，P3 的 1600 任务长测与吞吐对照），
    出现后按 monitor 的方式采样，直到它退出。适合先启动采样、再启动被测程序的场景。"""
    import psutil
    want = {name.lower(), f"{name.lower()}.exe"}
    deadline = time.time() + float(timeout)
    while time.time() < deadline:
        for p in psutil.process_iter(["name"]):
            if (p.info.get("name") or "").lower() in want:
                print(f"找到进程 {p.info['name']}（PID {p.pid}），开始采样")
                monitor(str(p.pid), interval)
                return
        time.sleep(0.2)
    print(f"{timeout} 秒内没有出现名为 {name} 的进程")


# ---------------------------------------------------------------------------
def main(argv):
    if not argv:
        print(__doc__)
        return 2
    cmd = argv[0]
    if cmd.startswith("_"):
        fn = globals()[cmd]
        fn(*argv[1:])
        return 0
    if not _in_venv():
        return subprocess.call([_venv_python(), str(Path(__file__)), *argv])
    OUT.mkdir(parents=True, exist_ok=True)
    if cmd == "gui":
        gui(*argv[1:])
        return 0
    if cmd == "monitor":
        monitor(*argv[1:])
        return 0
    if cmd == "monitor-name":
        monitor_name(*argv[1:])
        return 0
    todo = ["startup", "parse-large", "completed", "merge"] if cmd == "all" else [cmd]
    for t in todo:
        fn = {"startup": startup, "parse-large": parse_large, "completed": completed, "merge": merge}[t]
        _save(t, fn())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
