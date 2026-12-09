"""
gui/interface/parse.py —— 剪贴板监控的链接识别。

剪贴板监控此前会识别所有内容：短模式在普通文本里子串命中（step1 被认成
bangumi、team123 被认成 audio），命中后还把整段剪贴板文本塞进 url_box，
含链接的句子整句送进解析必然报错。

修复后剪贴板层只认强信号：带协议头的 B 站链接可以出现在句子中间；不带协议头的
链接与 BV 号必须整段就是它本身，不再从任意文本里往外抠（「编码选 AV1」「md5 校验」
「see ep1」这类用空格隔开的词，靠边界约束挡不住）。av / ep / ss / md / am / au
这类弱特征裸 ID 即使整段就是它也不自动识别。程序自己写进剪贴板的内容、
超长文本一律不识别。提取出的目标走和手动输入完全一样的 url_patterns 判定。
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
        self.owned = False

    def set_text(self, text: str):
        self._mime = QMimeData()
        self._mime.setText(text)

    def mimeData(self):
        return self._mime

    def text(self):
        return self._mime.text() if self._mime else ""

    def ownsClipboard(self):
        return self.owned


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


# ---- 无 scheme 的链接：整段就是链接时原样保留 ----

def test_bare_b23_link_keeps_short_code(parse_interface):
    # 无 https:// 的 b23 短链：b23 规则只匹配域名，短码必须随整段一起保留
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
    _set_clipboard(parse_interface, "www.bilibili.com/video/BV1xx411c7mD?p=3")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["www.bilibili.com/video/BV1xx411c7mD?p=3"]


def test_bare_url_surrounding_whitespace_and_trailing_period(parse_interface):
    _set_clipboard(parse_interface, "  b23.tv/AbCdEf.\n")

    parse_interface._parse_clipboard_url()

    assert parse_interface._captured == ["b23.tv/AbCdEf"]


# 不带协议头的链接夹在句子里不认：「UP 主空间在 space.bilibili.com/12345 里」这种
# 只是在提到一个地址，报错日志里的请求路径同理
@pytest.mark.parametrize("text", [
    "b23.tv/AbCdEf这视频不错",
    "UP 主空间在 space.bilibili.com/12345 里",
    "GET www.bilibili.com/festival/2026 403",
])
def test_bare_url_inside_text_not_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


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


# ---- 裸 BV 号：整段就是它时识别 ----

def test_bare_bv_id(parse_interface):
    _set_clipboard(parse_interface, "BV1Yb1pzDE5g")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["BV1Yb1pzDE5g"]


def test_bare_bv_id_surrounding_whitespace(parse_interface):
    _set_clipboard(parse_interface, "\tBV1Yb1pzDE5g \r\n")

    assert parse_interface._parse_clipboard_url() == "video"
    assert parse_interface._captured == ["BV1Yb1pzDE5g"]


# BV 号固定 12 位、误判概率低，但夹在文本里同样不认：日志行、报错信息里的 BV 号不是"想下载"
@pytest.mark.parametrize("text", [
    "BV1Yb1pzDE5g 这是标题",
    "看看BV1Yb1pzDE5g吧",
    "[2026-12-09 10:00:01] INFO 检测到复制链接，已自动解析，链接: BV1Yb1pzDE5g",
])
def test_bv_id_inside_text_not_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


# ---- 弱特征裸 ID：整段就是它也不自动识别 ----

# 前缀短、数字长度不固定，双击选中「AV1」「md5」这样一个词复制就会命中。
# 这些 ID 只能手动输入或「粘贴并解析」，自动识别宁可漏掉
@pytest.mark.parametrize("text", [
    "av123",
    "AV1",
    "ep123",
    "ss456",
    "md5",
    "am789",
    "au3",
])
def test_weak_bare_id_not_auto_matched(parse_interface, text):
    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


def test_weak_id_in_bilibili_url_still_matched(parse_interface):
    # 只是裸 ID 不认，带协议头的链接里的 ep 号不受影响
    _set_clipboard(parse_interface, "https://www.bilibili.com/bangumi/play/ep123")

    assert parse_interface._parse_clipboard_url() == "bangumi"


# ---- 弱特征夹在文本里：紧贴或用空格隔开都不识别 ----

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
    "ss123 是第几集",
    # 以下是用空格、标点与正文隔开的词：边界约束挡不住，只能靠"整段才认"
    "视频编码选 AV1 还是 HEVC？",
    "codec: AV1",
    "ffmpeg -c:v libaom-av1",
    "hashlib.md5(data).hexdigest()",
    "文件的 md5 校验不一致",
    "第 2 季 ep3 更新了吗",
    "see ep1 and ep2",
    "ss1 屏幕截图",
    "会议 9:00 am1 号楼",
    "au3 音频",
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


# ---- 程序自己写进剪贴板的内容不识别 ----

def test_own_clipboard_content_ignored(parse_interface):
    # 解析列表「查看元数据」复制出的文本带着该项的 url，不挡掉会把当前列表整个换掉
    parse_interface.clipboard.owned = True

    _set_clipboard(parse_interface, "bvid: BV1Yb1pzDE5g\nurl: https://www.bilibili.com/video/BV1Yb1pzDE5g")

    assert parse_interface._parse_clipboard_url() is None
    assert parse_interface._captured == []


# ---- 超长文本不识别 ----

def test_overlong_text_ignored(parse_interface):
    from gui.interface.parse import CLIPBOARD_MAX_CHARS

    text = "正文" * CLIPBOARD_MAX_CHARS + " https://www.bilibili.com/video/BV1Yb1pzDE5g"

    _set_clipboard(parse_interface, text)

    assert parse_interface._parse_clipboard_url() is None


def test_share_text_within_limit(parse_interface):
    # App 分享文案：标题（上限 80 字）加一条短链，必须落在长度上限之内
    title = "标" * 80

    _set_clipboard(parse_interface, f"【{title}-哔哩哔哩】 https://b23.tv/AbCdEf")

    assert parse_interface._parse_clipboard_url() == "b23"
    assert parse_interface._captured == ["https://b23.tv/AbCdEf"]
