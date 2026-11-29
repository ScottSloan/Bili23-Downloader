"""
纯函数类黄金样例（不联网）：wbi 签名、风控参数、文件名清洗、弹幕 XML / JSON、字幕各格式、章节文件。

输入全部是虚构的确定性数据；需要时间或随机数的地方一律固定。
输出写到 fixtures/golden/<类别>/<样例>.json，结构为
{"category", "case", "compare", "input", "output", "notes"}。
compare 取值：
- "exact"：3.x 必须逐字节一致；
- "format"：只比对格式（例如依赖 Python 随机数序列的生成器，3.x 无法也无需复刻同一序列）。
"""

from __future__ import annotations

import base64
import random
import sys
import types

from .. import writer

CATEGORY_WBI = "wbi"
CATEGORY_RISK = "risk"
CATEGORY_SANITIZE = "sanitize"
CATEGORY_DANMAKU = "danmaku"
CATEGORY_SUBTITLE = "subtitle"
CATEGORY_CHAPTER = "chapter"

# 虚构的 wbi 密钥（不是真实下发的值）
FAKE_IMG_KEY = "7cd084941338484aae1ad9425b84077c"
FAKE_SUB_KEY = "4932caff0ff746eab6f01bf08b70ac45"
FIXED_TS = 1_702_204_169


class _FrozenTime(types.ModuleType):
    def __init__(self, ts: float):
        super().__init__("time")
        import time as real
        self._ts = ts
        self.monotonic = real.monotonic
        self.sleep = real.sleep

    def time(self):
        return self._ts


# ---------------------------------------------------------------------------
def export_wbi():
    from util.common.config import config
    import util.parse.parser.base as base

    config.set(config.img_key, FAKE_IMG_KEY, save=False)
    config.set(config.sub_key, FAKE_SUB_KEY, save=False)
    real_time = base.time
    base.time = _FrozenTime(FIXED_TS)
    try:
        cases = {
            "basic": {"foo": "114", "bar": "514", "zab": 1919810},
            "strip_chars": {"keyword": "a!b'c(d)e*f", "mid": 1},
            "unicode": {"keyword": "罗翔 说刑法", "pn": 1, "ps": 40},
            "space_search": {"mid": 2, "pn": 1, "ps": 40, "tid": 0, "order": "pubdate",
                             "keyword": "", "web_location": "333.1387"},
            "playurl": {"bvid": "BV1GJ411x7h7", "cid": 137649199, "qn": 127,
                        "fnver": 0, "fnval": 4048, "fourk": 1},
            "empty_value": {"a": "", "b": 0},
        }
        for name, params in cases.items():
            out = base.enc_wbi(dict(params))
            writer.write(CATEGORY_WBI, name, compare="exact",
                         input={"params": params, "img_key": FAKE_IMG_KEY, "sub_key": FAKE_SUB_KEY,
                                "wts": FIXED_TS},
                         output={"query": out},
                         notes="enc_wbi（2.x src/util/parse/parser/base.py:120）")
        mixin = "".join((FAKE_IMG_KEY + FAKE_SUB_KEY)[i] for i in base.mixinKeyEncTab)[:32]
        writer.write(CATEGORY_WBI, "mixin_key", compare="exact",
                     input={"img_key": FAKE_IMG_KEY, "sub_key": FAKE_SUB_KEY},
                     output={"mixin_key": mixin, "table": base.mixinKeyEncTab},
                     notes="getMixinKey 重排表（Web 端公开常量）")
    finally:
        base.time = real_time


# ---------------------------------------------------------------------------
def export_risk():
    from util.common.config import config
    from util.auth.cookie import cookie_manager
    import util.common.timestamp as ts
    import util.auth.cookie as cookie_mod
    import util.common.data.exclimbwuzhi as ex

    uas = [
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
        "Chrome/131.0.0.0 Safari/537.36",
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) "
        "Version/17.0 Safari/605.1.15",
        "",
        "中文 UA ✓",
    ]
    for i, ua in enumerate(uas):
        for seed in (31, 0):
            try:
                cookie_manager.get_buvid_fp(ua, seed)
                output = {"buvid_fp": config.get(config.buvid_fp)}
            except Exception as e:  # 2.x 对非 ASCII 的 key 直接抛错，原样记录
                output = {"error": type(e).__name__}
            writer.write(CATEGORY_RISK, f"buvid_fp_{i}_seed{seed}", compare="exact",
                         input={"key": ua, "seed": seed}, output=output,
                         notes="murmur3 x64 128（2.x src/util/auth/cookie.py:63）；"
                               "key 按 ASCII 编码，非 ASCII 时 2.x 抛 UnicodeEncodeError")

    for msg in ("ts1702204169", "ts0", "", "中文"):
        writer.write(CATEGORY_RISK, f"hmac_{msg or 'empty'}", compare="exact",
                     input={"key": "XgwSnGZ1p", "message": msg},
                     output={"hex": cookie_manager.hmac_sha256("XgwSnGZ1p", msg)},
                     notes="bili_ticket 的 hexsign：HMAC-SHA256（Web 端公开常量，cookie.py:167、239）")

    # ExClimbWuzhi payload：固定毫秒时间戳与 uuid
    real_ms = ex.get_timestamp_ms if hasattr(ex, "get_timestamp_ms") else None
    ex.get_timestamp_ms = lambda: 1_702_204_169_000
    try:
        uuid = "1A2B3C4D-5E6F-7A8B-9C0D-1E2F3A4B5C6D12345infoc"
        payload = ex.get_exclimbwuzhi_payload(uas[0], uuid)
        from util.common import _json
        writer.write(CATEGORY_RISK, "exclimbwuzhi_payload", compare="exact",
                     input={"user_agent": uas[0], "uuid": uuid, "timestamp_ms": 1_702_204_169_000},
                     output={"payload": payload, "json_backend": getattr(_json, "__name__", "")},
                     notes="ExClimbWuzhi 请求体（exclimbwuzhi.py:4）。逐字节比对前先确认 JSON 序列化方式；"
                           "语义比对可解析两层 JSON 后比较")
    finally:
        if real_ms:
            ex.get_timestamp_ms = real_ms

    # _uuid / b_lsid / b_nut：依赖随机数，只比对格式
    real_get = cookie_mod.get_timestamp
    cookie_mod.get_timestamp = lambda: FIXED_TS
    try:
        samples = []
        for seed in range(3):
            random.seed(seed)
            cookie_manager.get_uuid()
            cookie_manager.get_b_lsid()
            samples.append({"seed": seed, "_uuid": config.get(config.uuid),
                            "b_lsid": config.get(config.b_lsid)})
        writer.write(CATEGORY_RISK, "uuid_b_lsid_format", compare="format",
                     input={"timestamp": FIXED_TS},
                     output={"samples": samples,
                             "_uuid_regex": r"^[0-9A-F10]{8}-[0-9A-F10]{4}-[0-9A-F10]{4}-[0-9A-F10]{4}-[0-9A-F10]{12}\d{5}infoc$",
                             "b_lsid_regex": r"^[0-9A-F]{8}_[0-9A-F]+$"},
                         notes="get_uuid / get_b_lsid（cookie.py:191-208）；随机部分不要求复刻序列")
    finally:
        cookie_mod.get_timestamp = real_get
    del ts


# ---------------------------------------------------------------------------
def export_sanitize():
    from util.format.file_name import FileNameFormatter
    from datetime import datetime
    import os

    def render(rule, data):
        f = FileNameFormatter()
        f.set_rule(rule)
        f.variable_data = data
        return f.format()

    cases = {
        "plain": ("{title}", {"title": "正常标题"}),
        "reserved_chars": ("{title}", {"title": 'a<b>c:d"e/f\\g|h?i*j'}),
        "control_chars": ("{title}", {"title": "a\x00b\x1fc\nd\te"}),
        "int_value": ("{n}", {"n": 42}),
        "datetime_default": ("{t}", {"t": datetime(2026, 3, 7, 12, 34, 56)}),
        "datetime_format_colon": ("{t:%H:%M}", {"t": datetime(2026, 3, 7, 12, 34, 56)}),
        "fill_char": ("{n:?>4}", {"n": 7}),
        "dotdot_in_value": ("{title}", {"title": "../../etc/passwd"}),
        "dotdot_segment": ("{a}/{b}", {"a": "..", "b": "evil"}),
        "leading_slash": ("/{title}", {"title": "x"}),
        "trailing_dot_space": ("{a}/{b}", {"a": "dir. ", "b": "file ."}),
        "empty_result": ("{title}", {"title": ""}),
        "only_dots": ("{title}", {"title": "..."}),
        "empty_segment": ("{a}/{b}/{c}", {"a": "x", "b": "", "c": "y"}),
        "windows_reserved_name": ("{title}", {"title": "CON"}),
        "emoji_and_fullwidth": ("{title}", {"title": "🎬 ／ 全角＊符号？"}),
        "long_title": ("{title}", {"title": "长" * 300}),
        "backslash_rule": ("{a}\\{b}", {"a": "x", "b": "y"}),
        "unicode_spaces": ("{title}", {"title": "　标题　"}),
    }
    for name, (rule, data) in cases.items():
        out = render(rule, data)
        writer.write(CATEGORY_SANITIZE, name, compare="exact",
                     input={"rule": rule, "data": writer.jsonable(data)},
                     output={"result": out, "parts": out.split(os.sep) if out else None,
                             "os_sep": os.sep},
                     notes="FileNameFormatter.format（2.x src/util/format/file_name.py:46）。"
                           "result 中的分隔符取决于平台，跨平台比对用 parts")


# ---------------------------------------------------------------------------
def _danmaku_segment() -> bytes:
    import util.misc.dm_pb2 as dm_pb2
    seg = dm_pb2.DmSegMobileReply()
    # 字段名按 2.x 的 dm_pb2（DanmakuElem：stime / size / uhash / text / date / dmid）
    elems = [
        dict(id=1, stime=1000, mode=1, size=25, color=16777215, uhash="a1b2c3d4",
             text="普通弹幕", date=1700000000, weight=5, pool=0, dmid="1", attr=0),
        dict(id=2, stime=61234, mode=4, size=18, color=16711680, uhash="0f0f0f0f",
             text="底部 & <特殊> \"字符\" '引号'", date=1700000001, weight=1, pool=1, dmid="2"),
        dict(id=3, stime=3599999, mode=5, size=36, color=65280, uhash="deadbeef",
             text="顶部含控制字符", date=1700000002, weight=10, pool=2, dmid="3"),
        dict(id=4, stime=7, mode=7, size=25, color=255, uhash="12345678",
             text='[0,0,"1-1",4.5,"高级弹幕"]', date=1700000003, weight=3, pool=2, dmid="4"),
        dict(id=5, stime=0, mode=1, size=25, color=0, uhash="00000000",
             text="stime 为 0（会被过滤）", date=1700000004, dmid="5"),
        dict(id=6, stime=5000, mode=1, size=25, color=1, uhash="ffffffff",
             text="", date=1700000005, dmid="6"),
        dict(id=7, stime=12000, mode=8, size=25, color=1, uhash="abcdef01",
             text="emoji 😀 与 ‮ 方向符", date=1700000006, dmid="7"),
        dict(id=8, stime=12001, mode=1, size=25, color=4294967295, uhash="",
             text="颜色取最大值、无 uhash", date=0, dmid=""),
    ]
    for e in elems:
        el = seg.elems.add()
        for k, v in e.items():
            if hasattr(el, k):
                setattr(el, k, v)
    return seg.SerializeToString()


def export_danmaku():
    from util.parse.additional.danmaku import DanmakuParser
    from util.parse.additional.file.danmaku_xml import DanmakuXML
    from util.common._json import dumps

    seg = _danmaku_segment()
    dict_list = DanmakuParser._proto_to_dict_list(None, [seg, b""])
    xml = DanmakuXML(dict_list, 137649199).generate()
    writer.write(CATEGORY_DANMAKU, "synthetic_xml", compare="exact",
                 input={"segments_base64": [base64.b64encode(seg).decode(), ""], "cid": 137649199},
                 output={"dict_list": dict_list, "xml": xml},
                 notes="seg.so protobuf → dict_list → XML（danmaku.py:118、danmaku_xml.py:17）")
    writer.write(CATEGORY_DANMAKU, "synthetic_json", compare="exact",
                 input={"dict_list": dict_list},
                 output={"json": dumps(dict_list, indent=2)},
                 notes="弹幕 JSON 输出（danmaku.py:87）")


# ---------------------------------------------------------------------------
def export_subtitle():
    from util.parse.additional.subtitles import SubtitlesParser
    from util.parse.additional.file.subtitle_ass import SubtitlesASS

    data = {
        "font_size": 0.4, "font_color": "#FFFFFF", "background_alpha": 0.5,
        "background_color": "#9C27B0", "Stroke": "none",
        "body": [
            {"from": 0, "to": 1.5, "location": 2, "content": "第一句"},
            {"from": 1.5, "to": 59.999, "location": 2, "content": "跨分钟 59.999"},
            {"from": 61.04, "to": 3600.5, "location": 2, "content": "超过一小时"},
            {"from": 3725.123, "to": 3726, "location": 2, "content": "两行\n字幕"},
            {"from": 4000, "to": 4001, "location": 8, "content": "特殊字符 {\\b1} <i>标签</i> & 符号"},
        ],
    }
    for fmt, fn in (("srt", SubtitlesParser._to_srt), ("lrc", SubtitlesParser._to_lrc),
                    ("txt", SubtitlesParser._to_txt), ("json", SubtitlesParser._to_json)):
        text, suffix = fn(None, data)
        writer.write(CATEGORY_SUBTITLE, f"synthetic_{fmt}", compare="exact",
                     input={"data": data}, output={"text": text, "suffix": suffix},
                     notes=f"SubtitlesParser._to_{fmt}（subtitles.py）")
    ass = SubtitlesASS(data, "样例标题").generate()
    writer.write(CATEGORY_SUBTITLE, "synthetic_ass", compare="exact",
                 input={"data": data, "title": "样例标题", "style": "2.x 默认 subtitle_style"},
                 output={"text": ass, "suffix": "ass"},
                 notes="SubtitlesASS.generate（subtitle_ass.py:26），使用 2.x 默认字幕样式")


# ---------------------------------------------------------------------------
def export_chapter():
    from util.parse.additional.chapter import ChapterParser

    class _TaskInfo:
        class Episode:
            duration = 300

    parser = ChapterParser.__new__(ChapterParser)  # 不走 __init__，只借用纯函数部分
    parser.task_info = _TaskInfo

    cases = {
        "normal": [{"from": 0, "to": 60, "content": "开场"}, {"from": 60, "to": 180, "content": "正文"},
                   {"from": 180, "to": 300, "content": "结尾"}],
        "last_to_zero": [{"from": 0, "to": 100, "content": "A"}, {"from": 100, "to": 0, "content": "B"}],
        "gap_fallback": [{"from": 0, "to": 0, "content": "A"}, {"from": 50, "to": 80, "content": "B"}],
        "escape": [{"from": 0, "to": 10, "content": "a=b;c#d\\e\nf"}],
        "invalid_skipped": [{"from": 400, "to": 0, "content": "超出时长"}],
    }
    for name, vps in cases.items():
        out = parser._to_ffmetadata(vps)
        writer.write(CATEGORY_CHAPTER, name, compare="exact",
                     input={"view_points": vps, "duration": 300}, output={"ffmetadata": out},
                     notes="ChapterParser._to_ffmetadata（chapter.py:41）")


ALL = [export_wbi, export_risk, export_sanitize, export_danmaku, export_subtitle, export_chapter]


def run(only: set[str] | None = None):
    for fn in ALL:
        if only is not None and fn.__name__.removeprefix("export_") not in only:
            continue
        fn()
        print(f"  {fn.__name__} 完成", file=sys.stderr)
