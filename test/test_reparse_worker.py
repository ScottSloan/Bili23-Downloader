"""
util/download/task/reparse_worker.py —— 二次解析的分派与失败契约。

标了 NEED_PARSE_BIT 的条目（收藏夹、个人空间、历史记录、稍后再看、合集列表里
的每一条）都要经这里再解析一次，按媒体形态位选一个 parser 出来。

分派依赖「每个来源解析器都会给出一个形态位」这条约定。约定被破坏时这里曾经
没有分支：episode_parser 未绑定，UnboundLocalError 被 run() 的 except 原样塞进
提示框 —— 用户看到的是「局部变量 episode_parser 未绑定」，一句对定位毫无帮助的
Python 内部信息。历史记录的 business 加新取值就会踩中，那里也确实踩中过。

所以这里钉住的是失败**形态**：认不出的条目要抛 RuntimeError 带一句人话，
而不是让一个未绑定变量把真正的病因盖掉。
"""

from util.download.task import reparse_worker
from util.download.task.reparse_worker import ReparseWorker
from util.parse.episode.tree import Attribute, TreeItem

from types import SimpleNamespace

import pytest


def _run_with_children(monkeypatch, episode_info: dict, children_data: list):
    """
    跑一遍 run()，二次解析的结果换成给定的子条目，返回 emit 出去的那份列表

    走 run() 而不是直接调回填函数：要钉住的是「建任务前一定回填过」，
    回填函数写对了却没接进 run() 照样是 #582
    """
    root = TreeItem({"title": "root"})

    for data in children_data:
        root.add_child(TreeItem(data))

    emitted = []

    fake_bus = SimpleNamespace(download = SimpleNamespace(create_task = SimpleNamespace(
        emit = lambda children, show_toast, options: emitted.append(children)
    )))

    monkeypatch.setattr(reparse_worker, "signal_bus", fake_bus)

    worker = ReparseWorker(episode_info)
    monkeypatch.setattr(worker, "parse_episode_node_info", lambda: root)

    worker.run()

    assert len(emitted) == 1

    return emitted[0]


class TestEntryTimesSurviveReparse:
    """
    收藏 / 观看时间只有列表接口给，稿件详情接口里没有（#582）

    二次解析重建的条目上这两个字段是 0，不回填的话 {fav_time} 恒为 1970-01-01
    """

    def test_favtime_is_carried_over_to_every_part(self, monkeypatch):
        # 分P稿件展开成多条，共用列表里那一行的收藏时间
        children = _run_with_children(
            monkeypatch,
            {"attribute": Attribute.FAVLIST_BIT | Attribute.VIDEO_BIT, "favtime": 1700000000},
            [{"title": "P1"}, {"title": "P2"}]
        )

        assert [child["favtime"] for child in children] == [1700000000, 1700000000]

    def test_viewtime_is_carried_over(self, monkeypatch):
        children = _run_with_children(
            monkeypatch,
            {"attribute": Attribute.HISTORY_BIT | Attribute.VIDEO_BIT, "viewtime": 1710000000},
            [{"title": "P1"}]
        )

        assert children[0]["viewtime"] == 1710000000
        assert children[0]["favtime"] == 0

    def test_time_given_by_parser_wins(self, monkeypatch):
        children = _run_with_children(
            monkeypatch,
            {"attribute": Attribute.FAVLIST_BIT | Attribute.VIDEO_BIT, "favtime": 1700000000},
            [{"title": "P1", "favtime": 1600000000}, {"title": "P2"}]
        )

        assert [child["favtime"] for child in children] == [1600000000, 1700000000]


class TestUnknownEntryType:
    def test_reports_a_real_message_instead_of_unbound_local(self):
        worker = ReparseWorker({"attribute": Attribute.NEED_PARSE_BIT})

        # UnboundLocalError 是 NameError 的子类，不会被 pytest.raises(RuntimeError)
        # 收下，所以这一条同时钉住了「有分支」与「抛的是 RuntimeError」
        with pytest.raises(RuntimeError) as error:
            worker.parse_episode_node_info()

        assert str(error.value).strip()
