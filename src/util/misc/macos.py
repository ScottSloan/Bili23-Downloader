import sys
import logging

logger = logging.getLogger(__name__)

def activate_app():
    """
    在 macOS 上把本进程提到前台

    macOS 26 起，系统为了阻止应用互相抢焦点改用了合作式激活（cooperative activation）：
    只有当前前台应用（responsible process）让出激活权，目标进程才会真正变成 active。
    旧的 -[NSApplication activateIgnoringOtherApps:] 在 macOS 14 已标记废弃，
    到 macOS 26 上基本被系统忽略。

    Qt 的 cocoa 插件在启动时会把没有 bundle 的进程转成前台应用（TransformProcessType），
    紧接着调用的正是那个废弃接口。于是从终端直接运行 main.py 时，Dock 上有图标、窗口也画了
    出来，进程却始终不是 active：窗口拿不到键盘焦点，点击窗口也没有反应，必须先点一次 Dock
    图标才能恢复正常。macOS 14 及更早的系统走的是旧激活模型，不受影响。

    -[NSApplication activate]（macOS 14 引入）走新的合作式激活流程。从终端运行时 Terminal
    是前台应用，由它让出激活权，本进程才能顺利拿到焦点。
    """
    if sys.platform != "darwin":
        return

    try:
        # pyobjc 是 qframelesswindow 在 macOS 上的既有依赖（mac 分支直接 import Cocoa），
        # 这里不引入新的第三方依赖
        from AppKit import NSApplication, NSApplicationActivationPolicyRegular

        app = NSApplication.sharedApplication()

        # 没有 bundle 的进程默认按后台进程对待，这一步保证它出现在 Dock 与 Cmd-Tab 中。
        # Qt 通常已经做过，重复设置没有副作用
        app.setActivationPolicy_(NSApplicationActivationPolicyRegular)

        if hasattr(app, "activate"):
            app.activate()
        else:
            # macOS 13 及更早没有新接口，回退到旧的激活方式
            app.activateIgnoringOtherApps_(True)

    except Exception:
        # 抢不到焦点只是体验问题，不能影响程序启动
        logger.exception("激活应用窗口失败")

_traffic_light_metrics = None

def traffic_light_metrics() -> tuple[float, float, float] | None:
    """
    量出系统给标准窗口摆红绿灯的几何：左边距、按钮间距、按钮宽度

    做法是新建一个不显示的原生窗口，让 AppKit 自己按当前系统规范摆好三颗按钮，
    再读它们的 frame。比写死 "左边距 20、间距 20、宽 14" 更耐系统改版 —— Big Sur
    之后按钮尺寸和间距都调整过。

    取不到时返回 None，调用方退回 qframelesswindow 的默认值。
    """
    global _traffic_light_metrics

    if sys.platform != "darwin":
        return None

    if _traffic_light_metrics is not None:
        return _traffic_light_metrics

    try:
        import Cocoa
        from AppKit import (
            NSWindow, NSBackingStoreBuffered, NSWindowStyleMaskTitled,
            NSWindowStyleMaskClosable, NSWindowStyleMaskMiniaturizable, NSWindowStyleMaskResizable
        )

        style = (NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                 NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable)

        # 不 orderFront，窗口对象从头到尾不上屏。交给 PyObjC 随垃圾回收释放即可，
        # 手工 release 容易多减一次引用计数
        probe = NSWindow.alloc().initWithContentRect_styleMask_backing_defer_(
            Cocoa.NSMakeRect(0, 0, 400, 300), style, NSBackingStoreBuffered, False
        )

        close_button = probe.standardWindowButton_(Cocoa.NSWindowCloseButton)
        mini_button = probe.standardWindowButton_(Cocoa.NSWindowMiniaturizeButton)

        left = float(close_button.frame().origin.x)
        spacing = float(mini_button.frame().origin.x) - left
        width = float(close_button.frame().size.width)

        probe.orderOut_(None)

        if left < 0 or spacing <= 0 or width <= 0:
            return None

        _traffic_light_metrics = (left, spacing, width)

        return _traffic_light_metrics

    except Exception:
        # 量不到就退回默认值，只是位置不完美，不能影响界面
        logger.exception("读取红绿灯原生几何失败")

        return None
