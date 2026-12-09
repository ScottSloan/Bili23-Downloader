from PySide6.QtWidgets import QFrame, QHBoxLayout, QVBoxLayout, QApplication
from PySide6.QtCore import Qt, QTimer
from PySide6.QtGui import QKeyEvent

from qfluentwidgets import (
    LineEdit, BodyLabel, FluentIcon, RoundMenu, Action, PrimaryPushButton, InfoBarIcon,
    TeachingTipTailPosition, TeachingTip
)

from gui.component.widget.button import TransparentToolButton, IndeterminateProgressSplitPushButton
from gui.component.widget.combobox import SeasonComboBox
from gui.component.widget.progress_tip import ProgressTipWidget
from gui.component.widget.segment import SegmentedWidget
from gui.component.parse_list import ParseTreeView

from util.common.enum import ToastNotificationCategory, AutoSelectMode, ParserType, DuplicateDownloadResolution
from util.common.signal_bus import signal_bus
from util.common.icon import ExtendedFluentIcon
from util.common.translator import Translator
from util.common.data import url_patterns
from util.common.data.url_pattern import bv_id_pattern
from util.common.config import config
from util.common.runtime import runtime

from util.parse.worker import ParseWorker, ProgressParseWorker, needs_wbi_signature
from util.parse.parser.base import ensure_wbi_keys, wbi_keys_ready
from util.parse.search_url import build_search_url
from util.parse.preview.previewer import Previewer
from util.parse.preview.info import PreviewerInfo

from util.misc.history import history_manager
from util.thread.async_ import AsyncTask
from util.thread.pool import GlobalThreadPoolTask

from collections import deque
from threading import Event
import logging
import time
import re

# 同一次复制会被 clipboard.changed 触发多次：输入法、剪贴板管理器这类常驻程序会不断改写
# 剪贴板，Windows 便会针对同一次变更连发若干次 WM_CLIPBOARDUPDATE。实测日志里同一条链接
# 在几十毫秒内被解析了两遍，也就是两轮完整的网络请求，而用户只按了一次 Ctrl+C。
#
# 窗口取 1.5 秒：足够吞掉同一次复制产生的重复通知，又短于手动再复制一次的耗时 ——
# 用户过一会儿重新复制同一条链接时仍然会照常解析
CLIPBOARD_DEBOUNCE_S = 1.5

# 签名密钥还没就绪时最多等这么久。取值与 util/auth/user.py 里 nav 请求的重试预算同量级
# （5 + 15 + 45 秒）—— 那段重试跑完仍没拿到，再等下去也只是干等
WBI_WAIT_TIMEOUT_MS = 65_000

# 检查密钥是否到位的间隔。到位后要立刻放行，不该让用户多等
WBI_WAIT_POLL_MS = 500

# 等待期间每这么多拍主动推一次补取。补取自身有 30 秒节流（见 util/parse/parser/base.py），
# 这里只是别让等待变成纯粹的干等 —— 启动时那条重试链可能早已耗尽预算放弃了
WBI_FETCH_KICK_TICKS = 10

# URL 合法字符集，取自 RFC 3986 的 unreserved + reserved + '%'。
#
# 用白名单而不是"排除中文和标点"：中文分享文案里的省略号（…，U+2026）、
# 破折号（—，U+2014）、emoji 都不在 RFC 3986 里，黑名单列不全，白名单
# 一次挡掉。末尾的 '() 等由 rstrip 兜底。
_URL_CHARS = r"[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+"

_BILIBILI_HOST = r"(?:[\w-]+\.)*(?:bilibili\.com|b23\.tv|bili2233\.cn)/"

# 带协议头的 B 站链接是强信号，出现在句子中间也认 —— App 的分享文案就是
# 「【标题】 https://b23.tv/xxx」这种形态
CLIPBOARD_URL_RE = re.compile(r"https?://" + _BILIBILI_HOST + _URL_CHARS)

# 不带协议头的 B 站链接只在整段剪贴板就是它时才认（fullmatch），
# 理由见 _parse_clipboard_url 里的说明
CLIPBOARD_BARE_URL_RE = re.compile(_BILIBILI_HOST + _URL_CHARS)

# 超过这个长度的剪贴板内容不做自动识别。App 分享文案是标题（上限 80 字）加一条短链，
# 一两百字封顶；再长基本是整篇文档、日志或代码，里面夹带的链接不是"想下载这个"的意思，
# 而每次复制都去扫一遍全文也没必要
CLIPBOARD_MAX_CHARS = 500

logger = logging.getLogger(__name__)

class ParseInterface(QFrame):
    def __init__(self, parent = None):
        super().__init__(parent = parent)

        self.main_window = parent

        self.category_name = ""
        self.duplicate_download_queue = deque()
        self.processing_duplicate_download = False
        self.duplicate_download_toast_shown = False

        # 当前解析结果是否分页、是否支持服务端搜索，以及链接中已生效的搜索关键词
        self.has_pagination = False
        self.server_search_available = False
        self.current_search_keyword = ""

        self._triggered_by_clipboard = False
        self.download_options_dialog_opened = False
        # 网络错误对话框是模态的，exec 期间剪贴板监听仍可能触发新一轮解析并再次失败，
        # 已经开着一个时后续的同类错误退回到通知，不叠对话框
        self._network_error_dialog_opened = False

        # 剪贴板去抖用：上一次自动解析的链接与时刻，见 CLIPBOARD_DEBOUNCE_S
        self._last_clipboard_url = None
        self._last_clipboard_parse_at = 0.0

        self.setObjectName("ParseInterface")

        self.init_UI()

        self.init_utils()

    def init_UI(self):
        paste_action = Action(icon = FluentIcon.PASTE, text = self.tr("Paste and Parse"), parent = self)
        paste_action.triggered.connect(lambda _: self.on_paste_and_parse())

        self.url_box = LineEdit(self)
        self.url_box.setPlaceholderText(self.tr("Link / av / BV / ep / ss / md / Favorites / Profile"))
        self.url_box.addAction(paste_action, LineEdit.ActionPosition.TrailingPosition)

        self.url_box.setClearButtonEnabled(True)

        self.parse_btn = IndeterminateProgressSplitPushButton(self.tr("Parse"), self)
        self.parse_btn.button.setMinimumWidth(80)

        dropdown_menu = RoundMenu(parent = self.parse_btn)
        dropdown_menu.addAction(self._create_action(ExtendedFluentIcon.AUTOMATION, self.tr("Batch Parse"), self.on_show_batch_parse_dialog))

        self.parse_btn.setFlyout(dropdown_menu)

        self.item_count_label = BodyLabel("", self)

        self.search_btn = TransparentToolButton(FluentIcon.SEARCH, self)
        self.search_btn.setToolTip(self.tr("Search"))
        self.search_btn.setFixedSize(28, 28)

        self.history_btn = TransparentToolButton(FluentIcon.HISTORY, self)
        self.history_btn.setToolTip(self.tr("Parsing History"))
        self.history_btn.setFixedSize(28, 28)

        self.batch_select_btn = TransparentToolButton(ExtendedFluentIcon.TODO, self)
        self.batch_select_btn.setToolTip(self.tr("Batch Select"))
        self.batch_select_btn.setFixedSize(28, 28)

        self.download_option_btn = TransparentToolButton(ExtendedFluentIcon.OPTIONS, self)
        self.download_option_btn.setToolTip(self.tr("Download Options"))
        self.download_option_btn.setFixedSize(28, 28)

        self.parse_list = ParseTreeView(self.main_window, parent = self)

        self.segmented_widget = SegmentedWidget(self.main_window, self)
        self.segmented_widget.hide()

        self.season_choice = SeasonComboBox(self)
        self.season_choice.setFixedWidth(150)
        self.season_choice.hide()

        self.progress_widget = ProgressTipWidget(self)
        self.progress_widget.hide()

        self.download_btn = PrimaryPushButton(text = self.tr("Download Selected Items"), parent = self)
        self.download_btn.setMinimumWidth(120)
        self.download_btn.setEnabled(False)

        top_layout = QHBoxLayout()
        top_layout.addWidget(self.url_box)
        top_layout.addWidget(self.parse_btn)

        toolbar_layout = QHBoxLayout()
        toolbar_layout.addWidget(self.item_count_label)
        toolbar_layout.addStretch()
        toolbar_layout.addWidget(self.search_btn)
        toolbar_layout.addWidget(self.history_btn)
        toolbar_layout.addWidget(self.batch_select_btn)
        toolbar_layout.addWidget(self.download_option_btn)

        bottom_layout = QHBoxLayout()
        bottom_layout.addWidget(self.segmented_widget)
        bottom_layout.addWidget(self.season_choice)
        bottom_layout.addWidget(self.progress_widget)
        bottom_layout.addStretch()
        bottom_layout.addWidget(self.download_btn)

        main_layout = QVBoxLayout(self)
        main_layout.setContentsMargins(25, 15, 25, 15)
        main_layout.addLayout(top_layout)
        main_layout.addLayout(toolbar_layout)
        main_layout.addWidget(self.parse_list)
        main_layout.addSpacing(10)
        main_layout.addLayout(bottom_layout)

        self.connect_signals()

    def connect_signals(self):
        self.parse_btn.clicked.connect(lambda: self.on_parse())
        self.segmented_widget.pager_widget.pageChanged.connect(lambda page: self.on_parse(page))
        self.url_box.returnPressed.connect(lambda: self.on_parse())

        self.search_btn.clicked.connect(self.on_search)
        self.history_btn.clicked.connect(self.on_history)
        self.batch_select_btn.clicked.connect(self.on_batch_select)
        self.download_option_btn.clicked.connect(self.on_download_options)

        self.parse_list._model.check_state_changed.connect(self.on_item_check_state_changed)
        self.download_btn.clicked.connect(self.on_download)

        signal_bus.parse.update_parse_list.connect(self.on_update_parse_list)
        signal_bus.parse.append_parse_list_nodes.connect(self.on_append_parse_list_nodes)
        signal_bus.parse.update_parse_list_count.connect(self.on_update_parse_list_count)
        signal_bus.parse.update_preview_info.connect(self.update_previewer_info)
        signal_bus.parse.search_keyword.connect(self.parse_list.search_keywords)
        signal_bus.parse.show_interactive_video_dialog.connect(self.on_show_interactive_video_dialog)
        signal_bus.parse.preview_finish.connect(self.on_preview_info_finished)

        signal_bus.download.show_duplicate_download_dialog.connect(self.on_show_duplicate_download_dialog)
        signal_bus.download.show_skip_duplicate_download_toast.connect(self.show_skip_duplicate_download_toast)

        self.segmented_widget.search_widget.scrollToItem.connect(self.scroll_to_item)
        self.segmented_widget.search_widget.checkMatches.connect(self.check_matches)
        self.segmented_widget.pager_widget.auto_parse_btn.clicked.connect(self.on_auto_parse)

        self.season_choice.changeSeason.connect(self.on_season_changed)

    def init_utils(self):
        self.previewer = Previewer()

        # 等待签名密钥用，见 wait_for_wbi_keys
        self._wbi_wait_timer = QTimer(self)
        self._wbi_wait_timer.setInterval(WBI_WAIT_POLL_MS)
        self._wbi_wait_timer.timeout.connect(self._on_wbi_wait_tick)

        self._wbi_wait_deadline = 0.0
        self._wbi_wait_ticks = 0
        self._pending_parse_worker = None

        self.clipboard = QApplication.clipboard()
        self.clipboard.changed.connect(self.on_copy_url)

    def on_paste_and_parse(self):
        url = self.clipboard.text()

        if not url:
            return

        self.url_box.setText(url)

        self.on_parse()

    def on_parse(self, page: int = 1):
        # 已在等待密钥：忽略这次触发。等待期间按钮是 indeterminate 状态，
        # 但回车、粘贴、翻页仍然会打进来，放进来的话会排成第二次解析
        if self._pending_parse_worker is not None:
            return

        worker = ParseWorker(self.url_box.text(), page)

        try:
            parser_type = worker.get_parser_type(worker.url)

        except ValueError:
            # 链接不合法。不在 GUI 线程里抛这个错，交给 worker 走既有的提示路径
            parser_type = None

        # 只有需要 wbi 签名的类型才等。番剧、课程、音频这些打的是不需要签名的接口，
        # 弱网下反而更可能成功，不能跟着一起停摆（见 WBI_PARSER_TYPES）
        if parser_type is not None and needs_wbi_signature(parser_type) and not wbi_keys_ready():
            self.wait_for_wbi_keys(worker)
            return

        self.start_parse(worker)

    def start_parse(self, worker: ParseWorker):
        self.parse_btn.setIndeterminateState(True)

        worker.success.connect(self.on_parse_success)
        worker.error.connect(self.on_parse_error)

        logger.info("开始解析，链接: %s, 页码: %d", worker.url, worker.pn)

        AsyncTask.run(worker)

    def wait_for_wbi_keys(self, worker: ParseWorker):
        """
        签名密钥还没就绪时先不发起解析，转成等待态。

        弱网下启动时那次 nav 请求会超时，密钥要过几秒才到。此时立刻把解析发出去
        必然失败，用户看到的是「解析失败」，会当成程序坏了 —— 而这其实只是还没准备好。
        这里等密钥到位再自动继续，期间给一句明确的提示，并按 Stop 可以放弃等待。

        存的是整个 worker 而不是链接与页码：等待可能持续一分钟，期间用户完全可能改掉
        链接框里的内容，而这次要接着跑的显然是他当初点下去的那一个请求。
        """
        self._pending_parse_worker = worker
        self._wbi_wait_deadline = time.monotonic() + WBI_WAIT_TIMEOUT_MS / 1000
        self._wbi_wait_ticks = 0

        self.parse_btn.setIndeterminateState(True)

        self.progress_widget._trigger_stop_callback = self.cancel_wbi_wait
        self.progress_widget.show_tip()
        self.progress_widget.update_text(Translator.TIP_MESSAGES("WBI_KEY_WAITING"))

        self._kick_wbi_fetch()
        self._wbi_wait_timer.start()

    def cancel_wbi_wait(self):
        """退出等待态并恢复界面。Stop 按钮与等待超时都走这里"""
        self._wbi_wait_timer.stop()
        self._pending_parse_worker = None

        self.parse_btn.setIndeterminateState(False)
        self.progress_widget.hide_tip()

    def _on_wbi_wait_tick(self):
        if wbi_keys_ready():
            self._resume_pending_parse()
            return

        if time.monotonic() >= self._wbi_wait_deadline:
            self.cancel_wbi_wait()

            # 标题指向网络而不是解析：这一次压根没发起解析，说「解析失败」是误导
            signal_bus.toast.show.emit(
                ToastNotificationCategory.ERROR,
                Translator.ERROR_MESSAGES("WBI_KEY_UNAVAILABLE_TITLE"),
                Translator.ERROR_MESSAGES("WBI_KEY_UNAVAILABLE")
            )

            return

        self._wbi_wait_ticks += 1

        if self._wbi_wait_ticks % WBI_FETCH_KICK_TICKS == 0:
            self._kick_wbi_fetch()

    def _resume_pending_parse(self):
        worker = self._pending_parse_worker

        self.cancel_wbi_wait()

        logger.info("签名密钥已就绪，继续解析，链接: %s, 页码: %d", worker.url, worker.pn)

        self.start_parse(worker)

    def _kick_wbi_fetch(self):
        # 主动推一把补取：启动时那条重试链可能早已耗尽预算放弃，光等它是等不到的。
        # 补取自身有节流，这里多叫几次没有代价
        def fetch():
            try:
                ensure_wbi_keys()

            except Exception:
                # 失败由等待超时统一上报，这里每几秒就会推一次，不该每次都记一条错误
                logger.debug("等待密钥期间补取未成功", exc_info = True)

        GlobalThreadPoolTask.run_func(fetch)

    def on_parse_success(self, category_name: str, extra_data: dict):
        self.parse_list._model._set_category_name(category_name)
        self.category_name = Translator.EPISODE_TYPE(category_name)

        self.update_previewer_info()

        self.post_parse_success_check(category_name, extra_data)

        self.on_item_check_state_changed(None)
        self.parse_btn.setIndeterminateState(False)
        # 清空搜索关键词
        self.parse_list.search_keywords("")

        logger.info("解析成功，类别: %s", category_name)

    def on_parse_error(self, error_message: str, network_error = None):
        self.parse_btn.setIndeterminateState(False)
        self.progress_widget.hide_tip()

        # 重置解析结果和搜索状态
        self.update_search_state()
        self.reset_search()
        self.reset_parse_list()

        if network_error is not None and not self._network_error_dialog_opened:
            self.show_network_error_dialog(network_error, error_message)
            return

        signal_bus.toast.show.emit(ToastNotificationCategory.ERROR, self.tr("Parse Failed"), error_message)

    def show_network_error_dialog(self, network_error, error_message: str):
        from gui.dialog.misc.network_error import NetworkErrorDialog

        dialog = NetworkErrorDialog(network_error, error_message, self.main_window)

        self._network_error_dialog_opened = True

        try:
            if dialog.exec():
                self.main_window.show_proxy_setting()

        finally:
            self._network_error_dialog_opened = False

    def on_update_parse_list(self, title: str, category_name: str, root_node, current_episode_data: dict):
        self.parse_list.update_tree(root_node, current_episode_data)

        if config.get(config.parse_history):
            GlobalThreadPoolTask.run_func(history_manager.add_history, title, self.url_box.text(), category_name)

    def on_append_parse_list_nodes(self, nodes: list):
        # 自动解析、互动视频探查过程中追加节点，解析历史已在建立根节点时记录，此处无需重复写入
        self.parse_list.append_nodes(nodes)

    def on_download(self):
        # 只有在获取媒体信息成功时才允许下载
        #self.download_btn.setIndeterminateState(True)

        if not self.check_preview_info():
            return

        if config.get(config.show_download_options_dialog):
            dialog = self.show_download_options_dialog()

            if not dialog.exec():
                return

        # 放在下载选项对话框之后：要不要拦取决于是否下载音视频流，而这两项可能刚在对话框里改过。
        # 必须赶在 get_checked_items 之前，它会把条目标记成已下载
        from ..dialog.misc.download_without_login import confirm_download_without_login

        if not confirm_download_without_login(self.main_window):
            return

        # 获取选中的下载项
        checked_episodes_list = self.parse_list.get_checked_items(to_dict = True, mark_as_downloaded = True)

        runtime.naming.current_starting_number = 1

        # 把本次选定的规则随任务一起带下去。收藏夹、个人空间的条目要二次解析，
        # ReparseWorker 会原样转发 options，届时不必再依赖此刻的全局状态 ——
        # 那时用户可能已经解析了别的链接，全局状态早被重置了
        options = {"naming_rule_ids": runtime.naming.target_rule_ids} if runtime.naming.target_rule_ids else None

        # 添加到下载队列
        signal_bus.download.create_task.emit(checked_episodes_list, True, options)

        QTimer.singleShot(0, self.parse_list.update_check_state)

    def on_download_options(self):
        # 只有在获取媒体信息成功时才显示下载选项对话框
        if not self.check_preview_info():
            return
        
        dialog = self.show_download_options_dialog()
        dialog.exec()

    def on_search(self):
        from ..dialog.misc.search import SearchDialog

        dialog = SearchDialog(self.server_search_available, self.current_search_keyword, self.has_pagination, self.main_window)

        if dialog.exec():
            if dialog.server_search:
                self.on_server_search(dialog.keywords)

            else:
                matches = self.parse_list.search_keywords(dialog.keywords)

                self.segmented_widget.show_search(matches)

    def on_server_search(self, keywords: str):
        # 关键词写回链接后重新解析，翻页与自动解析分页均沿用该链接，无需另行维护搜索状态
        self.reset_search()

        self.reparse(build_search_url(self.url_box.text(), keywords))

    def on_batch_select(self):
        from ..dialog.misc.batch_select import BatchSelectDialog

        dialog = BatchSelectDialog(self.main_window)

        if dialog.exec():
            self.parse_list.batch_select(dialog.number_list)

    def on_item_check_state_changed(self, index):
        checked_count = self.parse_list.get_checked_items_count()
        total_count = self.parse_list.get_total_items_count()

        if checked_count:
            text_label = self.tr("{category_name} ({selected_count} selected, {total_count} total)").format(
                category_name = self.category_name,
                selected_count = checked_count,
                total_count = total_count
            )
        else:
            text_label = self.tr("{category_name} ({total_count} total)").format(
                category_name = self.category_name,
                total_count = total_count
            )

        self.item_count_label.setText(text_label)
        self.download_btn.setEnabled(checked_count > 0)

    def on_copy_url(self):
        return self._parse_clipboard_url()

    def check_clipboard_on_startup(self):
        """
        启动时检查一次剪贴板

        clipboard.changed 只在程序运行期间剪贴板发生变化时才发。用户的常见动作是
        先复制链接再启动程序，此时内容在启动之前就已经在剪贴板里，changed 永远不会
        触发，监控剪贴板对这一次复制完全失效 —— 而冷启动本就要等上几秒，正是这个
        功能最该生效的时候。因此在界面就绪后主动补检一次
        """
        if self._parse_clipboard_url() is not None:
            logger.info("启动时检测到剪贴板中的链接，已自动解析")

    def _parse_clipboard_url(self):
        # 只有当剪贴板内容为文本且符合 URL 模式，并且用户启用了监控剪贴板功能，且当前没有打开下载选项对话框时，才自动解析剪贴板中的链接
        if not config.get(config.monitor_clipboard) or self.download_options_dialog_opened:
            return None

        # 剪贴板可能正被其他进程独占（Windows 上尤为常见，启动瞬间撞上的概率最高），
        # 此时 mimeData() 返回 None。本方法由 clipboard.changed 直接驱动，
        # 在槽里抛出的异常会被 PySide 直接带崩进程，必须在这里挡住
        mime_data = self.clipboard.mimeData()

        if mime_data is None or not mime_data.hasText():
            return None

        # 程序自己写进剪贴板的内容不是用户从外面带进来的链接：解析列表「查看元数据」
        # 里复制出的文本带着该项的 url，日志列表复制出的行也常带 BV 号。不挡掉的话，
        # 用户只是想复制一下元数据，正在看的整张解析列表就被换成了那一个视频
        if self.clipboard.ownsClipboard():
            return None

        text = self.clipboard.text().strip()

        if len(text) > CLIPBOARD_MAX_CHARS:
            return None

        # 自动识别只认强信号，宁可漏掉也不误触发。手动输入与「粘贴并解析」是用户
        # 主动发起的，不走这里，仍按 url_patterns 宽松识别。
        #
        #   1. 带协议头的 B 站链接 → 在句子中间也提取出来（保留 query）
        #   2. 有 http 链接但不是 B 站 → 整段放弃
        #   3. 否则整段（去掉首尾空白与末尾标点）必须恰好是一条不带协议头的 B 站链接
        #      或一个 BV 号，不再从文本中间往外抠
        #
        # 第 2 条挡的是 https://example.com/video/BV1Yb1pzDE5g 这种外部链接里的 BV 号。
        #
        # 第 3 条之所以要求整段：从任意文本里搜裸 ID，命中的几乎都不是 ID。
        # 「视频编码选 AV1 还是 HEVC」里的 AV1 是编码名（而 av1 恰好是一个真实存在的视频），
        # 「文件的 md5 校验不一致」里的 md5 是哈希算法，「see ep1 and ep2」只是在聊剧集。
        # 靠前后不许紧贴字母、汉字的边界约束挡不住这些用空格隔开的词；而误判一旦提取成功
        # 就是真的发请求、换掉当前解析列表，比整段送去解析然后报错更打扰人。
        # BV 号固定 12 位、误判概率低，但日志行、报错信息里的 BV 号同样不是"想下载"，一并按整段处理。
        #
        # 裸 ID 只认 BV 号：av / ep / ss / md / am / au 前缀短、数字长度不固定，就算要求整段，
        # 双击选中「AV1」「md5」「ep1」这样一个词再复制也会命中。这些 ID 改由用户手动输入或
        # 「粘贴并解析」，自动识别宁可漏掉
        if m := CLIPBOARD_URL_RE.search(text):
            url = m.group(0)

        elif "http://" in text or "https://" in text:
            return None

        else:
            url = text

        # 去掉 URL 末尾的英文标点：「see https://b23.tv/xxx.」的句号、
        # 「[x](https://b23.tv/xxx)」的右括号、「...mD), nice」的 ), 都不属于链接。
        # ' 与 * 在 _URL_CHARS 白名单里（RFC 3986 的 sub-delims），会被一并匹配进来：
        # 「'https://b23.tv/xxx'」的引号、Markdown 加粗「**https://b23.tv/xxx**」的星号
        url = url.rstrip(".,;:!?)]}>'*")

        if not url:
            return None

        if not m and not (
            CLIPBOARD_BARE_URL_RE.fullmatch(url)
            or bv_id_pattern.fullmatch(url)
        ):
            return None

        # 同一次复制产生的重复通知只解析一次，见 CLIPBOARD_DEBOUNCE_S。
        # 启动补检与 clipboard.changed 走的是同一个入口，因此这里同时也挡掉了
        # "界面就绪时补检一次、紧接着 changed 又触发一次"的重复解析
        now = time.monotonic()

        if url == self._last_clipboard_url and now - self._last_clipboard_parse_at < CLIPBOARD_DEBOUNCE_S:
            return None

        for parser_type, pattern in url_patterns:
            if pattern.search(url):
                # 置标志位，表示接下来的解析是由监控剪贴板触发的
                self._triggered_by_clipboard = True

                self._last_clipboard_url = url
                self._last_clipboard_parse_at = now

                self.url_box.setText(url)
                self.on_parse()

                logger.info("检测到复制链接，已自动解析，链接: %s", url)

                return parser_type

        return None

    def on_history(self):
        from ..dialog.misc.parse_history import ParseHistoryDialog

        dialog = ParseHistoryDialog(self.main_window)
        dialog.exec()

    def keyPressEvent(self, event: QKeyEvent):
        if event.modifiers() == Qt.KeyboardModifier.ControlModifier and event.key() == Qt.Key.Key_A:
            # Ctrl + A 快捷键全选
            self.parse_list.check_all_items()

            event.accept()

            return

        elif event.modifiers() == Qt.KeyboardModifier.ControlModifier and event.key() == Qt.Key.Key_D:
            # Ctrl + D 快捷键全不选
            self.parse_list.check_all_items(uncheck = True)

            event.accept()

            return
        
        elif event.modifiers() == Qt.KeyboardModifier.ControlModifier and event.key() == Qt.Key.Key_F:
            # Ctrl + F 快捷键打开搜索对话框
            self.on_search()

            event.accept()

            return
            
        else:
            return super().keyPressEvent(event)

    def _create_action(self, icon, text, slot):
        action = Action(icon = icon, text = text, parent = self)
        action.triggered.connect(slot)

        return action
    
    def on_season_changed(self, url: str):
        # 切换季时重新解析
        self.reparse(url)

    @property
    def pager(self):
        return self.segmented_widget.pager_widget

    def update_search_state(self, extra_data: dict = None):
        # 部分内容（个人空间、收藏夹、历史记录、稍后再看）的接口本身支持按关键词搜索，
        # 此类内容存在分页，只有交由服务端搜索才能覆盖全部内容。
        # 合集等同样分页但接口不支持搜索的内容，只能筛选当前页，需要提示用户先解析全部分页
        extra_data = extra_data or {}

        self.has_pagination = bool(extra_data.get("pagination"))
        self.server_search_available = bool(extra_data.get("server_search"))
        self.current_search_keyword = extra_data.get("keyword", "")

    def check_extra_data(self, extra_data: dict):
        self.update_search_state(extra_data)

        if extra_data:
            # 判断是否显示分页组件
            if extra_data.get("pagination"):
                self.segmented_widget.show_pager(extra_data["pagination_data"])

                # 具有分页信息，且总页数大于 1 时，根据设置弹出自动解析分页对话框
                if extra_data["pagination_data"]["total_pages"] > 1:
                    if not config.get(config.auto_parse_teaching_tip_shown) and not config.get(config.show_auto_parse_dialog):
                        QTimer.singleShot(0, self.show_auto_parse_teaching_tip)

                    if config.get(config.show_auto_parse_dialog):
                        QTimer.singleShot(0, self.on_auto_parse)
                    
            else:
                self.segmented_widget.hide_pager()

            # 判断是否显示季选择组件
            if extra_data.get("seasons"):
                self.season_choice.update_data(extra_data["season_data"])
            else:
                self.season_choice.hide()
        else:
            self.segmented_widget.hide_pager()

            self.season_choice.hide()

    def apply_auto_select(self, category_name: str):
        match config.get(config.auto_select_mode):
            case AutoSelectMode.SELECT_ALL:
                # 选中全部项目
                self.parse_list.check_all_items()

                self.download_btn.setEnabled(True)

            case AutoSelectMode.CONDITIONAL:
                # 按条件自动选择
                conditions: dict = config.get(config.auto_select_conditions)

                match category_name:
                    case ParserType.VIDEO.value:
                        # 投稿视频

                        # 默认的行为就是单个视频自动选中，分P自动选中对应视频，合集自动选中对应视频，所以只需处理全选的情况
                        if conditions.get("user_uploads") == 1:
                            self.parse_list.check_all_items()

                        # == 0 时无需处理

                    case "ANIME" | "DOCUMENTARY" | "TV" | "CHN_ANIME" | "MOVIE" | "VARIETY":
                        # 剧集类
                        
                        # 同理，默认行为是选中对应剧集，所以只需处理选中正片的情况
                        if conditions.get("bangumi") == 1:
                            self.parse_list._check_main_episodes_node()

                        # == 0 时无需处理

                    case ParserType.CHEESE.value | ParserType.LESSON.value:
                        # 课程、会员购商城课程

                        # 同理，默认行为是选中对应剧集，所以只需处理选中正片的情况
                        if conditions.get("bangumi") == 1:
                            self.parse_list.check_all_items()

                    case _:
                        # 其他
                        
                        # 对于其他类型，默认行为是全不选，所以只需处理全选的情况
                        if conditions.get("other") == 1:
                            self.parse_list.check_all_items()

    def reset_search(self):
        self.parse_list.search_keywords(None)

        self.segmented_widget.hide_search()

    def reset_parse_list(self):
        PreviewerInfo.error_occurred = True

        self.parse_list.clear_tree()

        self.item_count_label.setText("")

    def scroll_to_item(self, tree_item):
        self.parse_list.scroll_to_item(tree_item)

    def check_matches(self, items):
        self.parse_list.check_items(items)

    def update_previewer_info(self):
        # 首选链接指向的那个视频，链接未指向具体视频时取解析结果中的第一个视频，
        # 其余为备选，供首选项取不到媒体信息时依次重试
        if candidates := self.parse_list.get_preview_candidates():
            signal_bus.parse.preview_init.emit(candidates, False)

    def check_preview_info(self):
        if PreviewerInfo.error_occurred:
            # 只有存在 error_message 时才显示通知

            if PreviewerInfo.error_message:
                signal_bus.toast.show.emit(ToastNotificationCategory.ERROR, Translator.ERROR_MESSAGES("MEDIA_INFO_FAILED"), PreviewerInfo.error_message)

            return False
        else:
            return True

    def adjust_column_width(self):
        header = self.parse_list.header()

        header.setSectionResizeMode(1, header.ResizeMode.Stretch)

    def reparse(self, url: str):
        self.url_box.setText(url)
        
        self.on_parse()

    def on_show_interactive_video_dialog(self, data: dict):
        # 显示互动视频对话框，询问用户是否探查所有节点
        from gui.dialog.misc.interactive_video import InteractiveVideoDialog

        dialog = InteractiveVideoDialog(data, self.main_window)

        if dialog.exec():
            self.start_progress_parse_worker(dialog.payload)

    def start_progress_parse_worker(self, data: dict):
        # 启动专门用于解析互动视频的后台线程，并连接进度更新信号
        worker = ProgressParseWorker(data)
        worker.success.connect(self.on_parse_success)
        worker.error.connect(self.on_parse_error)
        worker.finished.connect(self.on_progress_parse_finished)
        worker.update_progress.connect(self.on_progress_update)

        self.progress_widget._trigger_stop_callback = worker.trigger_stop
        self.progress_widget.show_tip()

        AsyncTask.run(worker)

    def on_progress_parse_finished(self):
        self.progress_widget.hide_tip()

    def on_progress_update(self, message: str):
        self.progress_widget.update_text(message)

    def on_update_parse_list_count(self, category_name: str, count: int):
        # 更新解析结果总数的显示
        self.category_name = Translator.EPISODE_TYPE(category_name)

        text_label = self.tr("{category_name} ({total_count} total)").format(
            category_name = self.category_name,
            total_count = count
        )

        self.item_count_label.setText(text_label)

    def on_auto_parse(self):
        from gui.dialog.misc.auto_parse import AutoParseDialog

        dialog = AutoParseDialog(self.url_box.text(), self.pager.total_pages, self.pager.current_page, self.main_window)

        if dialog.exec():
            # 开始解析前，隐藏分页组件
            self.segmented_widget.hide_pager()

            runtime.naming.current_starting_number = 1
            
            self.start_progress_parse_worker(dialog.payload)

    def show_auto_parse_teaching_tip(self):
        config.set(config.auto_parse_teaching_tip_shown, True)

        TeachingTip.create(
            target = self.segmented_widget.pager_widget.auto_parse_btn,
            title = self.tr("Auto-parse Pagination"),
            content = self.tr("Click here to automatically parse all pages."),
            icon = InfoBarIcon.INFORMATION,
            tailPosition = TeachingTipTailPosition.BOTTOM,
            isClosable = True,
            duration = -1,
            parent = self.main_window
        )

    def post_parse_success_check(self, category_name: str, extra_data: dict):
        # 根据解析结果判断是否显示分页组件
        self.check_extra_data(extra_data)

        self.apply_auto_select(category_name)

    def get_checked_type_ids(self):
        """
        本次勾选的条目分别归属哪些命名规则类型

        一次解析里可能混有多种类型（收藏夹里既有普通视频又有剧集），下载选项
        对话框据此决定是给一个下拉框，还是每种类型各给一个。

        来源类条目的类型在二次解析前后是一致的（来源位第一次解析就带上了），
        所以这里在对话框弹出时就能算准，不必等 ReparseWorker。
        """
        from util.format.file_name import FileNameFormatter

        formatter = FileNameFormatter()

        type_ids = {
            formatter.get_type_id_from_attribute(item.attribute)
            for item in self.parse_list.get_checked_items()
        }

        return {type_id for type_id in type_ids if type_id is not None}

    def show_download_options_dialog(self):
        from ..dialog.download_options.dialog import DownloadOptionsDialog

        dialog = DownloadOptionsDialog(self.main_window, self.get_checked_type_ids())
        
        return dialog

    def on_preview_info_finished(self):
        if config.get(config.show_download_confirmation_dialog) and self._triggered_by_clipboard:
            # 重置标志位
            self._triggered_by_clipboard = False

            # 如果有选中项才会显示下载确认对话框
            if self.parse_list.get_checked_items_count() > 0:
                self.on_download()

    def on_show_duplicate_download_dialog(self, episode_info: dict, result_info: dict, done_event: Event):
        self.duplicate_download_queue.append((episode_info, result_info, done_event))

        if not self.processing_duplicate_download:
            self.processing_duplicate_download = True
            QTimer.singleShot(0, self._process_next_duplicate_download)

    def _process_next_duplicate_download(self):
        if not self.duplicate_download_queue:
            self.processing_duplicate_download = False
            return

        episode_info, result_info, done_event = self.duplicate_download_queue.popleft()

        try:
            if config.get(config.duplicate_download_resolution) != DuplicateDownloadResolution.ALWAYS_ASK:
                # 根据设置自动处理重复下载的情况，无论是跳过还是继续下载，都不再弹出对话框
                skip = (config.get(config.duplicate_download_resolution) == DuplicateDownloadResolution.SKIP)

                result_info["skip"] = skip

                if skip:
                    self.show_skip_duplicate_download_toast(episode_info.get("title", ""))

            else:
                from ..dialog.misc.duplicate_download import DuplicateDownloadDialog

                dialog = DuplicateDownloadDialog(episode_info, result_info, self.main_window)
                dialog.exec()

        finally:
            # 继续处理下一个重复下载的情况，直到队列为空
            done_event.set()
            QTimer.singleShot(0, self._process_next_duplicate_download)

    def show_skip_duplicate_download_toast(self, task_title: str):
        if not self.duplicate_download_toast_shown:
            self.duplicate_download_toast_shown = True

            signal_bus.toast.show.emit(
                ToastNotificationCategory.INFO,
                "",
                self.tr("Skipped duplicate download: {task_title}").format(task_title = task_title)
            )

            QTimer.singleShot(3000, self._reset_duplicate_download_toast_flag)

    def _reset_duplicate_download_toast_flag(self):
        self.duplicate_download_toast_shown = False

    def on_show_batch_parse_dialog(self):
        from ..dialog.misc.batch_parse import BatchParseDialog

        dialog = BatchParseDialog(self.main_window)

        if dialog.exec():
            # 开始解析前，隐藏分页组件
            self.segmented_widget.hide_pager()

            runtime.naming.current_starting_number = 1

            self.start_progress_parse_worker(dialog.payload)

    def on_show_multi_part_lists_dialog(self, item: dict):
        from ..dialog.misc.multi_part_lists import MultiPartListsDialog

        dialog = MultiPartListsDialog(item, self.main_window)
        dialog.exec()
