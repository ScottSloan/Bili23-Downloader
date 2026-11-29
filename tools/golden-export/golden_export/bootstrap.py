"""
在 2.22 对照副本中运行的引导代码。必须在导入任何 `util.*` 之前调用 `boot()`。

隔离措施（参考 2.x 的 test/conftest.py）：
1. 把对照副本的 src 放到 sys.path 最前面；
2. 把 Qt 的 AppDataLocation 重定向到 .cache/oracle-appdata（不碰用户真实的 2.x 数据目录）；
3. 把系统密钥库的服务名换掉；
4. 用桩替换会创建 task.db / thumbnail.db 的下载记录模块；
5. 所有 config.set 都带 save=False。
"""

from __future__ import annotations

from pathlib import Path
import os
import sys
import types

from . import paths

_booted = False
APPDATA = paths.CACHE / "oracle-appdata"


def boot(oracle: Path, gui: bool = False, profile: str = "default"):
    """profile 用于区分不同身份的隔离目录（录制时每种身份一个，互不串扰）。"""
    global _booted, APPDATA
    if _booted:
        return
    APPDATA = paths.CACHE / "oracle-appdata" / profile
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    sys.dont_write_bytecode = True

    src = oracle / "src"
    sys.path.insert(0, str(src))

    from PySide6.QtCore import QStandardPaths

    APPDATA.mkdir(parents=True, exist_ok=True)
    QStandardPaths.setTestModeEnabled(True)
    _orig = QStandardPaths.writableLocation

    def _writable(location):
        if location in (QStandardPaths.StandardLocation.AppDataLocation,
                        QStandardPaths.StandardLocation.AppLocalDataLocation,
                        QStandardPaths.StandardLocation.CacheLocation):
            return str(APPDATA)
        return _orig(location)

    QStandardPaths.writableLocation = staticmethod(_writable)
    loc = Path(QStandardPaths.writableLocation(QStandardPaths.StandardLocation.AppDataLocation))
    assert loc.resolve() == APPDATA.resolve(), f"AppData 重定向失败：{loc}"

    if gui:
        from PySide6.QtWidgets import QApplication
        QApplication.instance() or QApplication([])

    import util.common.secret as secret
    secret.SERVICE = "Bili23 Downloader (golden-export)"

    stub = types.ModuleType("util.parse.episode.download_history")
    stub.mark_download_history = lambda *a, **k: None
    sys.modules["util.parse.episode.download_history"] = stub

    from util.common.config import config, config_path
    assert Path(config_path).resolve().is_relative_to(APPDATA.resolve()), config_path

    # wbi 密钥：回放时内容无所谓（请求键会去掉 wts / w_rid），只要长度够
    config.set(config.img_key, "0" * 32, save=False)
    config.set(config.sub_key, "0" * 32, save=False)
    _booted = True
    return config
