from PySide6.QtCore import QRunnable

from ...parse.episode.bangumi import BangumiEpisodeParser
from ...parse.episode.tree import EpisodeData, Attribute
from ...parse.episode.cheese import CheeseEpisodeParser
from ...parse.episode.video import VideoEpisodeParser
from ...parse.parser.base import ParserBase

from ...common.data.bangumi_type import bangumi_type_map
from ...common.enum import ToastNotificationCategory
from ...common.signal_bus import signal_bus
from ...common.translator import Translator

from ...network.request import SyncNetWorkRequest

import logging

logger = logging.getLogger(__name__)


class ReparseWorker(QRunnable, ParserBase):
    def __init__(self, episode_info: dict, show_toast: bool = False, options: dict = None):
        super().__init__()

        self.info_data: dict = None
        self.episode_info: dict = episode_info
        self.original_episode_data: dict = None
        self.show_toast = show_toast
        # 发起本次下载时指定的选项，二次解析完成后要原样带回 create()
        self.options = options

    def run(self):
        try:
            self.original_episode_data = EpisodeData.get_episode_data(self.episode_info.get("episode_id"))

            episode_node = self.parse_episode_node_info()

            children = episode_node.get_all_children(to_dict = True)

            self.inherit_entry_times(children)

            signal_bus.download.create_task.emit(children, self.show_toast, self.options)

        except Exception as e:
            logger.exception("解析下载任务失败： %s", self.episode_info.get("title", ""))

            if self.show_toast:
                signal_bus.toast.show_long_message.emit(
                    ToastNotificationCategory.ERROR,
                    Translator.ERROR_MESSAGES("PARSE_FAILED"),
                    str(e)
                )

    # 只属于「这条条目出现在哪个列表里」的时间，稿件详情接口里没有
    ENTRY_TIME_KEYS = ("favtime", "viewtime")

    def inherit_entry_times(self, children: list):
        """
        把发起下载的那条条目上的收藏 / 观看时间回填到二次解析出的子条目上

        收藏时间（收藏夹、稍后再看）与观看时间（历史记录）是列表接口逐条给出的，
        只写在列表里那个 TreeItem 上；共享的 EpisodeData 一个来源只有一份，存不下逐条的时间。
        二次解析改用稿件详情接口重建条目，那里根本没有这两个字段，TreeItem 取默认值 0，
        命名规则里的 {fav_time} 就成了 1970-01-01（#582）。

        分P与合集展开出的子条目共用外层条目的时间：它们在列表里本来就只占一行。
        只补 0 值，解析器哪天自己给出了时间，以解析器为准。
        """
        for key in self.ENTRY_TIME_KEYS:
            value = self.episode_info.get(key, 0)

            if not value:
                continue

            for child in children:
                if not child.get(key):
                    child[key] = value

    def parse_episode_node_info(self):
        if self.episode_info.get("attribute", 0) & Attribute.VIDEO_BIT:
            episode_parser = self.parse_video_info()

        elif self.episode_info.get("attribute", 0) & Attribute.BANGUMI_BIT:
            episode_parser = self.parse_bangumi_info()

        elif self.episode_info.get("attribute", 0) & Attribute.CHEESE_BIT:
            episode_parser = self.parse_cheese_info()

        else:
            # 条目标了 NEED_PARSE_BIT 却一个媒体形态位都没有，解析器认不出这是什么。
            # 这里以前没有分支：episode_parser 未绑定，抛出的 UnboundLocalError
            # 被 run() 的 except 原样塞进提示框，用户看到的是「局部变量
            # episode_parser 未绑定」—— 一句对定位毫无帮助的 Python 内部信息
            raise RuntimeError(Translator.ERROR_MESSAGES("UNSUPPORTED_ENTRY_TYPE"))

        return episode_parser.parse(update_episode_list = False)

    def parse_video_info(self):
        bvid = self.episode_info.get("bvid")

        self.get_video_info(bvid)

        return VideoEpisodeParser(self.info_data, "USER_UPLOADS", kwargs = self.get_kwargs(bvid))

    def parse_bangumi_info(self):
        ep_id = self.episode_info.get("ep_id")

        self.get_bangumi_info(ep_id)

        category_name = bangumi_type_map.get(self.info_data["result"]["type"])

        return BangumiEpisodeParser(self.info_data, category_name, kwargs = self.get_kwargs(ep_id))

    def parse_cheese_info(self):
        season_id = self.episode_info.get("ep_id")

        self.get_cheese_info(season_id)

        return CheeseEpisodeParser(self.info_data, "COURSE", kwargs = self.get_kwargs(season_id))

    def get_kwargs(self, target_episode_info: str | int):
        return {
            "target_episode_info": target_episode_info,
            "target_episode_data_id": self.episode_info.get("episode_id"),
            "target_attribute": self.episode_info.get("attribute") & ~Attribute.NEED_PARSE_BIT,
            "target_number": self.episode_info.get("number")
        }

    def get_video_info(self, bvid: str):
        params = {
            "bvid": bvid
        }

        url = f"https://api.bilibili.com/x/web-interface/wbi/view?{self.enc_wbi(params)}"

        request = SyncNetWorkRequest(url)
        response = request.run()

        self.check_response(response)

        self.info_data = response

    def get_bangumi_info(self, ep_id: str):
        url = f"https://api.bilibili.com/pgc/view/web/season?ep_id={ep_id}"

        request = SyncNetWorkRequest(url)
        response = request.run()

        self.check_response(response)

        self.info_data = response

    def get_cheese_info(self, season_id: int):
        url = f"https://api.bilibili.com/pugv/view/web/season/v2?season_id={season_id}"

        request = SyncNetWorkRequest(url)
        response = request.run()

        self.check_response(response)

        self.info_data = response
