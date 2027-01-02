from ...common.enum import ParserType
from ...network.request import SyncNetWorkRequest
from ..filter_url import extract_filter
from ..episode.watch_later import WatchLaterEpisodeParser
from .base import ParserBase

import math

class WatchLaterParser(ParserBase):
    def __init__(self):
        super().__init__()

        self.ps = 20

    def parse(self, url: str, pn: int, get_info_data: bool = False):
        self.url = url
        self.pn = pn

        self.keyword = self.get_url_keyword()
        # 筛选条件随链接传递，未指定时使用接口默认值
        self.filters = extract_filter(url)

        self.check_login()

        self.get_history_info()

        self.set_search_keyword(self.keyword)

        # 链接里带 bvid 时，记下来交给解析列表定位并勾选，与合集播放页链接一致。
        # 稍后再看接口返回的列表项本来就有 bvid，不需要像合集那样反查视频
        if bvid := self.get_bvid():
            self.info_data["data"]["_current_bvid"] = bvid

        if get_info_data:
            return self.info_data

        episode_parser = WatchLaterEpisodeParser(self.info_data.copy(), self.get_category_name())
        episode_parser.parse()

    def get_bvid(self):
        # 只在查询串的 bvid 参数上匹配：播放页链接里 "bvid=" 本身就含 "bv"，
        # 用 (?:BV|bv)\w+ 在整条链接里搜会先命中它、取回 "bvid"
        return self.find_str(r"bvid=([Bb][Vv][0-9A-Za-z]+)", self.url, check = False)

    def get_history_info(self):
        params = {
            "pn": self.pn,
            "ps": self.ps,
            "viewed": self.filters.get("viewed", 0),
            # 稍后再看接口的关键词参数名为 key，与其他接口的 keyword 不同
            "key": self.keyword,
            "asc": self.filters.get("asc", False),
            "need_split": True,
            "web_location": "333.881"
        }

        url = f"https://api.bilibili.com/x/v2/history/toview/web?{self.enc_wbi(params)}"

        request = SyncNetWorkRequest(url, raise_for_status = self.raise_for_status)
        response = request.run()

        self.check_response(response)

        self.info_data = response

    def get_parser_type(self):
        return ParserType.WATCH_LATER
    
    def get_extra_data(self):
        count = self.info_data["data"]["count"]

        return {
            "pagination": True,
            "pagination_data": {
                "total_pages": math.ceil(count / self.ps),
                "total_items": count,
                "current_page": self.pn
            },
            "server_search": True,
            "keyword": self.keyword
        }
