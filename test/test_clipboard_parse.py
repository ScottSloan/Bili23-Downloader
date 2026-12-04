"""
gui/interface/parse.py —— 剪贴板监控的链接识别。

剪贴板监控此前会识别所有内容：短模式在普通文本里子串命中（step1 被认成
bangumi、team123 被认成 audio），命中后还把整段剪贴板文本塞进 url_box，
含链接的句子整句送进解析必然报错。

修复后剪贴板层从文本中提取目标（完整 URL 优先，否则用 url_patterns 提取
裸 ID 或 URL 前缀），提取出的目标走和手动输入完全一样的 url_patterns 判定。
规则的匹配与顺序由 test_url_pattern.py 覆盖；这里只测剪贴板层的行为。

测试用 _FakeClipboard 而不是 QApplication.clipboard()：后者是系统真实剪贴板，
跑测试会冲掉开发者当前复制的内容，且剪贴板正被其他进程占用时结果不稳定。
"""

from PySide6.QtCore import QMimeData

import pytest


class _FakeClipboard:
    """测试专用的剪贴板替身，只提供 _parse_clipboard_url 依赖的 mimeData / text 两个方法"""

    def __init__(self):
        self._mime = None

    def set_text(self, text: str):
        self._mime = QMimeData()
        self._mime.setText(text)

    def mimeData(self):
        return self._mime

    def text(self):
        return self._mime.text() if self._mime else ""


@pytest.fixture
def parse_interface(monkeypatch):
    from gui.interface.parse import ParseInterface
    from util.common.config import config

    obj = ParseInterface.__new__(ParseInterface)

    obj.clipboard = _FakeClipboard()

    obj.download_options_dialog_opened = False
    obj._triggered_by_clipboard = False
    obj._last_clipboard_url = None
    obj._last_clipboard_parse_at = 0.0

    captured = []

    obj.url_box = type("StubUrlBox", (), {
        "setText": lambda self, text: captured.append(text),
        "text": lambda self: captured[-1] if captured else "",
    })()

    obj.on_parse = lambda: None
    obj._captured = captured

    original_get = config.get
    monkeypatch.setattr(
        config, "get",
        lambda key, *args, **kwargs: True if key is config.monitor_clipboard else original_get(key, *args, **kwargs)
    )

    return obj


def _set_clipboard(iface, text: str):
    iface.clipboard.set_text(text)


# ---- 完整 URL：从句子中提取 ----

def test_http_url_in_sentence(parse_interface):
    _set_clipboard(parse_interface, "看这个 https://www.bilibili.com/video/BV1Yb1pzDE5g 挺有意思")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["https://www.bilibili.com/video/BV1Yb1pzDE5g"]


def test_http_url_followed_by_chinese_period(parse_interface):
    _set_clipboard(parse_interface, "看 https://www.bilibili.com/video/BV1Yb1pzDE5g。不错")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://www.bilibili.com/video/BV1Yb1pzDE5g"]


def test_http_url_followed_by_chinese_char(parse_interface):
    _set_clipboard(parse_interface, "看 https://www.bilibili.com/video/BV1Yb1pzDE5g不错")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://www.bilibili.com/video/BV1Yb1pzDE5g"]


def test_http_url_with_query_keeps_params(parse_interface):
    _set_clipboard(parse_interface, "https://www.bilibili.com/video/BV1Yb1pzDE5g?p=2&t=10")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://www.bilibili.com/video/BV1Yb1pzDE5g?p=2&t=10"]


def test_b23_short_link(parse_interface):
    _set_clipboard(parse_interface, "https://b23.tv/abc123")

    assert parse_interface._parse_clipboard_url() == "b23"


def test_watchlater_url_with_query(parse_interface):
    _set_clipboard(
        parse_interface,
        "https://www.bilibili.com/list/watchlater?oid=117685610351109&bvid=BV1Yb1pzDE5g&spm_id_from=333.788"
    )

    assert parse_interface._parse_clipboard_url() == "watch_later"


# ---- 无 scheme 的链接：URL 规则命中后不能截断尾部 ----

def test_bare_b23_link_keeps_short_code(parse_interface):
    # 无 https:// 的 b23 短链：b23 规则只匹配域名，需要从匹配起点取到空白
    _set_clipboard(parse_interface, "b23.tv/AbCdEf")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["b23.tv/AbCdEf"]


def test_bare_favlist_url_keeps_query(parse_interface):
    _set_clipboard(parse_interface, "space.bilibili.com/123/favlist?fid=789")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["space.bilibili.com/123/favlist?fid=789"]


def test_bare_lists_url_keeps_id(parse_interface):
    _set_clipboard(parse_interface, "space.bilibili.com/123/lists/456?type=season")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["space.bilibili.com/123/lists/456?type=season"]


def test_bare_video_url_keeps_page_param(parse_interface):
    # www. 不在 bilibili\.com/video/ 规则的匹配范围内，m.start() 指向 bilibili.com 的 b，
    # 所以提取到的是 bilibili.com/video/...（不含 www.），能正常解析，尾部 ?p=3 保留
    _set_clipboard(parse_interface, "www.bilibili.com/video/BV1xx411c7mD?p=3")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["bilibili.com/video/BV1xx411c7mD?p=3"]


def test_bare_url_followed_by_chinese(parse_interface):
    # 无 scheme 的 URL 后面紧跟中文：尾部截断到中文前
    _set_clipboard(parse_interface, "b23.tv/AbCdEf这视频不错")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["b23.tv/AbCdEf"]


# ---- 末尾英文标点应被去除 ----

def test_http_url_trailing_period_stripped(parse_interface):
    _set_clipboard(parse_interface, "see https://b23.tv/AbCdEf.")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://b23.tv/AbCdEf"]


def test_http_url_trailing_paren_stripped(parse_interface):
    _set_clipboard(parse_interface, "[x](https://b23.tv/AbCdEf)")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://b23.tv/AbCdEf"]


def test_http_url_trailing_punct_and_comma_stripped(parse_interface):
    _set_clipboard(parse_interface, "(https://www.bilibili.com/video/BV1Yb1pzDE5g), nice")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://www.bilibili.com/video/BV1Yb1pzDE5g"]


# ' 与 * 属于 RFC 3986 的合法字符，白名单会把它们一起匹配进来，只能靠末尾清理去掉
@pytest.mark.parametrize("text", [
    "'https://b23.tv/AbCdEf'",
    "**https://b23.tv/AbCdEf**",
])
def test_http_url_trailing_quote_and_asterisk_stripped(parse_interface, text):
    _set_clipboard(parse_interface, text)

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["https://b23.tv/AbCdEf"]


# ---- 有 http 但不是 B 站：整段放弃 ----

def test_non_bilibili_url_with_bv_not_matched(parse_interface):
    _set_clipboard(parse_interface, "https://example.com/video/BV1Yb1pzDE5g")

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


def test_non_bilibili_url_without_bv_not_matched(parse_interface):
    _set_clipboard(parse_interface, "https://www.google.com")

    assert parse_interface._parse_clipboard_url() is None


# ---- 裸 BV/av：中文紧贴也识别（强特征 BV）----

def test_bare_bv_id(parse_interface):
    _set_clipboard(parse_interface, "BV1Yb1pzDE5g")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["BV1Yb1pzDE5g"]


def test_bv_id_with_trailing_text(parse_interface):
    _set_clipboard(parse_interface, "BV1Yb1pzDE5g 这是标题")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["BV1Yb1pzDE5g"]


def test_bv_id_adjacent_to_chinese(parse_interface):
    _set_clipboard(parse_interface, "看看BV1Yb1pzDE5g吧")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["BV1Yb1pzDE5g"]


# ---- 裸弱特征：独立复制识别 ----

def test_bare_ep_id(parse_interface):
    _set_clipboard(parse_interface, "ep123")

    assert parse_interface._parse_clipboard_url() == "bangumi"
    assert parse_interface._captured == ["ep123"]


def test_bare_am_id(parse_interface):
    _set_clipboard(parse_interface, "am789")

    assert parse_interface._parse_clipboard_url() == "audio"


def test_bare_av_id(parse_interface):
    _set_clipboard(parse_interface, "av123")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["av123"]


def test_ss_id_with_trailing_chinese(parse_interface):
    _set_clipboard(parse_interface, "ss123 是第几集")

    assert parse_interface._parse_clipboard_url() == "bangumi"


# ---- 弱特征内嵌中文/英文：不识别 ----

@pytest.mark.parametrize("text", [
    "用md5校验",
    "这个文件用md5做哈希",
    "am5月",
    "评分ep123很高",
    "音乐am789不错",
    "step1 finish",
    "class1 setup",
    "team123",
    "看看av123吧",
    "看这个av1230",
    "av123看",
])
def test_weak_id_inside_text_not_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


# ---- 英文单词里的 av/bv 子串不识别 ----

@pytest.mark.parametrize("text", [
    "have a nice day",
    "save file",
    "java code",
    "avatar image",
    "obvious",
    "subversion",
    "bravo123",
])
def test_english_word_av_bv_not_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


# ---- 其他符号 ----

@pytest.mark.parametrize("text, expected", [
    ("快看https://b23.tv/AbCdEf……", "https://b23.tv/AbCdEf"),
    ("https://b23.tv/AbCdEf——太好笑了", "https://b23.tv/AbCdEf"),
    ("https://b23.tv/AbCdEf😂", "https://b23.tv/AbCdEf"),
])
def test_url_trailing_cjk_punctuation_stripped(parse_interface, text, expected):
    _set_clipboard(parse_interface, text)

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == [expected]


# ---- 其他普通文本 ----

@pytest.mark.parametrize("text", [
    "",
    "   ",
    "今天天气不错",
])
def test_plain_text_not_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


# ---- 去抖键存 target 而非整段文本 ----

def test_debounce_keys_on_target_not_full_text(parse_interface, monkeypatch):
    monkeypatch.setattr("gui.interface.parse.time.monotonic", lambda: 1000.0)

    _set_clipboard(parse_interface, "看这个 https://www.bilibili.com/video/BV1Yb1pzDE5g 挺好")
    first = parse_interface._parse_clipboard_url()

    assert first == "video"

    _set_clipboard(parse_interface, "另一个前缀 https://www.bilibili.com/video/BV1Yb1pzDE5g 另一个后缀")
    second = parse_interface._parse_clipboard_url()

    assert second is None
