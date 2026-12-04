from PySide6.QtCore import Qt

from qfluentwidgets import SubtitleLabel, BodyLabel, CheckBox, PushButton

from gui.component.dialog import DialogBase

from util.common.config import config
from util.common.runtime import runtime

from enum import IntEnum

class DownloadWithoutLoginResult(IntEnum):
    # 0 / 1 与 QDialog.Rejected / Accepted 对齐：Esc、点遮罩关闭走的都是 reject()，
    # 必须落在"取消"上，不能误判成"继续下载"
    CANCEL = 0
    LOGIN = 1
    DOWNLOAD = 2

class DownloadWithoutLoginDialog(DialogBase):
    """
    未登录时下载前的确认（#544）

    未登录时 playurl 接口只给到 480P，画质选「自动」时会按可用档位悄悄降级，
    用户往往下完才发现。这里在任务创建前拦一下，给出"去登录 / 仍然下载 / 取消"三个选择。
    """
    def __init__(self, parent = None):
        super().__init__(parent)

        self.init_UI()

    def init_UI(self):
        caption_lab = SubtitleLabel(self.tr("Not Logged In"), self)

        if runtime.auth.is_expired:
            desc = self.tr("Your login has expired. Without logging in, videos can only be downloaded in up to 480P, and audio quality is also limited.")
        else:
            desc = self.tr("You are not logged in. Without logging in, videos can only be downloaded in up to 480P, and audio quality is also limited.")

        desc_lab = BodyLabel(desc, self)
        desc_lab.setWordWrap(True)

        self.never_show_check = CheckBox(self.tr("Don't show this again"), self)

        self.viewLayout.addWidget(caption_lab)
        self.viewLayout.addWidget(desc_lab)
        self.viewLayout.addSpacing(10)
        self.viewLayout.addWidget(self.never_show_check)

        self.widget.setMinimumWidth(420)

        # 主按钮放"登录"而不是"仍然下载"：主按钮默认获得焦点，顺手一个回车
        # 不该落在用户本来想避免的那个结果上
        self.yesButton.setText(self.tr("Log In"))
        self.cancelButton.setText(self.tr("Cancel"))

        self.download_btn = PushButton(self.tr("Download Anyway"), self.buttonGroup)
        self.download_btn.setAttribute(Qt.WidgetAttribute.WA_LayoutUsesWidgetRect)
        self.download_btn.clicked.connect(self.on_download_anyway)

        self.buttonLayout.insertWidget(1, self.download_btn, 1, Qt.AlignmentFlag.AlignVCenter)

    def accept(self):
        # "不再提示"只对"仍然下载"生效：选登录说明用户在意画质，下次仍该提醒；
        # 取消则什么都还没决定
        self.done(DownloadWithoutLoginResult.LOGIN)

    def on_download_anyway(self):
        if self.never_show_check.isChecked():
            config.set(config.show_download_without_login_dialog, False)

        self.done(DownloadWithoutLoginResult.DOWNLOAD)

def need_login_confirmation() -> bool:
    if not config.get(config.show_download_without_login_dialog):
        return False

    if config.get(config.is_login) and not runtime.auth.is_expired:
        return False

    # 只下弹幕、字幕、封面这些附加文件时与登录无关，不必打扰。
    # 界面入口创建任务时不携带音视频流的覆盖项，取的就是这两项全局配置
    return config.get(config.download_video_stream) or config.get(config.download_audio_stream)

def confirm_download_without_login(parent) -> bool:
    """
    未登录时弹出确认，返回是否继续创建下载任务

    选择登录且登录成功时直接返回 True，接着下载：下载地址在任务真正开始时才去请求，
    那时新的登录凭据已经写进配置，拿到的就是登录后的画质，用户不必再点一次下载
    """
    if not need_login_confirmation():
        return True

    result = DownloadWithoutLoginDialog(parent).exec()

    match result:
        case DownloadWithoutLoginResult.DOWNLOAD:
            return True

        case DownloadWithoutLoginResult.LOGIN:
            from gui.dialog.login import LoginDialog
            from util.auth.user import user_manager

            if LoginDialog(parent).exec():
                # 与主窗口点击头像登录后的处理一致，刷新头像与用户名
                user_manager.get_user_info()

                return True

            return False

        case _:
            return False
