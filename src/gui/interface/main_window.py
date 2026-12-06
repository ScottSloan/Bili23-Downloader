from PySide6.QtWidgets import QApplication, QWidget, QSizePolicy
from PySide6.QtGui import QIcon, QPixmap
from PySide6.QtCore import Qt, QTimer, QRect, QSize, QEvent

from qfluentwidgets import (
    MSFluentWindow, SystemThemeListener, NavigationItemPosition, FluentIcon, InfoBadge, qrouter, setTheme
)

from util.common.enum import ToastNotificationCategory, WhenClose
from util.common.signal_bus import signal_bus
from util.common.icon import ExtendedFluentIcon
from util.common.config import config
from util.common.runtime import runtime
from util.misc.macos import activate_app, traffic_light_metrics

import logging
import sys

logger = logging.getLogger(__name__)

# 红绿灯与标题栏图标之间的间距
MAC_TRAFFIC_LIGHT_GAP = 14

# 标题栏高度：与 macOS 系统标题栏一致，红绿灯、图标、标题才可能落在同一条中轴线上。
# qfluentwidgets 默认按 Windows 的 48px 排版，红绿灯只占据顶部 28pt 的区域，与图标错开
MAC_TITLE_BAR_HEIGHT = 28

def system_theme_listener_supported() -> bool:
    """
    当前系统能否监听系统主题变化

    qfluentwidgets 的 SystemThemeListener 靠 darkdetect 实现。darkdetect 在导入期按系统选后端，
    认不出的系统退回 _dummy：Windows Server（platform.release() 是 "2025Server" 这类非数字串，
    过不了它的版本判断）、Windows 10 1607 之前、macOS 10.14 之前。_dummy 的 listener 直接
    raise NotImplementedError，监听线程一启动就带着未捕获的异常退出（打包自检在 GitHub 的
    Windows Server runner 上发现）。这些系统本来也跟随不了系统主题，不启动即可
    """
    import darkdetect

    return not darkdetect.listener.__module__.endswith("._dummy")

class MainWindow(MSFluentWindow):
    def __init__(self):
        super().__init__()

        self.resize(950, 600)
        self.setMinimumSize(950, 600)
        self.setWindowTitle("Bili23 Downloader")
        self.setWindowIcon(QIcon(":/bili23/icon/app.svg"))
        self.setObjectName("MainWindow")

        # 红绿灯被摆回左上角后，标题栏里的图标与标题要给它们让位
        if sys.platform == "darwin":
            try:
                self._init_mac_title_bar()
            except Exception:
                # 排布不合适只是观感问题，不能拦住启动
                logger.exception("调整 macOS 标题栏失败")

        self.current_route_key = "ParseInterface"
        self.flyout_initialized = False
        self.initialized = False

        # 最后一次处于普通状态（非最大化、非最小化）时的窗口几何
        self.normal_geometry = None

        # 由托盘菜单、强制更新等入口置位，令 on_close 跳过"关闭时的行为"设置直接退出
        self.force_close = False

        # 设置界面构造耗时约 0.5 秒，且多数启动过程中并不会用到，推迟到首次进入设置页时再创建
        self.setting_interface = None

        self.init_UI()

        self.apply_window_state(show = not config.get(config.silent_start))

        if not config.get(config.silent_start):
            # 窗口要等事件循环转起来才真正上屏，激活推迟到下一轮。静默启动时不抢焦点
            QTimer.singleShot(0, activate_app)

        # 设置鼠标指针为等待状态，直到工具初始化完成
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)

        self.setMicaEffectEnabled(config.get(config.mica_effect))

        QTimer.singleShot(0, self.init_utils)
        
    def init_UI(self):
        from .parse import ParseInterface
        from gui.component.widget.avatar import NavigationLargeAvatarWidget

        self.parse_interface = ParseInterface(self)
        self.parse_btn = self.addSubInterface(self.parse_interface, FluentIcon.SEARCH, self.tr("Parser"), position = NavigationItemPosition.TOP)

        # 先创建导航栏按钮，后续再添加界面
        self.download_btn = self.navigationInterface.addItem(
            "DownloadInterface",
            FluentIcon.DOWNLOAD,
            self.tr("Downloads"),
            selectable = True,
            position = NavigationItemPosition.TOP
        )

        self.download_info_badge = InfoBadge.error("99+", parent = self, target = self.download_btn)
        self.download_info_badge.hide()

        self.favorite_btn = self.navigationInterface.addItem(
            "favorite",
            ExtendedFluentIcon.FAVORITE,
            self.tr("Favorites"),
            onClick = self.show_favorites_flyout_menu,
            selectable = True,
            position = NavigationItemPosition.TOP
        )

        self.about_btn = self.navigationInterface.addItem(
            "about",
            FluentIcon.INFO,
            self.tr("About"),
            onClick = self.on_about_click,
            selectable = False,
            position = NavigationItemPosition.TOP
        )

        self.avatar_widget = NavigationLargeAvatarWidget("", QPixmap(":/bili23/image/noface.jpg"), self)

        self.navigationInterface.addWidget(
            "avatar",
            self.avatar_widget,
            onClick = self.on_avatar_click,
            position = NavigationItemPosition.BOTTOM
        )

        self.setting_btn = self.navigationInterface.addItem(
            "SettingInterface",
            FluentIcon.SETTING,
            self.tr("Settings"),
            selectable = True,
            position = NavigationItemPosition.BOTTOM
        )

        self.connect_signals()

        if config.get(config.stay_on_top):
            self.setStayOnTop(True)

    def init_deferred_ui(self):
        from gui.component.widget.flyout import FavoriteFlyoutWidget
        from gui.component.sys_tray import SystemTrayIcon

        from gui.component.widget.flyout_popup import Flyout

        from .download import DownloadInterface

        self.download_interface = DownloadInterface(self)

        self._addSubInterface(self.download_interface)

        self.system_tray_icon = SystemTrayIcon(self)
        self.system_tray_icon.show()

        signal_bus.toast.sys_show.connect(self.system_tray_icon.show_message)

        self.flyout_widget = FavoriteFlyoutWidget(self)

        self.flyout = Flyout.make(
            view = self.flyout_widget,
            parent = self,
            isDeleteOnClose = False
        )

        self.flyout_widget.closed.connect(self.flyout.fadeOut)
        self.flyout.closed.connect(self.reset_route_key)

    def ensure_setting_interface(self):
        # 首次进入设置页时才构造设置界面
        if self.setting_interface is not None:
            return

        from .setting import SettingInterface

        self.setting_interface = SettingInterface(self)

        self._addSubInterface(self.setting_interface)

        # _addSubInterface 中建立的 clicked -> switchTo 连接对本次点击不生效，此处手动切换一次
        self.switchTo(self.setting_interface)

    def show_proxy_setting(self):
        self.ensure_setting_interface()

        # ensure_setting_interface 只在首次构造时切换，设置页已存在时要自己切过去
        self.switchTo(self.setting_interface)
        self.setting_interface.scroll_to_proxy_card()

    def connect_signals(self):
        # 跟随系统主题切换。该连接原先建立在设置界面中，设置界面改为懒加载后需要提前到此处
        config.themeChanged.connect(setTheme)

        signal_bus.toast.show.connect(self.show_toast_notification)
        signal_bus.toast.show_long_message.connect(self.show_toast_notification_long_message)

        signal_bus.login.update_avatar.connect(self.on_update_avatar)
        signal_bus.download.update_downloading_count.connect(self.update_download_btn_badge_info)
        signal_bus.update.show_dialog.connect(self.show_update_dialog)
        signal_bus.interface.mica_effect_changed.connect(self.setMicaEffectEnabled)

        signal_bus.parse.parse_url.connect(self.on_reparse_task)

        self.parse_btn.clicked.connect(lambda: self.update_route_key("ParseInterface"))
        self.download_btn.clicked.connect(lambda: self.update_route_key("DownloadInterface"))
        self.setting_btn.clicked.connect(lambda: self.update_route_key("SettingInterface"))
        self.setting_btn.clicked.connect(self.ensure_setting_interface)

    def init_utils(self):
        QApplication.processEvents()

        self.init_deferred_ui()

        from util.ffmpeg import init_ffmpeg
        from util.misc.update import Updater

        # 探测 FFmpeg 涉及磁盘 IO，放在首屏之后执行，check_ffmpeg 依赖其结果
        init_ffmpeg()

        # 监听系统主题变化。不支持的系统上不启动，见 system_theme_listener_supported
        if system_theme_listener_supported():
            self.theme_listener = SystemThemeListener(self)
            self.theme_listener.start()

        self.updater = Updater(self)

        signal_bus.update.check.connect(self.updater.request_update)

        # 初始化完成，恢复鼠标指针
        QApplication.restoreOverrideCursor()

        if not config.get(config.accepted_terms):
            QTimer.singleShot(0, self.show_terms_of_use)

            return

        self.run_post_terms_checks()

    def closeEvent(self, e):
        from util.auth.user import user_manager
        from util.download.downloader.manager import downloader_manager
        from util.download.task.manager import task_manager
        from util.thread.async_ import AsyncTask

        if not self.on_close():
            e.ignore()
            return

        # 必须赶在 hide 之前记录，隐藏后窗口的几何信息在部分平台上不再可靠
        self.save_window_state()

        # 隐藏窗口，给用户反馈正在关闭的状态，避免长时间无响应的感觉
        self.hide()

        # 先让后台工作真正停下来，再去等线程退出。分片线程阻塞在 socket 读上，
        # 不关掉会话的话，safe_quit 的等待预算会全部耗在读超时上
        downloader_manager.shutdown()

        # 账号信息的重试定时器必须赶在 safe_quit 之前停掉：它此刻若触发，
        # 会在关停过程中拉起一个新的请求线程，并把结果投递给已经开始析构的主窗口
        user_manager.shutdown()

        # 等待签名密钥的轮询同理：它超时前会不断往线程池里推补取任务
        parse_interface = getattr(self, "parse_interface", None)

        if parse_interface is not None:
            parse_interface.cancel_wbi_wait()

        AsyncTask.safe_quit()

        # 任务状态是异步写入的，退出前等待队列中的写入落盘
        task_manager.shutdown()

        # 主题监听线程阻塞在系统的注册表变更通知上，quit() 唤不醒它。
        # 这里既不强杀也不销毁：terminate() 在 Windows 上会在任意指令处杀死线程，
        # 若当时正持有 CRT 堆锁，之后任何一次 free 都会崩溃；而销毁一个仍在运行的
        # QThread 会让 Qt 直接 qFatal。交给 shutdown_process() 随进程一起回收。
        #
        # 强制更新对话框可能赶在 init_utils 完成之前就要求退出，此时监听器尚未创建
        theme_listener = getattr(self, "theme_listener", None)

        if theme_listener is not None and theme_listener.isRunning():
            theme_listener.quit()
            theme_listener.wait(500)

        super().closeEvent(e)

        # setup_app() 关掉了 quitOnLastWindowClosed：托盘程序不能让 Qt 在"最后一个窗口关闭"时
        # 自行结束事件循环（那会让主窗口不可见时关掉任意无父窗口也把整个进程带走），
        # 于是退出必须由这里显式声明。少了这一句，窗口消失后进程会一直留在后台，
        # shutdown_process() 永远等不到 app.exec() 返回，托盘菜单的"退出"也就失效了
        #
        # 用 exit() 而不是 quit()：Qt 6 的 quit() 会走平台自己的退出流程，macOS 上即
        # [NSApp terminate:]，AppKit 随后在这个 closeEvent 内部直接调用 libc 的 exit()。
        # app.exec() 永远不会返回，shutdown_process() 被整个跳过，C++ 静态析构在主题监听、
        # 数据库写入线程仍然存活时执行 —— 先是 "QThreadStorage: entry N destroyed before
        # end of thread"，运行久了 shiboken 析构绑定表时直接段错误（#477）。
        # exit() 只结束事件循环，退出与否在这里已经决定好了，也不需要 quit() 再发一次
        # QEvent::Quit 去把所有窗口重新关一遍
        if e.isAccepted():
            QApplication.exit(0)

    def resizeEvent(self, e):
        if hasattr(self, "parse_interface"):
            self.parse_interface.adjust_column_width()

        self.track_normal_geometry()

        return super().resizeEvent(e)

    def moveEvent(self, e):
        self.track_normal_geometry()

        return super().moveEvent(e)

    def changeEvent(self, e):
        super().changeEvent(e)

        if e.type() != QEvent.Type.WindowStateChange:
            return

        # 进 / 出全屏要重画标题栏：全屏时由它补画红绿灯，窗口模式交给系统原生按钮
        title_bar = getattr(self, "titleBar", None)

        if title_bar is not None:
            title_bar.update()

    def _init_mac_title_bar(self):
        """
        标题栏改成 macOS 的样子：高度收到系统标题栏的 28pt，标题内容给红绿灯让位

        qfluentwidgets 的标题栏按 Windows 排：48px 高、内容贴左边缘（MSFluentTitleBar 在布局
        最前面插了一段 20px 间距）。红绿灯被摆回左上角后，两者的中轴线差了 9pt 左右 —— 按钮
        只占窗口顶部 28pt 的高度，图标却在 48pt 里居中。所以这里把标题栏高度、以及主布局的上边距
        一起改成 28pt，再把首位间距改写成"三颗按钮总宽 + 间隙"，三者就落回同一条线。

        只改标题栏与内容边距，导航栏、内容区的布局代码不用动。
        """
        metrics = traffic_light_metrics()

        if metrics is None:
            return

        # 换成自带绘制的标题栏：全屏时它在自己身上补画三颗红绿灯。
        # 画在标题栏自己的 paintEvent 里，不改变控件树结构
        from gui.component.widget.mac_title_bar import MacTitleBar

        self.setTitleBar(MacTitleBar(self))

        # MSFluentWindow 是在它自己 new 出来的那个标题栏上设的这两项，
        # 换过实例后要补回，否则标题栏背景不再走样式表
        self.titleBar.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)
        self.titleBar.raise_()

        self.titleBar.setFixedHeight(MAC_TITLE_BAR_HEIGHT)
        self.hBoxLayout.setContentsMargins(0, MAC_TITLE_BAR_HEIGHT, 0, 0)

        left, spacing, width = metrics

        # 第一颗按钮从 left 起，每颗间隔 spacing，最右一颗的右边缘之后就是图标的位置
        inset = int(round(left + spacing * 2 + width + MAC_TRAFFIC_LIGHT_GAP))

        layout = self.titleBar.hBoxLayout
        first_item = layout.itemAt(0)

        if first_item is not None and first_item.spacerItem() is not None:
            first_item.spacerItem().changeSize(
                inset, 0, QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Minimum
            )
        else:
            # 上游哪天不再插那段间距，就自己补一个
            layout.insertSpacing(0, inset)

    def systemTitleBarRect(self, size: QSize) -> QRect:
        """
        红绿灯的落点：左上角的原生位置

        父类实现（qfluentwidgets 的 FluentWindowBase）返回 QRect(width - 75, ...)，三颗按钮
        因此落在窗口右上角。父类的摆放逻辑是把按钮组的中心对齐这个矩形的中心，所以由目标位置
        反推矩形宽度即可：中心取"原生左边距 + 一个间距 + 半个按钮宽"，宽度取 2 × 中心 + 1，
        按钮组就正好从原生左边距起始。

        竖直方向按 28pt 高的系统标题栏居中：父类会把按钮组摆在矩形的正中，而 QRect 的中心
        取整时会少 1px，所以矩形整体下移 1px 补回来，按钮中心才落在 14pt 这条线上。
        """
        metrics = traffic_light_metrics()

        if metrics is None:
            return super().systemTitleBarRect(size)

        left, spacing, width = metrics

        center = int(left + spacing + width // 2)

        return QRect(0, 0 if self.isFullScreen() else 1, center * 2 + 1, size.height())

    def _updateSystemButtonRect(self):
        """
        qframelesswindow 在 macOS 上把红绿灯挪到窗口右上角（见 MSFluentWindow.systemTitleBarRect），
        而且在每次 paintEvent 里都重新摆一遍。

        全屏时 AppKit 会把红绿灯连同系统标题栏一起抽出来，放进随菜单栏下滑的那条悬浮标题栏里，
        并按系统惯例排在左上角。此时两边轮流改写同一组按钮的坐标：系统每次布局把它们放回左边，
        窗口一重绘又被搬到右边，用户看到的就是红绿灯在悬浮标题栏两端来回跳。

        那条悬浮标题栏完全归系统管，全屏期间不再插手。退出全屏时 WindowStateChange 会再走一遍
        父类逻辑，把按钮放回左上角（具体落点由上面的 systemTitleBarRect 决定）。

        这里覆盖的是 qframelesswindow 的私有方法，只在 mac 分支存在，其他平台永远不会被调用。
        上游哪天改了方法名，这个覆盖会静默失效、退回来回跳的老问题，但不会崩溃。
        """
        if self.isFullScreen():
            return

        super()._updateSystemButtonRect()

    def request_exit(self):
        """
        供托盘菜单、强制更新等入口调用，无条件退出程序

        这些入口以前直接 sys.exit()，绕开了 closeEvent 里的收尾工作：
        下载任务不会停止、数据库写入队列不会落盘，而且解释器随后清理全局变量时
        会析构仍在运行的 QThread，把退出变成崩溃。
        """
        self.force_close = True

        self.close()

    def on_close(self):
        if self.force_close:
            return True

        match config.get(config.when_close_window):
            case WhenClose.MINIMIZE:
                # 最小化到托盘后可能长时间不再显示，先把当前几何记下来，
                # 之后从托盘退出时窗口已隐藏，取到的值未必准确
                self.save_window_state()

                self.hide()

                return False

            case WhenClose.ALWAYS_ASK:
                from ..dialog.main_window.exit import ExitDialog

                dialog = ExitDialog(self)

                if dialog.exec():
                    if dialog.exit_checked:
                        return True

                    else:
                        self.save_window_state()

                        self.hide()

                        return False

                else:
                    return False
                
            case WhenClose.EXIT:
                return True

    def on_about_click(self):
        from ..dialog.main_window.about import AboutDialog

        dialog = AboutDialog(self)
        dialog.exec()

    def on_avatar_click(self):
        if not config.get(config.is_login) or runtime.auth.is_expired:
            # 未登录，点击头像显示登录界面
            from ..dialog.login import LoginDialog
            from util.auth.user import user_manager

            dialog = LoginDialog(self)

            if dialog.exec():
                user_manager.get_user_info()
        else:
            # 已登录，点击头像显示用户信息
            from ..component.profile import ProfileCard
            from qfluentwidgets import FlyoutAnimationType

            from ..component.widget.flyout_popup import Flyout

            Flyout.make(
                view = ProfileCard(self),
                target = self.avatar_widget,
                parent = self,
                aniType = FlyoutAnimationType.SLIDE_RIGHT
            )

    def on_update_avatar(self, pixmap: QPixmap | bytes):
        if isinstance(pixmap, bytes):
            avatar_pixmap = QPixmap()
            avatar_pixmap.loadFromData(pixmap)

            pixmap = avatar_pixmap
            runtime.auth.avatar_pixmap = avatar_pixmap

        self.avatar_widget.setAvatar(pixmap)

    def on_reparse_task(self, url: str):
        if self.navigationInterface.currentItem().objectName() != "ParseInterface":
            self.navigationInterface.buttons()[0].click()  # 切换到解析界面

        self.parse_interface.reparse(url)

    def run_post_terms_checks(self) -> None:
        signal_bus.update.check.emit(False)

        if not config.get(config.tutorial_dialog_shown):
            self.show_tutorial_dialog()

            config.set(config.tutorial_dialog_shown, True)

        if not config.get(config.is_login):
            self.show_login_teaching_tip()

        QTimer.singleShot(0, self.check_download_path)
        QTimer.singleShot(0, self.check_ffmpeg)
        QTimer.singleShot(0, self.check_naming_rules_reset)

        signal_bus.emit_pending_signals()

        # 剪贴板补检必须排在这一切之后：走到这里才说明用户已接受使用协议、
        # 界面与信号通路均已就绪，解析过程中发出的提示才不会被丢掉
        QTimer.singleShot(0, self.parse_interface.check_clipboard_on_startup)

    def _get_toast_function(self, category: ToastNotificationCategory):
        from gui.component.widget.info_bar import InfoBar

        match category:
            case ToastNotificationCategory.SUCCESS:
                func = InfoBar.success

            case ToastNotificationCategory.ERROR:
                func = InfoBar.error

            case ToastNotificationCategory.WARNING:
                func = InfoBar.warning

            case ToastNotificationCategory.INFO:
                func = InfoBar.info

        return func

    def show_toast_notification(self, category: ToastNotificationCategory, title: str, content: str):
        from gui.component.widget.info_bar import InfoBarPosition

        func = self._get_toast_function(category)

        func(
            title = title,
            content = content,
            orient = Qt.Orientation.Horizontal,
            isClosable = False,
            duration = 3000,
            position = InfoBarPosition.TOP,
            parent = self
        )

    def show_toast_notification_long_message(self, category: ToastNotificationCategory, title: str, content: str):
        from gui.component.widget.info_bar import InfoBarPosition

        func = self._get_toast_function(category)

        func(
            title = title,
            content = content,
            orient = Qt.Orientation.Vertical,
            isClosable = True,
            duration = 5000,
            position = InfoBarPosition.BOTTOM_RIGHT,
            parent = self,
            contentMaxHeight = 200
        )

    def show_tutorial_dialog(self):
        # 询问用户是否首次使用，建议用户查看文档，充分利用程序功能
        from qfluentwidgets import MessageBox

        dialog = MessageBox(
            title = self.tr("Welcome to Bili23 Downloader"),
            content = self.tr("It is recommended to read the user guide and FAQs when using for the first time, to help you get started quickly and make full use of all features."),
            parent = self
        )
        dialog.yesButton.setText(self.tr("View"))
        dialog.cancelButton.setText(self.tr("Skip"))

        if dialog.exec():
            import webbrowser

            webbrowser.open("https://bili23.scott-sloan.cn/doc/introduction.html")

    def show_login_teaching_tip(self):
        from qfluentwidgets import TeachingTip, TeachingTipTailPosition

        TeachingTip.create(
            target = self.avatar_widget,
            title = self.tr("Log in to your account"),
            content = self.tr("Click the avatar to log in to your Bilibili account. \nDownload functionality will be limited if you're not logged in."),
            icon = FluentIcon.INFO,
            isClosable = True,
            duration = -1,
            tailPosition = TeachingTipTailPosition.LEFT,
            parent = self
        )

    def show_terms_of_use(self):
        from ..dialog.main_window.terms import TermsOfUseDialog

        dialog = TermsOfUseDialog(self)

        if not dialog.exec():
            # 用户不接受使用协议，关闭程序
            self.close()

            logger.warning("用户未接受使用协议，程序已关闭")

            return False

        self.run_post_terms_checks()

        return True
    
    def show_update_dialog(self, info: dict):
        from ..dialog.update import UpdateDialog

        dialog = UpdateDialog(info, self)
        dialog.exec()

    def center_on_screen(self, show = True):
        from PySide6.QtWidgets import QApplication

        desktop = QApplication.screens()[0].availableGeometry()
        w, h = desktop.width(), desktop.height()

        self.move(w // 2 - self.width() // 2, h // 2 - self.height() // 2)

        if show:
            self.initialized = True
            self.show()

    def apply_window_state(self, show = True):
        # 开启窗口状态记忆时恢复上次退出时的大小与位置，否则按默认尺寸居中显示
        state = self.get_saved_window_state()

        if state is None:
            self.resize(950, 600)
            self.center_on_screen(show = show)

            return

        # 用 move + resize 而非 setGeometry：保存时取的是 pos()（窗口框架位置），
        # 两者语义一致，反复保存恢复才不会逐次偏移
        self.move(state.get("x"), state.get("y"))
        self.resize(state.get("width"), state.get("height"))

        if show:
            self.initialized = True

            if state.get("maximized"):
                self.showMaximized()
            else:
                self.show()

    def get_saved_window_state(self):
        # 读取上次保存的窗口状态，未开启记忆或记录不可用时返回 None
        if not config.get(config.remember_window_state):
            return None

        state = config.get(config.window_state)

        if not isinstance(state, dict):
            return None

        try:
            x, y = int(state.get("x", 0)), int(state.get("y", 0))
            width, height = int(state.get("width", 0)), int(state.get("height", 0))

        except (TypeError, ValueError):
            logger.warning("窗口状态记录无效，将使用默认窗口大小和位置")

            return None

        # width 为 0 表示尚无记录；小于最小尺寸的记录同样丢弃
        if width < self.minimumWidth() or height < self.minimumHeight():
            return None

        if not self.is_window_position_visible(x, y, width):
            logger.warning("上次保存的窗口位置不在任何屏幕内，将使用默认窗口位置")

            return None

        return {
            "x": x,
            "y": y,
            "width": width,
            "height": height,
            "maximized": bool(state.get("maximized", False))
        }

    @staticmethod
    def is_window_position_visible(x: int, y: int, width: int):
        # 上次使用的显示器可能已被移除，或分辨率、缩放发生了变化，直接沿用保存的位置会让窗口落到屏幕外。
        # 只要标题栏（顶部 40px）还与某块屏幕的可用区域相交，用户就能把窗口拖回来，即视为可用
        title_bar_rect = QRect(x, y, width, 40)

        return any(screen.availableGeometry().intersects(title_bar_rect) for screen in QApplication.screens())

    def track_normal_geometry(self):
        # 记录窗口处于普通状态时的几何，供最大化状态下退出时取用。
        # 不用 Qt 的 normalGeometry()：它返回的是客户区矩形，与 pos() 取到的框架位置差一圈边框，
        # 「最大化退出 —— 启动恢复」来回几次窗口会逐渐缩小
        if self.isMaximized() or self.isFullScreen() or self.isMinimized():
            return

        self.normal_geometry = QRect(self.pos(), self.size())

    def save_window_state(self):
        if not config.get(config.remember_window_state):
            return

        # 静默启动后从托盘直接退出时窗口从未显示过，此时的几何是构造时的默认值，保存下来会覆盖掉有效记录
        if not self.initialized:
            return

        maximized = self.isMaximized() or self.isFullScreen()

        # 最大化时当前几何是铺满屏幕后的值，改用最后一次普通状态下的几何，
        # 否则下次启动取消最大化会得到一个铺满屏幕的窗口
        rect = self.normal_geometry if maximized else QRect(self.pos(), self.size())

        if rect is None or rect.width() <= 0 or rect.height() <= 0:
            return

        config.set(config.window_state, {
            "x": rect.x(),
            "y": rect.y(),
            "width": rect.width(),
            "height": rect.height(),
            "maximized": maximized
        })

    def update_download_btn_badge_info(self, count: int):
        if self.download_info_badge.isHidden():
            self.download_info_badge.show()

        if count > 99:
            self.download_info_badge.setText("99+")
        elif count == 0:
            self.download_info_badge.hide()
            return
        else:
            self.download_info_badge.setText(str(count))

        self.download_info_badge.adjustSize()

        self.download_info_badge.move(self.download_btn.width() - 4, 111)

    def check_download_path(self):
        from util.common.io.directory import Directory

        download_path = config.get(config.download_path)

        accessible = Directory.ensure_directory_accessible(download_path)

        if not accessible:
            signal_bus.toast.show_long_message.emit(
                ToastNotificationCategory.ERROR,
                self.tr("Download Directory Invalid"),
                self.tr("The current download directory is inaccessible or lacks write permissions. Please reset it.") + f"\n\n{download_path}"
            )

            logger.error("下载目录不可访问或缺少写入权限：%s", download_path)

    def check_ffmpeg(self):
        if runtime.ffmpeg.unavailable:
            signal_bus.toast.show_long_message.emit(
                ToastNotificationCategory.ERROR,
                self.tr("FFmpeg Not Found"),
                self.tr("No FFmpeg executable found. Please ensure FFmpeg is installed and configured correctly.")
            )

    def check_naming_rules_reset(self):
        """
        配置迁移把命名规则重置了

        那是一次销毁用户数据的动作（自建规则与改过的内置规则一并没了），不能只写进
        CHANGELOG 就完事 —— 用户会莫名其妙地发现规则变回默认值，界面上却没有任何解释。
        这是瞬时事件，提示过就把标志清掉
        """
        if not runtime.naming.rules_reset:
            return

        runtime.naming.rules_reset = False

        signal_bus.toast.show_long_message.emit(
            ToastNotificationCategory.WARNING,
            self.tr("Naming Rules Were Reset"),
            self.tr("The built-in naming rules changed in this version, so all of your naming rules have been reset to the defaults. Please set them up again.")
        )

    def show_favorites_flyout_menu(self):
        from qfluentwidgets import FlyoutAnimationType, FlyoutAnimationManager, MessageBox
        from PySide6.QtCore import QPoint

        if not config.get(config.is_login) or runtime.auth.is_expired:
            dialog = MessageBox(
                title = self.tr("Login Required"),
                content = self.tr("Please log in to your account first."),
                parent = self
            )
            dialog.hideCancelButton()
            dialog.exec()

            self.reset_route_key()

            return
        
        if not self.flyout_initialized:
            self.flyout_initialized = True

            # 首次显示时加载数据
            self.flyout_widget.init_flyout()

        self.flyout_widget.adjust_list_widget_width(self.size())
        
        manager = FlyoutAnimationManager.make(
            aniType = FlyoutAnimationType.SLIDE_RIGHT,
            flyout = self.flyout
        )
        target_pos: QPoint = manager.position(self.about_btn)
        target_pos.setY(max(target_pos.y() + 20, 40))

        self.flyout.exec(
            target_pos,
            FlyoutAnimationType.SLIDE_RIGHT
        )

    def update_route_key(self, key: str):
        self.current_route_key = key

    def reset_route_key(self):
        self.navigationInterface.setCurrentItem(self.current_route_key)

    def _activate_window(self):
        if not self.initialized:
            self.apply_window_state(show = True)

        if self.isMinimized():
            self.showNormal()
        else:
            self.show()

        self.raise_()
        self.activateWindow()

        # macOS 上 Qt 的 activateWindow() 只把窗口 order front，不负责让进程本身变成
        # 前台应用，需要额外走一次 NSApp 激活
        activate_app()
    
    def _addSubInterface(self, interface: QWidget):
        interface.setProperty("isStackedTransparent", False)
        self.stackedWidget.addWidget(interface)

        routeKey = interface.objectName()

        self.navigationInterface.items[routeKey].clicked.connect(lambda: self.switchTo(interface))
        
        if self.stackedWidget.count() == 1:
            self.stackedWidget.currentChanged.connect(self._onCurrentInterfaceChanged)
            self.navigationInterface.setCurrentItem(routeKey)
            qrouter.setDefaultRouteKey(self.stackedWidget, routeKey)

        self._updateStackedBackground()
