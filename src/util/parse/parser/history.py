from ...common.enum import ParserType
from ...network.request import SyncNetWorkRequest
from ..filter_url import extract_filter
from ..episode.history import HistoryEpisodeParser
from .base import ParserBase

from urllib.parse import urlencode
import math

class HistoryParser(ParserBase):
    def __init__(self):
        super().__init__()

        self.ps = 20

    def parse(self, url: str, pn: int, get_info_data: bool = False):
        self.url = url
        self.pn = pn

        self.keyword = self.get_url_keyword()
        # 筛选条件随链接传递，未指定时使用接口默认值（0 表示不限）
        self.filters = extract_filter(url)

        self.check_login()

        self.get_history_info()

        self.set_search_keyword(self.keyword)

        if get_info_data:
            return self.info_data

        episode_parser = HistoryEpisodeParser(self.info_data.copy(), self.get_category_name())
        episode_parser.parse()

    def get_history_info(self):
        params = {
            "pn": self.pn,
            "keyword": self.keyword,
            "business": self.filters.get("business", "archive"),
            "add_time_start": int(self.filters.get("add_time_start", 0)),
            "add_time_end": int(self.filters.get("add_time_end", 0)),
            "arc_max_duration": int(self.filters.get("arc_max_duration", 0)),
            "arc_min_duration": int(self.filters.get("arc_min_duration", 0)),
            "device_type": 0,
            "web_location": "333.1391"
        }

        url = f"https://api.bilibili.com/x/web-interface/history/search?{urlencode(params)}"

        request = SyncNetWorkRequest(url, raise_for_status = self.raise_for_status)
        response = request.run()

        self.check_response(response)

        self.info_data = response
    
    def get_parser_type(self):
        return ParserType.HISTORY

    def get_extra_data(self):
        count = self.info_data["data"]["page"]["total"]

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
