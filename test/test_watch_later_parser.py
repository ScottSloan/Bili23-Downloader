"""
util/parse/parser/watch_later.py —— 从稍后再看链接里提取 bvid。

稍后再看链接有两种形态：

    https://www.bilibili.com/list/watchlater                       （不带视频）
    https://www.bilibili.com/list/watchlater?oid=…&bvid=BV…        （带视频）

带 bvid 时由 WatchLaterParser.parse 写进 info_data["data"]["_current_bvid"]，
WatchLaterEpisodeParser 据此定位并勾选列表里的那个视频，与合集播放页链接
（www.bilibili.com/list/{mid}?oid=…&bvid=…）行为一致。
"""

from util.parse.parser.watch_later import WatchLaterParser

import pytest


def make_parser(url: str) -> WatchLaterParser:
    parser = WatchLaterParser()
    parser.url = url

    return parser


# ---- get_bvid：纯 URL 提取，不需要网络 ----

@pytest.mark.parametrize("url, expected", [
    ("https://www.bilibili.com/list/watchlater?oid=117685610351109&bvid=BV1Yb1pzDE5g&spm_id_from=333.788",
     "BV1Yb1pzDE5g"),

    ("https://www.bilibili.com/list/watchlater?bvid=BV1Yb1pzDE5g",
     "BV1Yb1pzDE5g"),

    ("https://www.bilibili.com/list/watchlater?oid=123&bvid=BV1xx411c7mD",
     "BV1xx411c7mD"),

    # 小写 bv 前缀也接受，真实链接里 B 站两种写法都有
    ("https://www.bilibili.com/list/watchlater?bvid=bv1Yb1pzDE5g",
     "bv1Yb1pzDE5g"),
])
def test_get_bvid_from_url(url, expected):
    assert make_parser(url).get_bvid() == expected


@pytest.mark.parametrize("url", [
    "https://www.bilibili.com/list/watchlater",
    "https://www.bilibili.com/list/watchlater?oid=117685610351109",
    "https://www.bilibili.com/list/watchlater/",
])
def test_get_bvid_absent(url):
    # 链接里没有 bvid 参数时返回 None，解析列表不会定位任何条目
    assert make_parser(url).get_bvid() is None


def test_get_bvid_does_not_match_bvid_keyword():
    r"""
    链接里没有 bvid 参数时不能命中 "bvid" 这个字面。

    get_bvid 的注释里说过：播放页链接里 "bvid=" 本身就含 "bv"，
    如果用 (?:BV|bv)\w+ 在整条链接里搜会先命中它、取回 "bvid"。
    这里用 r"bvid=([Bb][Vv][0-9A-Za-z]+)" 锚定在 bvid= 参数上，
    所以只有真正带了 BV 号的链接才会命中。
    """
    url = "https://www.bilibili.com/list/watchlater?bvid="

    assert make_parser(url).get_bvid() is None


# ---- parse：get_bvid 的结果写进 _current_bvid ----

def test_parse_writes_current_bvid(monkeypatch):
    """
    parse 把 get_bvid 的结果写进 info_data["data"]["_current_bvid"]。

    get_history_info 发网络请求、check_login 在未登录时抛异常，
    这里都替换掉，只测 URL 提取 → 写入这条链路。
    """
    def fake_get_history_info(self):
        self.info_data = {"data": {"list": [], "count": 0}}

    monkeypatch.setattr(WatchLaterParser, "check_login", lambda self: None)
    monkeypatch.setattr(WatchLaterParser, "get_history_info", fake_get_history_info)

    parser = WatchLaterParser()

    parser.parse(
        "https://www.bilibili.com/list/watchlater?oid=123&bvid=BV1Yb1pzDE5g",
        1,
        get_info_data = True,
    )

    assert parser.info_data["data"]["_current_bvid"] == "BV1Yb1pzDE5g"


def test_parse_without_bvid_does_not_write_current(monkeypatch):
    """链接不带 bvid 时不写 _current_bvid，解析列表不定位任何条目"""
    def fake_get_history_info(self):
        self.info_data = {"data": {"list": [], "count": 0}}

    monkeypatch.setattr(WatchLaterParser, "check_login", lambda self: None)
    monkeypatch.setattr(WatchLaterParser, "get_history_info", fake_get_history_info)

    parser = WatchLaterParser()

    parser.parse("https://www.bilibili.com/list/watchlater", 1, get_info_data = True)

    assert "_current_bvid" not in parser.info_data["data"]

    def test_parse_writes_current_bvid_to_signal(self, parse_result, monkeypatch):
        """
        端到端：WatchLaterParser.parse 写入 _current_bvid，经 episode parser
        转成 current_episode_data，最终出现在 update_parse_list 信号第四项。

        test_watch_later_parser.py 测了「写」和「读」两端，这里补一条真正走通
        的信号链路，防止两端各自正确但接不上。
        """
        from util.parse.parser.watch_later import WatchLaterParser

        def fake_get_history_info(self):
            self.info_data = {"data": {"list": [
                {"aid": 1, "bvid": "BV1Yb1pzDE5g", "cid": 11, "pic": "c1",
                 "duration": 60, "pubdate": 1700000000, "add_at": 1700000100,
                 "title": "稍后看A"},
            ]}}

        monkeypatch.setattr(WatchLaterParser, "check_login", lambda self: None)
        monkeypatch.setattr(WatchLaterParser, "get_history_info", fake_get_history_info)

        parser = WatchLaterParser()
        parser.parse(
            "https://www.bilibili.com/list/watchlater?oid=123&bvid=BV1Yb1pzDE5g",
            1,
        )

        assert len(parse_result) == 1
        _, _, _, current = parse_result[0]

        assert current == ("bvid", "BV1Yb1pzDE5g")