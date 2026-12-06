"""
全屏时补画红绿灯的标题栏

macOS 原生全屏会把窗口标题栏收进一条随鼠标下滑的浮层，红绿灯平时因此看不到；系统又不允许
把浮层钉住（菜单栏只有「自动隐藏 / 完全隐藏」两档）。所以全屏期间在这条标题栏里补画三颗：
位置、直径、间距、颜色都按原生按钮的实测几何来，鼠标移上去显符号，点击等效关闭 / 最小化 /
退出全屏。浮层滑下来时会整块盖住这里，此时由系统原生按钮接管。

画在标题栏自己的 paintEvent 里，而不是另外加一个子控件 —— 多一个控件会进入 Qt 的样式重刷
路径，启动阶段容易出问题。
"""

from PySide6.QtCore import Qt, QPointF
from PySide6.QtGui import QColor, QPainter, QPainterPath, QPen

from qfluentwidgets import MSFluentTitleBar

from util.misc.macos import traffic_light_metrics

# 原生红绿灯的填色，自左至右
LIGHT_COLORS = ("#FF5F57", "#FEBC2E", "#28C840")

# 悬停符号的颜色：各自填色的深色版本
SYMBOL_COLORS = ("#9B2C24", "#9A6A00", "#0F7620")

# 圆点直径，与系统原生按钮的视觉直径一致
LIGHT_DIAMETER = 12


class MacTitleBar(MSFluentTitleBar):
    """窗口模式下与上游一致，全屏时在标题栏左侧补画三颗红绿灯"""

    def __init__(self, parent):
        super().__init__(parent)

        self._hover = -1
        self._pressed = -1

        self.setMouseTracking(True)

    def _lights_metrics(self):
        """全屏时才需要补画；窗口模式下交给系统原生按钮"""
        if not self.window().isFullScreen():
            return None

        return traffic_light_metrics()

    def _light_center(self, index: int, metrics) -> QPointF:
        left, spacing, width = metrics

        return QPointF(left + width / 2 + index * spacing, self.height() / 2)

    def _hit_light(self, pos) -> int:
        metrics = self._lights_metrics()

        if metrics is None:
            return -1

        for index in range(3):
            center = self._light_center(index, metrics)

            if (abs(pos.x() - center.x()) <= LIGHT_DIAMETER / 2 + 1 and
                    abs(pos.y() - center.y()) <= LIGHT_DIAMETER / 2 + 1):
                return index

        return -1

    def _activate_light(self, index: int):
        window = self.window()

        if index == 0:
            window.close()

        elif index == 1:
            window.showMinimized()

        else:
            # 原生全屏下点缩放键就是退出全屏
            window.showNormal()

    def paintEvent(self, e):
        super().paintEvent(e)

        metrics = self._lights_metrics()

        if metrics is None:
            return

        painter = QPainter(self)
        painter.setRenderHints(QPainter.RenderHint.Antialiasing)

        radius = LIGHT_DIAMETER / 2

        for index in range(3):
            center = self._light_center(index, metrics)
            color = QColor(LIGHT_COLORS[index])

            # 按下的那颗压暗一点，给出点击反馈
            if index == self._pressed:
                color = color.darker(115)

            painter.setPen(QPen(color.darker(112), 0.5))
            painter.setBrush(color)
            painter.drawEllipse(center, radius, radius)

        # 鼠标落在任意一颗上时三颗一起显符号，与系统原生行为一致
        if self._hover >= 0:
            for index in range(3):
                self._draw_symbol(painter, index, metrics)

    def _draw_symbol(self, painter: QPainter, index: int, metrics):
        center = self._light_center(index, metrics)
        pen = QPen(QColor(SYMBOL_COLORS[index]), 1.2)
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)

        painter.setPen(pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)

        size = 3.0

        if index == 0:
            # 关闭：两笔交叉
            painter.drawLine(QPointF(center.x() - size, center.y() - size),
                             QPointF(center.x() + size, center.y() + size))
            painter.drawLine(QPointF(center.x() - size, center.y() + size),
                             QPointF(center.x() + size, center.y() - size))

        elif index == 1:
            # 最小化：一横
            painter.drawLine(QPointF(center.x() - size, center.y()),
                             QPointF(center.x() + size, center.y()))

        else:
            # 缩放：macOS 11 起的两枚对角三角
            for dx, dy in ((-1, -1), (1, 1)):
                path = QPainterPath()
                path.moveTo(center.x() + dx * size, center.y() + dy * size - dy * 2)
                path.lineTo(center.x() + dx * size, center.y() + dy * size)
                path.lineTo(center.x() + dx * size - dx * 2, center.y() + dy * size)

                painter.drawPath(path)

    def mouseMoveEvent(self, e):
        hover = self._hit_light(e.position())

        if hover != self._hover:
            self._hover = hover

            self.update()

        super().mouseMoveEvent(e)

    def leaveEvent(self, e):
        if self._hover != -1:
            self._hover = -1

            self.update()

        super().leaveEvent(e)

    def mousePressEvent(self, e):
        index = self._hit_light(e.position())

        if index >= 0 and e.button() == Qt.MouseButton.LeftButton:
            self._pressed = index

            self.update()

            return

        super().mousePressEvent(e)

    def mouseReleaseEvent(self, e):
        if self._pressed >= 0:
            if self._hit_light(e.position()) == self._pressed:
                self._activate_light(self._pressed)

            self._pressed = -1

            self.update()

            return

        super().mouseReleaseEvent(e)
