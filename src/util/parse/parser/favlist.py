from ...common.enum import ParserType
from ...network.request import SyncNetWorkRequest
from ..filter_url import extract_filter
from ..episode.favlist import FavlistEpisodeParser
from .base import ParserBase

from urllib.parse import urlencode
import math

class FavlistParser(ParserBase):
    def __init__(self):
        super().__init__()

        self.ps = 40

    def get_media_id(self):
        match self.find_str(r"fid|ml", self.url):
            case "fid":
                return self.find_str(r"fid=(\d+)", self.url)
            
            case "ml":
                return self.find_str(r"ml(\d+)", self.url)

    def parse(self, url: str, pn: int, get_info_data: bool = False):
        self.url = url
        self.pn = pn

        self.media_id = self.get_media_id()
        self.keyword = self.get_url_keyword()
        # 筛选条件随链接传递，未指定时使用接口默认值
        self.filters = extract_filter(url)

        self.get_favlist()

        self.set_search_keyword(self.keyword)

        if get_info_data:
            return self.info_data
        
        episode_parser = FavlistEpisodeParser(self.info_data, self.get_category_name())
        episode_parser.parse()

    def get_favlist(self):
        params = {
            "media_id": self.media_id,
            "pn": self.pn,
            "ps": self.ps,
            "keyword": self.keyword,
            "order": self.filters.get("order", "mtime"),
            "type": int(self.filters.get("type", 0)),
            "tid": int(self.filters.get("tid", 0)),
            "platform": "web",
            "web_location": "333.1387",
        }

        url = f"https://api.bilibili.com/x/v3/fav/resource/list?{urlencode(params)}"

        request = SyncNetWorkRequest(url)
        response = request.run()

        self.check_response(response)

        self.info_data = response
    
    def get_parser_type(self):
        return ParserType.FAVLIST
    
    def get_extra_data(self):
        count = self.info_data["data"]["info"]["media_count"]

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
    