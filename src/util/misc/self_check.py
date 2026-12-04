"""
打包产物的自检（--self-check）

发布流水线在打完包之后，用随包的启动器带上 --self-check 跑一遍，验证这份产物本身能用：
依赖齐不齐、模块能不能导入、Qt 插件在不在、主窗口造不造得出来、过程中有没有报错。

为什么必须在产物上跑，而不是在仓库里跑测试：三个平台的依赖都来自预编译的静态运行时
（Python-Static），与 requirements.txt 是两份各自维护的清单，测试环境里装的是后者。
运行时少带一个包，测试照样全绿，问题只在用户机器上出现 —— 而且往往不报错：
敏感配置项的钥匙串后端导入失败时按「不可用」处理，静默退回明文保存，界面上毫无异样。

自检走的是真实的启动路径（main.py 的模块级初始化、Application、setup_app、MainWindow），
只在三处偏离：

* Qt 测试模式 —— 配置、日志写到独立目录，开发机上跑也碰不到用户的真实数据；
* 不抢单实例锁 —— 本机已经开着一个实例时，自检不会被当成第二个实例去唤醒它然后退出；
* 无显示环境（CI 的 Linux）改用 offscreen 平台插件。

本模块的顶层只允许导入标准库：prepare() 运行在 main.py 的模块导入期，
那时日志、Qt 测试模式都还没就绪。
"""

from pathlib import Path
import faulthandler
import importlib
import importlib.util
import logging
import os
import shutil
import subprocess
import sys
import threading
import time
import traceback

FLAG = "--self-check"

# 主窗口构造完之后再等这么久才出结果：init_utils 等初始化都排在事件循环里，
# 要让它们真正跑完，其中的报错才收得到
SETTLE_MS = 3000

# 整个自检的时间上限。事件循环被什么东西卡住时，由看门狗线程打印全部线程的栈并结束进程，
# 而不是让流水线干等到作业超时
WATCHDOG_SECONDS = 180

# 写在函数里、按需导入的第三方模块。遍历导入应用模块碰不到它们，必须逐个点名。
# 新增惰性导入的第三方依赖时同步加到这里
LAZY_THIRD_PARTY = {
    "all": [
        "httpx",
        "httpx._utils",
        "verhub_sdk",
        "google.protobuf.json_format",
    ],
    "linux": [
        "jeepney",
        "jeepney.io.blocking",
        "jeepney.wrappers",
        "jeepney.bus_messages",
    ],
    "darwin": [
        # keyring/backend.py 在顶层导入 jaraco.context 与 jaraco.functools，
        # 运行时漏带它们时 import keyring 直接失败
        "keyring",
        "keyring.backends.macOS",
        "AppKit",
    ],
}

# 只能在特定平台上导入的应用模块，其他平台上跳过
PLATFORM_ONLY_MODULES = {}

# Qt 平台插件的文件名片段。只检查文件在不在：CI 的 Linux 没有显示环境，加载不了 xcb
PLATFORM_PLUGINS = {
    "win32": ["qwindows"],
    "linux": ["qxcb", "qwayland", "qoffscreen"],
    "darwin": ["qcocoa"],
}

# 直接跑源码时，这些日志记录器报的错取决于开发环境而不是代码，降为警告：
# util.ffmpeg —— PATH 里没有 FFmpeg 时主窗口初始化会报错（CI 的 runner 上就没有）。
# 打包产物里不降级，那里由「随包 FFmpeg」一项严格检查
SOURCE_ENV_DEPENDENT_LOGGERS = {"util.ffmpeg"}

# 封面缓存以 webp 存进数据库再解码显示，图标是 svg，封面原图多为 jpg / png
REQUIRED_IMAGE_READ = {"jpg", "jpeg", "png", "webp", "svg"}
REQUIRED_IMAGE_WRITE = {"jpg", "png", "webp"}

def requested() -> bool:
    return FLAG in sys.argv

def prepare():
    """
    在 main.py 的模块导入期调用，必须早于日志配置与 util.common.config 的导入

    二者都在导入期就从 AppDataLocation 取路径，晚一步就已经落到用户的真实目录里了
    """
    from PySide6.QtCore import QCoreApplication, QStandardPaths

    # 开发机上直接跑源码时，不往 src 里写 __pycache__；产物里就更不该写
    sys.dont_write_bytecode = True

    # 报告与日志都是中文。打包后的启动器强制 UTF-8 模式，但直接跑源码且输出接到管道时
    # （测试、CI），Windows 上按 cp1252 编码，一打印就 UnicodeEncodeError，连报告都出不来。
    # 必须早于日志配置：StreamHandler 持有的就是这个 sys.stdout 对象
    for stream in (sys.stdout, sys.stderr):
        if stream is not None and hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding = "utf-8", errors = "replace")

    QStandardPaths.setTestModeEnabled(True)

    # 测试模式下 AppDataLocation 是 <AppData>/qttest，与 pytest 共用（见 test/conftest.py）。
    # 下面每次启动都要清空数据目录，测试里调用自检时就会把 pytest 正在用的配置一并删掉，
    # 所以再隔一层：AppDataLocation 会拼上应用名，变成 <AppData>/qttest/self-check。
    # 取路径的只有 main.py 与 config.py 的导入期，setup_app 稍后改回真实应用名时已经取完了
    QCoreApplication.setApplicationName("self-check")

    appdata = Path(QStandardPaths.writableLocation(QStandardPaths.StandardLocation.AppDataLocation))

    # 与 test/conftest.py 同一个安全前提：没隔离成功就不往下跑，更不能去删目录
    if "qttest" not in appdata.as_posix():
        print(f"[self-check] Qt 测试模式未生效，AppDataLocation 仍为 {appdata}，中止", flush = True)

        os._exit(3)

    # 每次都按首次启动来跑：上次留下的配置会让结果取决于跑过几次
    shutil.rmtree(appdata / "Bili23 Downloader", ignore_errors = True)

    # 系统密钥库是整个用户共用的，Qt 测试模式管不到。换一个归属标识，
    # 免得在开发机上跑自检时读写到真实的登录凭据
    import util.common.secret as secret

    secret.SERVICE = "Bili23 Downloader (self-check)"

    # main.py 在 Linux 上默认用 "xcb;wayland"，没有显示环境时两者都起不来
    if sys.platform == "linux" and not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
        os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

class _Collector(logging.Handler):
    """收集自检期间的警告与错误。Qt 的消息由 main.py 的 qt_message_handler 转进日志，一并收到"""

    def __init__(self):
        super().__init__(level = logging.WARNING)

        self.records: list[logging.LogRecord] = []

    def emit(self, record):
        self.records.append(record)

class _Report:
    def __init__(self):
        self.results: list[tuple[str, str, str]] = []
        self.exceptions: list[str] = []

    def add(self, status: str, name: str, detail: str = ""):
        self.results.append((status, name, detail))

    def run(self, name: str, func):
        try:
            detail = func()

        except Exception as e:
            self.add("FAIL", name, "".join(traceback.format_exception_only(e)).strip())

            return

        self.add("PASS", name, detail or "")

def _check_imports(names: list[str]) -> str:
    missing = []

    for name in names:
        try:
            importlib.import_module(name)

        except Exception as e:
            missing.append(f"{name}（{type(e).__name__}: {e}）")

    if missing:
        raise ImportError("无法导入：" + "；".join(missing))

    return f"{len(names)} 个"

APP_PACKAGES = ("gui", "util", "res")

def _list_app_modules() -> list[str]:
    """
    列出应用的全部模块名

    不用 pkgutil.walk_packages：它只认带 __init__.py 的目录，而 util.misc 这类子包是
    命名空间包，整棵子树会被静默跳过。Windows 版的源码嵌在启动器的资源段里，由
    launcher/PyStand.cpp 注入的 _AppFinder 加载，磁盘上没有对应文件 —— 那里直接读
    它的模块表 _mods；其余情况（Linux、macOS 的 script 目录，或直接跑源码）按目录遍历
    """
    for finder in sys.meta_path:
        if isinstance(mods := getattr(finder, "_mods", None), dict):
            return sorted(name for name in mods if name.split(".")[0] in APP_PACKAGES)

    base = Path(importlib.util.find_spec("util").submodule_search_locations[0]).parent

    names = []

    for root in APP_PACKAGES:
        for path in (base / root).rglob("*.py"):
            parts = path.relative_to(base).with_suffix("").parts

            if parts[-1] == "__init__":
                parts = parts[:-1]

            names.append(".".join(parts))

    return sorted(names)

def _check_app_modules() -> str:
    skipped = {name for name, platforms in PLATFORM_ONLY_MODULES.items() if sys.platform not in platforms}
    skipped.add(__name__)

    names = [name for name in _list_app_modules() if name not in skipped]

    failed = []

    for name in names:
        try:
            importlib.import_module(name)

        except Exception as e:
            failed.append(f"{name}（{type(e).__name__}: {e}）")

    if failed:
        raise ImportError("以下模块导入失败：" + "；".join(failed))

    return f"{len(names)} 个模块"

def _check_platform_plugins() -> str:
    from PySide6.QtCore import QLibraryInfo

    directory = Path(QLibraryInfo.path(QLibraryInfo.LibraryPath.PluginsPath)) / "platforms"
    files = [p.name for p in directory.iterdir()] if directory.is_dir() else []

    missing = [name for name in PLATFORM_PLUGINS.get(sys.platform, []) if not any(name in f for f in files)]

    if missing:
        raise FileNotFoundError(f"{directory} 中缺少平台插件：{', '.join(missing)}（现有：{', '.join(files) or '无'}）")

    return ", ".join(sorted(files))

def _check_image_formats() -> str:
    from PySide6.QtGui import QImageReader, QImageWriter

    readable = {bytes(f).decode() for f in QImageReader.supportedImageFormats()}
    writable = {bytes(f).decode() for f in QImageWriter.supportedImageFormats()}

    problems = []

    if missing := REQUIRED_IMAGE_READ - readable:
        problems.append(f"不能读取 {', '.join(sorted(missing))}")

    if missing := REQUIRED_IMAGE_WRITE - writable:
        problems.append(f"不能写入 {', '.join(sorted(missing))}")

    if problems:
        raise RuntimeError("；".join(problems))

    return f"读 {len(readable)} 种 / 写 {len(writable)} 种"

def _check_secret_store(report: _Report):
    import util.common.secret as secret

    if secret.is_supported():
        report.add("PASS", "敏感配置项加密", "")

    elif sys.platform == "linux":
        # CI 的 Linux 没有运行 Secret Service，这里只能确认 jeepney 能导入（见第三方依赖一项），
        # 拿不到服务不算产物的问题
        report.add("WARN", "敏感配置项加密", "未检测到 Secret Service，将以明文保存（无桌面会话时属正常）")

    else:
        report.add("FAIL", "敏感配置项加密", "系统密钥库不可用，登录凭据会以明文保存")

def _check_ssl() -> str:
    from util.network.request import get_ssl_context

    context = get_ssl_context()

    return f"已加载 {len(context.get_ca_certs())} 个 CA 证书"

def _check_sqlite() -> str:
    import sqlite3

    with sqlite3.connect(":memory:") as connection:
        return "SQLite " + connection.execute("select sqlite_version()").fetchone()[0]

def _check_ffmpeg(report: _Report):
    from util.ffmpeg import get_bundle_ffmpeg_path

    path = get_bundle_ffmpeg_path()

    if not path.exists():
        # 直接跑源码时没有 bundle 目录，不算失败；打包产物里必须有
        if getattr(sys, "frozen", False):
            report.add("FAIL", "随包 FFmpeg", f"找不到 {path}")

        else:
            report.add("WARN", "随包 FFmpeg", f"源码运行，没有随包的 FFmpeg（{path}）")

        return

    try:
        result = subprocess.run([str(path), "-hide_banner", "-version"], capture_output = True, text = True, encoding = "utf-8", errors = "replace", timeout = 30)

    except (OSError, subprocess.TimeoutExpired) as e:
        report.add("FAIL", "随包 FFmpeg", f"无法运行 {path}：{e}")

        return

    if result.returncode != 0:
        report.add("FAIL", "随包 FFmpeg", f"{path} 退出码 {result.returncode}：{result.stderr.strip()[:200]}")

        return

    report.add("PASS", "随包 FFmpeg", result.stdout.splitlines()[0] if result.stdout else "")

def _print_report(report: _Report, collector: _Collector) -> int:
    lines = ["", "=" * 20 + " 自检结果 " + "=" * 20]

    for status, name, detail in report.results:
        lines.append(f"[{status}] {name}" + (f"：{detail}" if detail else ""))

    frozen = getattr(sys, "frozen", False)

    def is_error(record: logging.LogRecord) -> bool:
        if record.levelno < logging.ERROR:
            return False

        return frozen or record.name not in SOURCE_ENV_DEPENDENT_LOGGERS

    errors = [r for r in collector.records if is_error(r)]
    warnings = [r for r in collector.records if not is_error(r)]

    for record in errors:
        lines.append(f"[FAIL] 运行期错误日志 {record.name}：{record.getMessage()}")

    for text in report.exceptions:
        lines.append(f"[FAIL] 未捕获的异常：{text}")

    for record in warnings:
        lines.append(f"[WARN] 运行期警告 {record.name}：{record.getMessage()}")

    failed = sum(1 for status, _, _ in report.results if status == "FAIL") + len(errors) + len(report.exceptions)

    lines.append("=" * 50)
    lines.append(f"自检{'失败' if failed else '通过'}：{failed} 项失败，{sum(1 for s, _, _ in report.results if s == 'WARN') + len(warnings)} 条警告")

    print("\n".join(lines), flush = True)

    return 1 if failed else 0

def run(app, terminate):
    """
    在 Application 构造并 setup_app 之后调用。结果出来后由 terminate(退出码) 结束进程，不会返回

    terminate 由 main.py 传入 shutdown_process：主窗口建起来以后总有停不下来的线程
    （主题监听），只能像正常退出那样不给解释器清理的机会
    """
    from PySide6.QtCore import QTimer

    report = _Report()
    collector = _Collector()

    logging.getLogger().addHandler(collector)

    # 槽函数里抛出的异常由 PySide 交给 sys.excepthook，线程里的交给 threading.excepthook，
    # 默认都只是打印到 stderr，进程照常运行 —— 不接管的话自检会把它们漏掉
    def excepthook(exc_type, exc, tb):
        report.exceptions.append("".join(traceback.format_exception(exc_type, exc, tb)).strip())

    sys.excepthook = excepthook
    threading.excepthook = lambda args: excepthook(args.exc_type, args.exc_value, args.exc_traceback)

    def watchdog():
        print(f"[self-check] {WATCHDOG_SECONDS} 秒内没有完成，以下是各线程的栈：", flush = True)

        faulthandler.dump_traceback(all_threads = True)

        terminate(2)

    timer = threading.Timer(WATCHDOG_SECONDS, watchdog)
    timer.daemon = True
    timer.start()

    from PySide6 import __version__ as pyside_version

    print(f"[self-check] Python {sys.version.split()[0]}，PySide6 {pyside_version}，平台 {sys.platform}，"
          f"frozen = {getattr(sys, 'frozen', False)}，Qt 平台插件 {app.platformName()}", flush = True)

    platform_imports = LAZY_THIRD_PARTY["all"] + LAZY_THIRD_PARTY.get(sys.platform, [])

    report.run("第三方依赖（惰性导入）", lambda: _check_imports(platform_imports))
    report.run("应用模块导入", _check_app_modules)
    report.run("Qt 平台插件", _check_platform_plugins)
    report.run("Qt 图片格式", _check_image_formats)
    report.run("SSL 证书", _check_ssl)
    report.run("SQLite", _check_sqlite)

    _check_secret_store(report)
    _check_ffmpeg(report)

    def build_main_window():
        from gui.interface.main_window import MainWindow

        app.window = MainWindow()

        return ""

    report.run("构造主窗口", build_main_window)

    started = time.monotonic()

    def finish():
        # 首次启动会用模态对话框弹出使用协议，这个回调是在那个对话框的事件循环里触发的，
        # 所以直接在这里结束进程，而不是等 app.exec() 返回
        report.add("PASS", "事件循环", f"主窗口初始化后运行 {time.monotonic() - started:.1f} 秒")

        timer.cancel()

        terminate(_print_report(report, collector))

    QTimer.singleShot(SETTLE_MS, finish)

    app.exec()

    # 只有事件循环被意外结束时才会走到这里
    report.add("FAIL", "事件循环", "在自检完成之前就退出了")

    terminate(_print_report(report, collector))
