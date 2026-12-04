"""
未登录时下载前的确认对话框（#544）。

未登录时 playurl 只给到 480P，画质选「自动」时会悄悄降级。界面的三个下载入口
（解析界面的下载按钮、列表右键「作为单个视频下载」、分P对话框）在创建任务前
都经过 confirm_download_without_login()。这里钉住两件事：

* 什么时候该拦 —— 拦多了（已登录、只下附加文件）会变成每次下载都弹一次的噪声；
* 三个按钮各自的结果 —— 尤其是 Esc / 取消不能落到"继续下载"上，
  「不再提示」只在选择"仍然下载"时生效。
"""

from PySide6.QtWidgets import QApplication

import pytest


@pytest.fixture(scope = "module")
def app():
    instance = QApplication.instance() or QApplication([])

    import res.resources_rc   # noqa: F401  图标与样式表由此注册，构造控件时会用到

    return instance


@pytest.fixture
def state(monkeypatch):
    from util.common.config import config
    from util.common.runtime import runtime

    items = [
        config.show_download_without_login_dialog,
        config.is_login,
        config.download_video_stream,
        config.download_audio_stream,
    ]

    saved = [config.get(item) for item in items]

    # 默认置成"该拦"的状态，各用例只改自己关心的那一项
    config.set(config.show_download_without_login_dialog, True)
    config.set(config.is_login, False)
    config.set(config.download_video_stream, True)
    config.set(config.download_audio_stream, True)
    monkeypatch.setattr(runtime.auth, "is_expired", False)

    yield config

    for item, value in zip(items, saved):
        config.set(item, value)


class TestNeedConfirmation:
    def test_not_logged_in(self, state):
        from gui.dialog.misc.download_without_login import need_login_confirmation

        assert need_login_confirmation()

    def test_logged_in(self, state):
        from gui.dialog.misc.download_without_login import need_login_confirmation

        state.set(state.is_login, True)

        assert not need_login_confirmation()

    def test_login_expired(self, state, monkeypatch):
        # is_login 还是 True，但凭据已被判定失效，请求实际上不带登录态
        from gui.dialog.misc.download_without_login import need_login_confirmation
        from util.common.runtime import runtime

        state.set(state.is_login, True)
        monkeypatch.setattr(runtime.auth, "is_expired", True)

        assert need_login_confirmation()

    def test_disabled(self, state):
        from gui.dialog.misc.download_without_login import need_login_confirmation

        state.set(state.show_download_without_login_dialog, False)

        assert not need_login_confirmation()

    def test_additional_files_only(self, state):
        # 只下弹幕、字幕、封面时与登录无关
        from gui.dialog.misc.download_without_login import need_login_confirmation

        state.set(state.download_video_stream, False)
        state.set(state.download_audio_stream, False)

        assert not need_login_confirmation()

    def test_audio_only(self, state):
        # 未登录时音质同样受限
        from gui.dialog.misc.download_without_login import need_login_confirmation

        state.set(state.download_video_stream, False)

        assert need_login_confirmation()


class TestDialogResult:
    @pytest.fixture(autouse = True)
    def parent(self, app):
        from PySide6.QtWidgets import QWidget

        # MessageBoxBase 是盖在父窗口上的遮罩，构造时要读父窗口的尺寸
        self._parent = QWidget()

        yield

        self._parent.deleteLater()

    def make_dialog(self):
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginDialog

        return DownloadWithoutLoginDialog(self._parent)

    def finish(self, dialog, action) -> int:
        """
        触发 action 并等对话框真正结束，返回结果码

        qfluentwidgets 的 MaskDialogBase.done() 先播淡出动画，动画结束才调 QDialog.done()，
        结果码要转一圈事件循环才落地。exec() 下这不成问题；这里没有 exec()，得自己等。
        结果从 finished 信号里取：对话框设置了 WA_DeleteOnClose，结束后对象随时可能被销毁
        """
        from PySide6.QtCore import QEventLoop, QTimer

        codes = []
        loop = QEventLoop()

        dialog.finished.connect(codes.append)
        dialog.finished.connect(loop.quit)

        QTimer.singleShot(3000, loop.quit)

        action()

        if not codes:
            loop.exec()

        assert codes, "对话框没有结束"

        return codes[0]

    def test_download_anyway(self, app, state):
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginResult

        dialog = self.make_dialog()
        assert self.finish(dialog, dialog.download_btn.click) == DownloadWithoutLoginResult.DOWNLOAD
        assert state.get(state.show_download_without_login_dialog)

    def test_download_anyway_never_show(self, app, state):
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginResult

        dialog = self.make_dialog()
        dialog.never_show_check.setChecked(True)
        assert self.finish(dialog, dialog.download_btn.click) == DownloadWithoutLoginResult.DOWNLOAD
        assert not state.get(state.show_download_without_login_dialog)

    def test_login(self, app, state):
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginResult

        dialog = self.make_dialog()
        dialog.never_show_check.setChecked(True)
        assert self.finish(dialog, dialog.yesButton.click) == DownloadWithoutLoginResult.LOGIN
        # 选登录说明用户在意画质，"不再提示"不生效
        assert state.get(state.show_download_without_login_dialog)

    def test_cancel(self, app, state):
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginResult

        dialog = self.make_dialog()
        dialog.never_show_check.setChecked(True)
        assert self.finish(dialog, dialog.cancelButton.click) == DownloadWithoutLoginResult.CANCEL
        assert state.get(state.show_download_without_login_dialog)

    def test_reject_is_cancel(self, app, state):
        # Esc、点遮罩关闭走的都是 reject()，不能被当成"继续下载"
        from gui.dialog.misc.download_without_login import DownloadWithoutLoginResult

        dialog = self.make_dialog()
        assert self.finish(dialog, dialog.reject) == DownloadWithoutLoginResult.CANCEL


class TestConfirm:
    def test_returns_true_without_dialog_when_logged_in(self, app, state, monkeypatch):
        from gui.dialog.misc import download_without_login as module

        state.set(state.is_login, True)

        def fail(*args, **kwargs):
            raise AssertionError("已登录时不应弹出对话框")

        monkeypatch.setattr(module, "DownloadWithoutLoginDialog", fail)

        assert module.confirm_download_without_login(None)

    @pytest.mark.parametrize("result, expected", [(0, False), (2, True)])
    def test_maps_dialog_result(self, app, state, monkeypatch, result, expected):
        from gui.dialog.misc import download_without_login as module

        class FakeDialog:
            def __init__(self, parent = None):
                pass

            def exec(self):
                return result

        monkeypatch.setattr(module, "DownloadWithoutLoginDialog", FakeDialog)

        assert module.confirm_download_without_login(None) is expected
