"""
util/parse/filter_url.py —— 列表筛选参数与链接的互转，以及四个解析器对筛选参数的读取。

筛选条件沿用关键词搜索的机制：随链接传递，翻页、自动解析分页、解析历史都直接复用
链接。这里覆盖两层：

1. 纯函数：白名单、提取、写回、与其他参数共存；
2. 解析器：链接里的筛选参数确实进了发往 B 站接口的查询串，缺省时沿用原有默认值。
"""

from urllib.parse import urlencode

from util.parse.filter_url import (
    get_filter_params, get_type_filter_params,
    support_filter, extract_filter, set_filter_param,
)
from util.parse.search_url import build_search_url, extract_keyword

import pytest


SPACE = "https://space.bilibili.com/123"
FAVLIST = "https://space.bilibili.com/123/favlist?fid=456"
HISTORY = "bili23://history"
WATCH_LATER = "bili23://watch_later"
VIDEO = "https://www.bilibili.com/video/BV1xx411c7mD"
COLLECTION = "https://www.bilibili.com/list/456"


class TestWhitelist:
    @pytest.mark.parametrize(
        "url, expected",
        [
            (SPACE, {"tid", "order"}),
            (FAVLIST, {"tid", "order", "type"}),
            (HISTORY, {"business", "add_time_start", "add_time_end", "arc_min_duration", "arc_max_duration"}),
            (WATCH_LATER, {"viewed", "asc"}),
        ],
    )
    def test_supported_types(self, url, expected):
        assert support_filter(url) is True
        assert set(get_type_filter_params(url)) == expected

    @pytest.mark.parametrize("url", [VIDEO, COLLECTION, "https://example.com/"])
    def test_unsupported_types(self, url):
        assert support_filter(url) is False
        assert get_type_filter_params(url) == {}

    def test_unknown_parser_type_has_empty_params(self):
        assert get_filter_params("video") == {}


class TestExtract:
    def test_absent_returns_empty(self):
        assert extract_filter(SPACE) == {}

    def test_reads_declared_params(self):
        assert extract_filter(f"{SPACE}?tid=17&order=click") == {"tid": "17", "order": "click"}

    def test_ignores_params_outside_whitelist(self):
        # 空格链接只认 tid/order，混进来的业务参数不能传给接口
        assert extract_filter(f"{SPACE}?viewed=1&business=pgc") == {}

    def test_watch_later_booleans(self):
        assert extract_filter(f"{WATCH_LATER}?viewed=1&asc=1") == {"viewed": True, "asc": True}
        assert extract_filter(f"{WATCH_LATER}?viewed=0&asc=0") == {"viewed": False, "asc": False}

    def test_empty_value_is_treated_as_absent(self):
        assert extract_filter(f"{SPACE}?tid=&order=") == {}

    @pytest.mark.parametrize("url", [VIDEO, COLLECTION])
    def test_unsupported_url_returns_empty(self, url):
        assert extract_filter(f"{url}?tid=17") == {}


class TestSetParam:
    def test_write_and_read_back(self):
        result = set_filter_param(SPACE, "tid", 17)
        assert extract_filter(result) == {"tid": "17"}

    def test_overwrite_existing_value(self):
        assert extract_filter(set_filter_param(f"{SPACE}?tid=1", "tid", 17)) == {"tid": "17"}

    @pytest.mark.parametrize("value", ["", None, False])
    def test_clear_removes_param(self, value):
        result = set_filter_param(f"{SPACE}?tid=17", "tid", value)
        assert "tid" not in result

    def test_boolean_param_written_as_true(self):
        result = set_filter_param(WATCH_LATER, "asc", True)
        assert "asc=true" in result
        assert extract_filter(result) == {"asc": True}

    def test_param_not_in_whitelist_is_ignored(self):
        assert set_filter_param(SPACE, "business", "pgc") == SPACE
        assert set_filter_param(VIDEO, "tid", 17) == VIDEO

    def test_preserves_keyword_and_other_params(self):
        url = build_search_url(SPACE, "测试")
        result = set_filter_param(url, "tid", 17)

        assert extract_filter(result) == {"tid": "17"}
        assert extract_keyword(result) == "测试"

    def test_roundtrip_across_types(self):
        url = set_filter_param(set_filter_param(FAVLIST, "order", "click"), "type", 2)
        assert extract_filter(url) == {"order": "click", "type": "2"}
        assert "fid=456" in url


class TestParserRequests:
    """解析器读到的筛选参数确实进入了发给 B 站接口的查询串；缺省时保持原有默认值"""

    def test_space_defaults(self, monkeypatch):
        from util.parse.parser.space import SpaceParser

        captured = _capture_space_request(monkeypatch)

        SpaceParser().parse(SPACE, 2, get_info_data = True)

        params = captured[0]
        assert params["pn"] == "2"
        assert params["tid"] == "0"
        assert params["order"] == "pubdate"
        assert params["keyword"] == ""

    def test_space_filters_passed_through(self, monkeypatch):
        from util.parse.parser.space import SpaceParser

        captured = _capture_space_request(monkeypatch)

        SpaceParser().parse(f"{SPACE}?tid=17&order=click", 1, get_info_data = True)

        params = captured[0]
        assert params["tid"] == "17"
        assert params["order"] == "click"

    def test_favlist_defaults(self, monkeypatch):
        from util.parse.parser.favlist import FavlistParser

        captured = _capture_request(monkeypatch, "favlist")

        FavlistParser().parse(FAVLIST, 1, get_info_data = True)

        sent = captured[0]
        assert sent["media_id"] == "456"   # 保留 fid=456 这一原有参数
        assert sent["pn"] == "1"
        assert sent["keyword"] == ""
        assert sent["order"] == "mtime"
        assert sent["type"] == "0"
        assert sent["tid"] == "0"

    def test_favlist_filters_passed_through(self, monkeypatch):
        from util.parse.parser.favlist import FavlistParser

        captured = _capture_request(monkeypatch, "favlist")

        FavlistParser().parse(f"{FAVLIST}&tid=17&order=click&type=2", 1, get_info_data = True)

        sent = captured[0]
        assert sent["tid"] == "17"
        assert sent["order"] == "click"
        assert sent["type"] == "2"
        assert sent["media_id"] == "456"

    def test_history_defaults(self, monkeypatch):
        from util.parse.parser.history import HistoryParser

        captured = _capture_request(monkeypatch, "history")

        HistoryParser().parse(HISTORY, 1, get_info_data = True)

        sent = captured[0]
        assert sent["business"] == "archive"
        assert sent["add_time_start"] == "0"
        assert sent["add_time_end"] == "0"
        assert sent["arc_max_duration"] == "0"
        assert sent["arc_min_duration"] == "0"

    def test_history_filters_passed_through(self, monkeypatch):
        from util.parse.parser.history import HistoryParser

        captured = _capture_request(monkeypatch, "history")

        HistoryParser().parse(
            f"{HISTORY}?business=pgc&add_time_start=100&add_time_end=200&arc_min_duration=60&arc_max_duration=3600",
            1,
            get_info_data = True,
        )

        sent = captured[0]
        assert sent["business"] == "pgc"
        assert sent["add_time_start"] == "100"
        assert sent["add_time_end"] == "200"
        assert sent["arc_min_duration"] == "60"
        assert sent["arc_max_duration"] == "3600"

    def test_watch_later_defaults(self, monkeypatch):
        from util.parse.parser.watch_later import WatchLaterParser

        payload = _capture_watch_later_request(monkeypatch)

        WatchLaterParser().parse(WATCH_LATER, 1, get_info_data = True)

        assert payload["viewed"] == 0
        assert payload["asc"] is False
        assert payload["ps"] == 20

    def test_watch_later_filters_passed_through(self, monkeypatch):
        from util.parse.parser.watch_later import WatchLaterParser

        payload = _capture_watch_later_request(monkeypatch)

        WatchLaterParser().parse(f"{WATCH_LATER}?viewed=1&asc=1", 1, get_info_data = True)

        assert payload["viewed"] is True
        assert payload["asc"] is True

    def test_unsupported_params_never_reach_any_request(self, monkeypatch):
        from util.parse.parser.space import SpaceParser
        from util.parse.parser.favlist import FavlistParser
        from util.parse.parser.history import HistoryParser
        from util.parse.parser.watch_later import WatchLaterParser

        space_captured = _capture_space_request(monkeypatch)
        SpaceParser().parse(f"{SPACE}?viewed=1&business=pgc&type=2", 1, get_info_data = True)
        assert space_captured[0]["tid"] == "0"

        fav_captured = _capture_request(monkeypatch, "favlist")
        FavlistParser().parse(f"{FAVLIST}&viewed=1&business=pgc", 1, get_info_data = True)
        assert fav_captured[0]["type"] == "0"

        history_captured = _capture_request(monkeypatch, "history")
        HistoryParser().parse(f"{HISTORY}?tid=17&order=click", 1, get_info_data = True)
        assert history_captured[0]["business"] == "archive"

        payload = _capture_watch_later_request(monkeypatch)
        WatchLaterParser().parse(f"{WATCH_LATER}?tid=17&business=pgc", 1, get_info_data = True)
        assert payload["viewed"] == 0


def _parse_query(url: str) -> dict:
    # keep_blank_values：空字符串参数（如未指定关键词时的 keyword=）也要保留，才能断言默认值
    from urllib.parse import urlparse, parse_qs

    return {k: v[0] for k, v in parse_qs(urlparse(url).query, keep_blank_values = True).items()}


def _stub_login(monkeypatch, module):
    """历史记录、稍后再看解析前要求已登录，把校验换成通过"""
    monkeypatch.setattr(module.ParserBase, "check_login", lambda self: None)


def _capture_space_request(monkeypatch):
    """替换个人空间解析器的请求，记录发向投稿列表接口的查询参数"""
    from util.parse.parser import space as space_module

    seen: list[dict] = []

    class StubRequest:
        def __init__(self, url, **kwargs):
            self.url = url

        def run(self):
            if "arc/search" in self.url:
                seen.append(_parse_query(self.url))
                return {"code": 0, "data": {"list": {"vlist": []}, "page": {"count": 0}, "info": {"name": "某UP主", "mid": 123}}}
            return {"code": 0, "data": {"card": {"name": "某UP主"}}}

    monkeypatch.setattr(space_module, "SyncNetWorkRequest", StubRequest)
    # 投稿列表接口带 wbi 签名，这里不生成真实签名，直接把待签名的查询串拼回地址
    monkeypatch.setattr(
        space_module.SpaceParser,
        "enc_wbi",
        lambda self, params: urlencode(params),
    )

    return seen


def _capture_request(monkeypatch, module_name: str):
    """替换收藏夹/历史解析器的请求，记录查询参数并回一个最小可解析响应"""
    import importlib

    module = importlib.import_module(f"util.parse.parser.{module_name}")
    seen: list[dict] = []

    class StubRequest:
        def __init__(self, url, **kwargs):
            self.url = url

        def run(self):
            seen.append(_parse_query(self.url))
            return {"code": 0, "data": {}}

    monkeypatch.setattr(module, "SyncNetWorkRequest", StubRequest)

    if module_name == "history":
        _stub_login(monkeypatch, module)

    return seen


def _capture_watch_later_request(monkeypatch):
    """稍后再看接口用 wbi 签名，截获 enc_wbi 收到的原始参数"""
    from util.parse.parser import watch_later as watch_later_module

    captured: dict = {}

    def fake_enc_wbi(self, params):
        captured.update(params)
        captured["_signed"] = True
        return ""

    class StubRequest:
        def __init__(self, url, **kwargs):
            self.url = url

        def run(self):
            return {"code": 0, "data": {"list": [], "count": 0}}

    monkeypatch.setattr(watch_later_module, "SyncNetWorkRequest", StubRequest)
    _stub_login(monkeypatch, watch_later_module)
    monkeypatch.setattr(watch_later_module.WatchLaterParser, "enc_wbi", fake_enc_wbi)

    return captured
