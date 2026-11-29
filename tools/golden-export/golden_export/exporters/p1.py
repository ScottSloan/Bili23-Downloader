"""
P1 新增的纯函数类黄金样例（P1 执行清单第 2 项，不联网）：

- url：链接 → 解析类型（2.x `util/common/data/url_pattern.py` 的"按顺序取首个命中"），
  另附各 parser 中不发请求即可调用的 ID 提取结果（ids_reference，仅供 3.x 对照）；
- naming：12 条内置命名预设 + "以单视频下载"规则，在 2.x 预览样本（单个 / 分P / 合集）下的渲染结果；
  另加 2.x 命名相关测试中的用例。

输出结构与 pure.py 相同：{"category", "case", "compare", "input", "output", "notes"}。
"""

from __future__ import annotations

from datetime import datetime
import os
import sys

from .. import writer

CATEGORY_URL = "url"
CATEGORY_NAMING = "naming"

# ---------------------------------------------------------------------------
# url

# (样例名, 链接)。前 29 条与 parse 样例中的链接一一对应（去重后），其余取自 2.x test/test_url_pattern.py
# 与边界情况。
URL_CASES = [
    # parse 样例中的链接
    ("parse_audio_am", "https://www.bilibili.com/audio/am86055?type=2"),
    ("parse_audio_au", "https://www.bilibili.com/audio/au265804"),
    ("parse_b23", "https://b23.tv/BV1GJ411x7h7"),
    ("parse_bangumi_ep", "https://www.bilibili.com/bangumi/play/ep289986"),
    ("parse_bangumi_md", "https://www.bilibili.com/bangumi/media/md28222083"),
    ("parse_bangumi_ss", "https://www.bilibili.com/bangumi/play/ss28324"),
    ("parse_cheese", "https://www.bilibili.com/cheese/play/ss306383464"),
    ("parse_favlist", "https://www.bilibili.com/list/ml1494084578"),
    ("parse_festival", "https://www.bilibili.com/festival/2022bnj"),
    ("parse_history", "bili23://history"),
    ("parse_lesson", "https://mall.bilibili.com/lesson/play?courseId=1000625147&lessonId=180281190609920&itemId=10302975"),
    ("parse_list_season", "https://space.bilibili.com/517327498/lists/2546?type=season"),
    ("parse_list_series", "https://space.bilibili.com/517327498/lists/30574?type=series"),
    ("parse_popular_weekly", "https://www.bilibili.com/v/popular/weekly?num=1"),
    ("parse_space", "https://space.bilibili.com/517327498"),
    ("parse_video_multi_p", "https://www.bilibili.com/video/BV1HW1MzZERS"),
    ("parse_video_single", "https://www.bilibili.com/video/BV1GJ411x7h7"),
    ("parse_video_ugc_season", "https://www.bilibili.com/video/BV1SXYt6jEWs"),
    ("parse_watch_later", "bili23://watch_later"),
    # 2.x test/test_url_pattern.py
    ("t_video", "https://www.bilibili.com/video/BV1xx411c7mD"),
    ("t_bangumi_ep", "https://www.bilibili.com/bangumi/play/ep123"),
    ("t_bangumi_md", "https://www.bilibili.com/bangumi/media/md123"),
    ("t_cheese_ss", "https://www.bilibili.com/cheese/play/ss123"),
    ("t_lesson", "https://mall.bilibili.com/lesson/play?id=1"),
    ("t_popular", "https://www.bilibili.com/v/popular/weekly"),
    ("t_festival", "https://www.bilibili.com/festival/abc"),
    ("t_b23", "https://b23.tv/abcdef"),
    ("t_bili2233", "https://bili2233.cn/abcdef"),
    ("t_space_lists", "https://space.bilibili.com/123/lists"),
    ("t_space_favlist", "https://space.bilibili.com/123/favlist"),
    ("t_space", "https://space.bilibili.com/123"),
    ("t_list_ml", "https://www.bilibili.com/list/ml456"),
    ("t_list", "https://www.bilibili.com/list/456"),
    ("t_list_oid_bvid", "https://www.bilibili.com/list/456?oid=789&bvid=BV1xx411c7mD"),
    ("t_list_sid", "https://www.bilibili.com/list/456?sid=789"),
    ("t_list_sid_oid_bvid", "https://www.bilibili.com/list/456?sid=789&oid=123&bvid=BV1xx411c7mD"),
    ("t_bare_bv", "BV1xx411c7mD"),
    ("t_bare_av", "av123"),
    ("t_bare_ep", "ep456"),
    ("t_bare_ss", "ss456"),
    ("t_bare_au", "au789"),
    ("t_bare_am", "am789"),
    ("t_space_keyword", "https://space.bilibili.com/123?keyword=x"),
    ("t_favlist_keyword", "https://space.bilibili.com/123/favlist?keyword=x"),
    ("t_unknown", "https://example.com/"),
    # 边界情况
    ("e_no_scheme", "www.bilibili.com/video/BV1GJ411x7h7"),
    ("e_mobile_host", "https://m.bilibili.com/video/BV1GJ411x7h7"),
    ("e_upper_av_path", "https://www.bilibili.com/video/AV170001"),
    ("e_lower_bv", "bv1GJ411x7h7"),
    ("e_video_query", "https://www.bilibili.com/video/BV1HW1MzZERS/?p=2&spm_id_from=333.788"),
    ("e_video_fragment", "https://www.bilibili.com/video/BV1GJ411x7h7#reply123"),
    ("e_bangumi_query", "https://www.bilibili.com/bangumi/play/ss28324?from_spmid=666.25"),
    ("e_cheese_ep", "https://www.bilibili.com/cheese/play/ep1234"),
    ("e_medialist", "https://www.bilibili.com/medialist/play/517327498"),
    ("e_favlist_fid", "https://space.bilibili.com/123/favlist?fid=456&ftype=create"),
    ("e_space_video", "https://space.bilibili.com/123/video"),
    ("e_popular_num", "https://www.bilibili.com/v/popular/weekly?num=300"),
    ("e_text_around", "看看这个 https://www.bilibili.com/video/BV1GJ411x7h7 不错"),
    ("e_bare_md", "md28222083"),
    ("e_word_with_ep", "deep"),
    ("e_word_with_ss", "class"),
    ("e_word_with_av", "javascript"),
    ("e_http_scheme", "http://www.bilibili.com/video/BV1GJ411x7h7"),
    ("e_empty", ""),
]


def _ids_reference(url: str) -> dict:
    """调用各 parser 中不发请求的 ID 提取方法；抛异常时记为 null。只作 3.x 对照参考。"""
    from util.parse.parser.video import VideoParser
    from util.parse.parser.bangumi import BangumiParser
    from util.parse.parser.cheese import CheeseParser
    from util.parse.parser.audio import AudioParser
    from util.parse.parser.list import ListParser
    from util.parse.parser.favlist import FavlistParser
    from util.parse.parser.space import SpaceParser
    from util.parse.parser.popular import PopularParser

    probes = {
        "video.bvid": (VideoParser, "get_bvid"),
        "video.aid_as_bvid": (VideoParser, "get_aid"),
        "bangumi.ep_id": (BangumiParser, "get_ep_id"),
        "bangumi.season_id": (BangumiParser, "get_season_id"),
        "cheese.ep_id": (CheeseParser, "get_ep_id"),
        "cheese.season_id": (CheeseParser, "get_season_id"),
        "audio.au": (AudioParser, "get_audio_sid"),
        "audio.am": (AudioParser, "get_audio_menu_sid"),
        "list.mid": (ListParser, "get_mid"),
        "list.season_id": (ListParser, "get_season_id"),
        "list.series_id": (ListParser, "get_series_id"),
        "list.sid": (ListParser, "get_sid"),
        "list.bvid": (ListParser, "get_bvid"),
        "list.oid": (ListParser, "get_oid"),
        "favlist.media_id": (FavlistParser, "get_media_id"),
        "space.mid": (SpaceParser, "get_mid"),
        "popular.number": (PopularParser, "get_weekly_number"),
    }
    out = {}
    for key, (cls, method) in probes.items():
        try:
            p = cls()
            p.url = url
            value = getattr(p, method)()
        except Exception:  # noqa: BLE001 —— 2.x 用 ValueError 表示"无效的链接"，其余异常同样记为取不到
            value = None
        out[key] = value
    return out


def export_url():
    from util.common.data import url_patterns

    for name, url in URL_CASES:
        kind = next((t for t, pattern in url_patterns if pattern.search(url)), None)
        writer.write(CATEGORY_URL, name, compare="exact",
                     input={"url": url},
                     output={"type": kind, "ids_reference": _ids_reference(url)},
                     notes="type：按 2.x url_pattern.py:4-24 的顺序取首个命中（与 parse/worker.py:81-86 相同）；"
                           "ids_reference：各 parser 中不发请求的 ID 提取方法的返回值（仅参考，不要求等价）")


# ---------------------------------------------------------------------------
# naming

# 2.x 命名相关测试中的用例（test_rule_template.py、test_file_name.py），走完整的 FileNameFormatter
# （含字段清洗与路径规范化）。只收录草案 02 §9.1 能转写的写法。
NAMING_EXTRA = {
    "opt_p_zero": ("<P{p:02d}->{leaf_title}", {"p": 0, "leaf_title": "标题"}),
    "opt_p_one": ("<P{p:02d}->{leaf_title}", {"p": 1, "leaf_title": "标题"}),
    "opt_any_blank": ("<S{a:02d}E{b:02d}>{t}", {"a": 1, "b": 0, "t": "x"}),
    "opt_all_present": ("<S{a:02d}E{b:02d}>{t}", {"a": 1, "b": 8, "t": "x"}),
    "opt_literal_outside": ("【<{a}>】", {"a": ""}),
    "opt_literal_inside": ("<【{a}】>x", {"a": ""}),
    "opt_nested_both": ("<{a}/<{b}/>>{c}", {"a": "A", "b": "B", "c": "C"}),
    "opt_nested_inner_blank": ("<{a}/<{b}/>>{c}", {"a": "A", "b": "", "c": "C"}),
    "opt_nested_outer_blank": ("<{a}/<{b}/>>{c}", {"a": "", "b": "B", "c": "C"}),
    "opt_literal_only_collapses": ("x<-<{b}>>y", {"b": ""}),
    "opt_literal_only_kept": ("x<-<{b}>>y", {"b": "B"}),
    "escaped_braces": ("{{{t}}}", {"t": "x"}),
    "strftime_date": ("{d:%Y-%m-%d}", {"d": datetime(2026, 3, 7)}),
    "strftime_cn": ("{d:%Y年%m月%d日}", {"d": datetime(2026, 3, 7, 8, 9, 10)}),
    "strftime_full": ("{d:%Y-%m-%d_%H-%M-%S}", {"d": datetime(2026, 3, 7, 8, 9, 10)}),
    "strftime_two_digit_year": ("{d:%y%m%d}", {"d": datetime(2026, 3, 7)}),
    "pad_int_zero": ("{n:03d}", {"n": 7}),
    "pad_int_space": ("{aid:>12}", {"aid": 170001}),
    "issue461_single": ("{space_owner}/{parent_title}/<P{p:02d}->{leaf_title}",
                        {"space_owner": "UP主", "parent_title": "", "p": 0, "leaf_title": "单P标题"}),
    "issue461_multi": ("{space_owner}/{parent_title}/<P{p:02d}->{leaf_title}",
                       {"space_owner": "UP主", "parent_title": "分P稿件", "p": 1, "leaf_title": "第一段"}),
    "opt_sanitize_value": ("<{title}>", {"title": "../../etc/passwd"}),
    "opt_dir_value_slash": ("<{a}/>{b}", {"a": "x/y", "b": "n"}),
    "opt_dir_dotdot_literal": ("<{a}/../>{b}", {"a": "dir", "b": "n"}),
    "opt_all_blank": ("<{a}><{b}>", {"a": "", "b": 0}),
    "unknown_variable": ("{missing}", {"title": "x"}),
    "unknown_in_dropped_segment": ("<{parent_title}{typo}>{title}", {"parent_title": "", "title": "x"}),
    "blank_whitespace_and_dots": ("<[{a}]><({b})>{c}", {"a": "   ", "b": " . ", "c": "x"}),
    "datetime_in_optional": ("<{t:%Y}->{c}", {"t": datetime(2026, 3, 7), "c": "x"}),
}


def _render(rule, data):
    from util.format.file_name import FileNameFormatter
    f = FileNameFormatter()
    f.set_rule(rule)
    f.variable_data = data
    return f.format()


def _tz_offset_seconds(ts: int) -> int:
    local = datetime.fromtimestamp(ts)
    utc = datetime.utcfromtimestamp(ts)
    return int((local - utc).total_seconds())


def _write_naming(name, rule, data, notes, extra_input=None):
    out = _render(rule, data)
    inp = {"rule": rule, "data": writer.jsonable(data)}
    if extra_input:
        inp.update(extra_input)
    writer.write(CATEGORY_NAMING, name, compare="exact", input=inp,
                 output={"result": out, "parts": out.split(os.sep) if out else None, "os_sep": os.sep},
                 notes=notes)


def export_naming():
    from util.common.config import DefaultValue
    from util.common.enum import ConventionType
    from util.common.data.naming_convention import (
        VariableListFactory, SUPPORTED_SHAPES, _SAMPLE_TIMESTAMP, _VARIABLE_TYPE,
    )

    factory = VariableListFactory()
    presets = {ConventionType(r["type"]): r["rule"] for r in DefaultValue.naming_rule_list}
    presets_with_single = list(presets.items())
    tz = _tz_offset_seconds(_SAMPLE_TIMESTAMP)
    datetime_vars = sorted(n for n, t in _VARIABLE_TYPE.items() if t.name == "DATETIME")
    for ctype, rule in presets_with_single:
        for shape in SUPPORTED_SHAPES[ctype]:
            data = factory.build_variable_data(ctype, shape)
            _write_naming(
                f"preset_{ctype.name.lower()}_{shape.value}", rule, data,
                "2.x 内置预设（config.py:167-252）在预览样本（naming_convention.py:build_variable_data）下的渲染结果。"
                "时间变量取 _SAMPLE_TIMESTAMP 在导出机器本地时区下的值，偏移见 input.tz_offset_seconds",
                {"context": ctype.name, "shape": shape.value, "sample_timestamp": _SAMPLE_TIMESTAMP,
                 "tz_offset_seconds": tz, "datetime_vars": datetime_vars},
            )
    # "以单视频下载"（file_name.py:get_special_rule）
    data = factory.build_variable_data(ConventionType.NORMAL)
    _write_naming("preset_download_as_single_video", "{leaf_title}", data,
                  "Attribute.DOWNLOAD_AS_SINGLE_VIDEO_BIT 的强制规则（file_name.py:get_special_rule）",
                  {"context": "DOWNLOAD_AS_SINGLE_VIDEO", "shape": "single", "sample_timestamp": _SAMPLE_TIMESTAMP,
                   "tz_offset_seconds": tz, "datetime_vars": datetime_vars})
    for name, (rule, data) in NAMING_EXTRA.items():
        _write_naming(f"case_{name}", rule, data,
                      "2.x 命名测试（test_rule_template.py、test_file_name.py）中的用例，走完整的 FileNameFormatter。"
                      "output.result 为 null 表示 2.x 拒绝这条规则（未知变量等）")


ALL = [export_url, export_naming]


def run(only: set[str] | None = None):
    for fn in ALL:
        if only is not None and fn.__name__.removeprefix("export_") not in only:
            continue
        fn()
        print(f"  {fn.__name__} 完成", file=sys.stderr)
