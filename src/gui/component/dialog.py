from PySide6.QtWidgets import QVBoxLayout, QHBoxLayout, QWidget, QApplication
from PySide6.QtCore import Qt, QEventLoop, QSize
from PySide6.QtGui import QIcon

from qfluentwidgets import (
    MessageBoxBase, FluentWidgetTitleBar, PrimaryPushButton, PushButton, FluentWidget as _FluentWidget,
    PopUpAniStackedWidget, InfoBar, InfoBarPosition, MessageBox as _MessageBox
)
from .widget.pivot import PivotItem, Pivot
from .widget.scroll import ScrollArea

from util.common.enum import ToastNotificationCategory
from util.common.style_sheet import StyleSheet
from util.common.config import config

import sys

class Base:
    def __init__(self):
        self.esc_close = True

    def set_esc_close(self, enable: bool):
        """
        设置是否允许通过按下 Esc 键来关闭对话框。
        """
        self.esc_close = enable

    def enable_delete_on_close(self):
        """
        设置对话框在关闭时自动删除自身，释放资源。
        """
        self.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose, True)

    def show_top_toast_message(self, category: ToastNotificationCategory, title: str, message: str):
        match category:
            case ToastNotificationCategory.INFO:
                func = InfoBar.info

            case ToastNotificationCategory.SUCCESS:
                func = InfoBar.success

            case ToastNotificationCategory.WARNING:
                func = InfoBar.warning

            case ToastNotificationCategory.ERROR:
                func = InfoBar.error

        func(
            title = title,
            content = message,
            isClosable = False,
            duration = 3000,
            position = InfoBarPosition.TOP,
            parent = self
        )

class DialogBase(Base, MessageBoxBase):
    """
    DialogBase 在原 MessageBoxBase 的基础上，添加以下功能：
    1.连接了 accepted 和 rejected 信号到 on_dialog_close 方法，使得在对话框被接受或拒绝时都能执行一些清理操作。
    2.提供 show_top_toast_message 方法，可以在对话框顶部显示一个 Toast 消息，方便在对话框内进行提示信息的展示。
    """
    def __init__(self, parent = None):
        Base.__init__(self)
        MessageBoxBase.__init__(self, parent)

        self.accepted.connect(self.on_dialog_close)
        self.rejected.connect(self.on_dialog_close)

        self.enable_delete_on_close()
        self._setup_stay_on_top()

    def on_dialog_close(self):
        """
        on_close 在对话框关闭时被调用，可以在这里执行一些清理操作。
        """
        pass

    def keyPressEvent(self, event):
        if event.key() == Qt.Key.Key_Escape and not self.esc_close:
            event.ignore()
        else:
            super().keyPressEvent(event)

    def _setup_stay_on_top(self):
        # 使对话框保持在所有窗口之上，确保用户注意到它。
        if config.get(config.stay_on_top):
            self.setWindowFlag(Qt.WindowType.WindowStaysOnTopHint, True)

class FluentWidget(_FluentWidget):
    def __init__(self, parent_window, parent = None):
        super().__init__(parent)

        self.parent_window = parent_window

    def _init_common(self):
        self.setWindowIcon(QIcon(":/bili23/icon/app.svg"))

        self.setMicaEffectEnabled(config.get(config.mica_effect))
        self.setStayOnTop(config.get(config.stay_on_top))

    def showEvent(self, event):
        parent_rect = self.parent_window.geometry()

        new_left = parent_rect.left() + (parent_rect.width() - self.size().width()) // 2
        new_top = parent_rect.top() + (parent_rect.height() - self.size().height()) // 2

        self.move(new_left, new_top)

        super().showEvent(event)

class FluentDialogBase(Base, _FluentWidget):
    """
    通过 FluentWidget 实现的模态对话框基类，提供了 Fluent 风格的标题栏和窗口效果。
    """
    def __init__(self, size: QSize, parent = None):
        Base.__init__(self)
        _FluentWidget.__init__(self, parent)

        self._make_toplevel()

        self._size = size
        self._setup_title_bar()

        self.setMicaEffectEnabled(config.get(config.mica_effect))
        self.setWindowModality(Qt.WindowModality.ApplicationModal)
        self._setup_stay_on_top()

        self._event_loop = None
        self._result = False

    def _make_toplevel(self):
        """
        把带 parent 构造出来的对话框还原成顶层窗口。

        窗口是不是独立的窗口由窗口标志里的窗口类型决定：类型为 Qt::Widget 就是主窗口里
        的一块控件，只有 Qt::Window / Qt::Dialog 才是顶层窗口。而带 parent 构造的 QWidget
        默认拿到的是前者。

        qfluentwidgets 只在 Win11（build >= 22000）上换成自己那套 FramelessWindow（底下是
        qframelesswindow 的 AcrylicWindow）；Win10 与 Linux、macOS 走的都是 qframelesswindow
        的 FramelessWindow，那些 updateFrameless() 只把 Qt::FramelessWindowHint OR 进现有
        标志 —— 该标志落在 WindowType_Mask（0xFF）之外，改不动窗口类型。于是对话框在这
        三个平台上成了嵌在主窗口里的子控件：没有标题栏、拖不动、超出主窗口的部分被裁掉。

        这里补上 Qt::Window。parent 保留不动，Qt 会把它记作 transient parent，
        lastWindowClosed() 的判定依旧不认这个对话框（见 TopNavigationDialogBase）。

        Win11 那条路反过来，问题不在"补不上"而在"会被抹掉"，由 setWindowFlags() 兜住，
        详见那里的说明。
        """
        self.setWindowFlag(Qt.WindowType.Window, True)

        # 改窗口类型会让 Qt 销毁并重建原生窗口（setWindowFlags 内部走的是 setParent），
        # 各平台 _initFrameless() 里做过的无边框处理随之落在旧窗口上 —— Win10 丢掉 DWM
        # 阴影与窗口动画，macOS 重新长出系统标题栏。按各平台自己的实现再跑一遍即可；
        # 窗口标志本来就没变时（Win11，以及不传 parent 的 UpdateDialog）没有窗口要重建，
        # 这一步只是把同样的效果原样刷新一遍。
        self._refresh_frameless()

    def setWindowFlags(self, flags):
        """
        写窗口标志时始终保留 Qt::Window，对话框无论如何都不能退化成子控件。

        Win11 上的 AcrylicWindow.updateFrameless() 不是在现有标志上增减，而是整个覆盖：
        Qt >= 6.10 写的是 Qt::Window | NoTitleBarBackgroundHint，Qt < 6.10 写的却只有
        Qt::FramelessWindowHint —— 窗口类型被清回 Qt::Widget。构造期 _initFrameless()、
        _make_toplevel()、_setup_stay_on_top() 都会走到它，前面补上的 Qt::Window 每次都被
        随手抹掉。Win10 / 11 版运行时是 PySide6 6.10 不受影响，但 Win7 兼容版用的是
        6.8.3，装在 Win11 上就走进这条分支（#578）：

        - 对话框成了主窗口里的子控件，_center_on_parent() 算出来的屏幕坐标被当成
          局部坐标，主窗口离屏幕左上角越远，对话框就越往右下偏，大半截被主窗口裁掉
        - 构造期设下的 ApplicationModal 仍然生效，整个程序被一个看不全、点不到的模态
          窗口锁死，连主窗口都关不掉，只能结束进程

        覆盖 updateFrameless() 补救不了：它在补完标志之后紧接着拿 winId() 上 DWM 效果，
        事后再改窗口类型会重建原生窗口，那些效果全落在旧窗口上。截在 setWindowFlags()
        这一层，标志一写进去就是对的，后面的效果自然落在正确的顶层窗口上。

        只拦得住 Python 侧的调用：Qt 内部 setWindowFlag() 等 C++ 路径不经过这里，
        不过它们都是在现有标志上增减，不会丢掉已有的 Qt::Window。
        """
        super().setWindowFlags(flags | Qt.WindowType.Window)

    def _refresh_frameless(self):
        """
        重新应用一次无边框效果，macOS 上再补一次内容边距不跟安全区联动。

        qframelesswindow 的 mac 分支在 _initFrameless() 里，除了摆无边框那一套，还专门
        设了 WA_ContentsMarginsRespectsSafeArea = False —— 不这么做的话，Qt 会自动把系统
        标题栏的安全区高度算进内容边距，标题栏和下面所有内容整体往下顶开一截，可这个属性
        只在当时那扇原生窗口上生效。窗口标志一变（_make_toplevel 补窗口类型、
        _setup_stay_on_top 改置顶）原生窗口跟着重建，新窗口读到的是 Qt 默认值（True），
        于是自定义标题栏连同内容区一起被系统标题栏的安全区顶下去一截，视觉上就是贴着
        红绿灯下面一大块空白，直到重建后重新按这里再压一次 False 才会消失。
        """
        self.updateFrameless()

        if sys.platform == "darwin":
            self.setAttribute(Qt.WidgetAttribute.WA_ContentsMarginsRespectsSafeArea, False)

    def _setup_stay_on_top(self):
        """
        按配置把对话框设为置顶。

        等价于 qframelesswindow 的 setStayOnTop()，只少掉它结尾那句 self.show()。那句话放在
        这里是有害的：此刻还在 __init__ 里，窗口是个空标题、默认 500x500、内容还没建的壳
        （子类要等 super().__init__() 返回之后才设标题、定尺寸、搭界面），一旦在这里
        show()，DWM 的开窗动画就绑定在这一刻 —— 动画期间画的是此刻的快照，用户看到的是
        "一个没加任何样式的窗口闪一下"，Win10 上这个快照里还带着原生标题栏。
        """
        self.setWindowFlag(Qt.WindowType.WindowStaysOnTopHint, config.get(config.stay_on_top))

        # 改窗口标志会重建原生窗口，各平台的无边框效果要重新落上去（同 _make_toplevel）
        self._refresh_frameless()

    def _setup_title_bar(self):
        titleBar = FluentWidgetTitleBar(self)
        titleBar.hBoxLayout.setContentsMargins(0, 0, 0, 0)
        titleBar.hBoxLayout.insertSpacing(0, 12)

        # FluentWidgetTitleBar 在 macOS 上已经把高度收到跟原生标题栏一致的 28，
        # 图标和标题也被它自己隐藏了（改用系统红绿灯）。这里固定改成 36 是给
        # Windows / Linux 用的，原样套到 macOS 头上就是一整条没有任何内容的
        # 空白，把 mac 的高度又撑回了 Windows 的尺寸。
        if sys.platform != "darwin":
            titleBar.setFixedHeight(36)

        titleBar.minBtn.hide()
        titleBar.maxBtn.hide()
        
        titleBar.setDoubleClickEnabled(False)

        #self.titleBar.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)

        self.setTitleBar(titleBar)

        self.titleBar.raise_()
        
    def _center_on_parent(self):
        parent_rect = QApplication.instance().window.geometry()

        new_left = parent_rect.left() + (parent_rect.width() - self._size.width()) // 2
        new_top = parent_rect.top() + (parent_rect.height() - self._size.height()) // 2

        self.move(new_left, new_top)

    def accept(self):
        self._result = True
        self.close()

    def reject(self):
        self._result = False
        self.close()

    def closeEvent(self, e):
        if self._event_loop and self._event_loop.isRunning():
            self._event_loop.quit()
        
        super().closeEvent(e)

    def showEvent(self, e):
        self._center_on_parent()

        super().showEvent(e)

    def exec(self):
        # 模拟实现模态对话框的 exec 方法
        self.show()

        # 将 QEventLoop 的父对象设为自己，避免独立事件循环导致的内存及生命周期问题
        self._event_loop = QEventLoop(self)
        self._event_loop.exec()

        # 保存结果并在稍后删除自身，避免在事件循环退出的第一时间删除 C++ 层对象导致崩溃
        res = self._result
        self.deleteLater()
        
        return res

class TopNavigationDialogBase(FluentDialogBase):
    """
    顶部导航对话框基类，适用于需要在对话框顶部显示导航栏的场景。
    """
    def __init__(self, size: QSize, parent = None):
        # parent 必须原样传给 QWidget。传 None 会让对话框变成"没有父窗口的顶层窗口"，
        # 而 Qt 的自动退出判定（QGuiApplicationPrivate::lastWindowClosed()）只认这种窗口，
        # 带 parent 的对话框因为有 transient parent 会被排除在外。
        #
        # 后果：主窗口不可见时（关闭时最小化到托盘、静默启动）只要关掉这个对话框，
        # Qt 就认定"最后一个窗口已关闭"，直接结束事件循环，整个进程随之退出。
        #
        # 不过 transient parent 这层身份只有对话框本身是顶层窗口时才成立，而带 parent
        # 构造的 QWidget 默认并不是 —— 补上窗口类型的那一步在 FluentDialogBase
        # 的 _make_toplevel() 里，两者缺一不可。
        super().__init__(size, parent)

        self._setup_widget()

    def _setup_widget(self):
        self.pivot = Pivot(self)
        #self.pivot.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)

        self.stackedWidget = PopUpAniStackedWidget(self)
        #self.stackedWidget.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)
        self.stackedWidget.setContentsMargins(0, 0, 0, 0)

        self.okBtn = PrimaryPushButton(self.tr("OK"), self)
        self.okBtn.setMinimumWidth(80)
        self.okBtn.clicked.connect(self.accept)

        self.cancelBtn = PushButton(self.tr("Cancel"), self)
        self.cancelBtn.setMinimumWidth(80)
        self.cancelBtn.clicked.connect(self.reject)

        pivot_layout = QHBoxLayout()
        pivot_layout.setContentsMargins(0, 0, 0, 0)
        pivot_layout.addSpacing(5)
        pivot_layout.addWidget(self.pivot)
        pivot_layout.addStretch()

        self.buttonLayout = button_layout = QHBoxLayout()
        button_layout.setContentsMargins(0, 5, 0, 0)
        button_layout.setSpacing(10)
        button_layout.addStretch()
        button_layout.addWidget(self.okBtn)
        button_layout.addWidget(self.cancelBtn)

        self.vboxLayout = QVBoxLayout(self)
        self.vboxLayout.setContentsMargins(10, 32, 10, 10)
        self.vboxLayout.setSpacing(5)
        self.vboxLayout.addLayout(pivot_layout)
        self.vboxLayout.addWidget(self.stackedWidget)
        self.vboxLayout.addLayout(button_layout)

        StyleSheet.FLUENT_DIALOG.apply(self.stackedWidget)

    def setBottomLeftWidget(self, widget: QWidget):
        """
        在底部按钮栏的左侧添加控件，用于展示与对话框操作相关的辅助信息。
        """
        self.buttonLayout.insertWidget(0, widget, 0, Qt.AlignmentFlag.AlignVCenter)

    def addItem(self, routeKey: str, text: str, icon, widget: QWidget):
        item = PivotItem(text, icon, self.pivot)
        item.setFontSize(13)

        self.pivot.addItem(
            routeKey,
            item,
            lambda: self.stackedWidget.setCurrentWidget(widget),
        )

        self.stackedWidget.addWidget(widget)

class MessageBox(_MessageBox):
    def __init__(self, title: str, content: str, parent: QWidget = None):
        super().__init__(title, content, parent)

        self.textLayout.removeWidget(self.contentLabel)

        self._scroll_area = ScrollArea(self.widget)
        self._scroll_area.setContentsMargins(0, 0, 0, 0)
        self._scroll_area._setScrollWidget(self.contentLabel, resizable = True)

        self.textLayout.addWidget(self._scroll_area)

        self.widget.setMaximumHeight(parent.height() * 0.8)

    def showEvent(self, e):
        content_width = self.contentLabel.rect().width()

        self._scroll_area.setMinimumWidth(content_width)

        super().showEvent(e)