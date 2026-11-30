"""
在对照副本中执行一次解析，并把结果规范化为可比对的 JSON。

用法（在 oracle-venv 中，由 __main__ 以子进程方式调用）：每个进程只服务一种身份、一种模式。
"""

from __future__ import annotations

from http.cookies import SimpleCookie
import copy

from . import bootstrap, oracle, net, cred

IDENTITY_ACCOUNT = {"normal": "test-normal", "vip": "test-vip"}


class Session:
    def __init__(self, identity: str, mode: str):
        assert mode in ("record", "replay")
        self.identity = identity
        self.mode = mode
        self.account_mid: str | None = None
        self.config = bootstrap.boot(oracle.current(), profile=f"{mode}-{identity}")
        cfg = self.config

        if identity != "anon":
            cookie = cred.get_cookie(IDENTITY_ACCOUNT[identity]) if mode == "record" else None
            if mode == "record":
                if not cookie:
                    raise SystemExit(f"凭据库中没有 {IDENTITY_ACCOUNT[identity]}，请先运行 cred set")
                jar = {k: m.value for k, m in SimpleCookie(cookie).items()}
                self.account_mid = jar.get("DedeUserID")
                for name in ("SESSDATA", "bili_jct", "DedeUserID", "DedeUserID__ckMd5"):
                    if name in jar:
                        cfg.set(getattr(cfg, name), jar[name], save=False)
            cfg.set(cfg.is_login, True, save=False)
            from util.common.runtime import runtime
            if hasattr(runtime.auth, "is_expired"):
                try:
                    runtime.auth.is_expired = False
                except AttributeError:
                    pass

        if mode == "record":
            self.recorder = net.Recorder(identity, self.account_mid)
            self.recorder.install()
            self._guest_init()
        else:
            self.replayer = net.Replayer(identity)
            self.replayer.install()

    def _guest_init(self):
        """同步执行 2.x 启动时的 guest 风控初始化（buvid、bili_ticket、ExClimbWuzhi）与 wbi 密钥获取。"""
        cfg = self.config
        from util.thread import async_
        async_.AsyncTask.run = staticmethod(lambda worker, *a, **k: worker.run())
        from util.auth.cookie import cookie_manager
        cfg.set(cfg.buvid_expires, 0, save=False)
        cfg.set(cfg.bili_ticket_expires, 0, save=False)
        cookie_manager.init_cookie_info()
        cfg.set(cfg.img_key, "", save=False)
        cfg.set(cfg.sub_key, "", save=False)
        from util.parse.parser.base import ensure_wbi_keys
        ensure_wbi_keys()

    # ------------------------------------------------------------------
    def parse(self, url: str, pn: int = 1) -> dict:
        from util.common.signal_bus import signal_bus
        from util.parse.episode.tree import EpisodeData
        from util.parse.worker import ParseWorker

        EpisodeData.table.clear()
        EpisodeData._active_parsers = 0
        try:
            from util.parse.parser.space import Data as SpaceData
            SpaceData.uname_map.clear()
        except Exception:
            pass

        got: dict = {}
        errors: list = []

        def on_tree(title, category, root, current):
            got.update(title=title, category=category, root=root, current=current)

        def on_redirect(new_url, *a):
            got.setdefault("redirects", []).append(new_url)

        signal_bus.parse.update_parse_list.connect(on_tree)
        signal_bus.parse.parse_url.connect(on_redirect)
        worker = ParseWorker(url, pn)
        worker.error.connect(lambda msg, kind: errors.append({"message": msg, "kind": str(kind)}))
        try:
            worker.run()
        finally:
            signal_bus.parse.update_parse_list.disconnect(on_tree)
            signal_bus.parse.parse_url.disconnect(on_redirect)

        result = {"url": url, "pn": pn, "parser_type": worker.parser_type, "errors": errors,
                  "redirects": got.get("redirects", [])}
        if "root" in got:
            ids: dict[str, str] = {}
            result.update(
                title=got["title"],
                category=got["category"],
                current=list(got["current"]) if got.get("current") else None,
                tree=serialize(got["root"], ids),
                episode_data=_episode_data(EpisodeData.table, ids),
            )
        return result


    def parse_batch(self, urls: list[str]) -> dict:
        """批量解析（2.x 的"批量解析"对话框：ProgressParseWorker + ParserType.BATCH，#497 / `21829991`）。

        2.x 先用一棵空树建立根节点（update_parse_list），之后每条链接的节点经 append_parse_list_nodes
        交给 GUI 线程挂到根节点下。这里收集这些节点，挂回根节点后按单链接的同一格式序列化。
        """
        from util.common.config import config
        from util.common.data.auto_parse import AutoParsePayload
        from util.common.enum import ParserType
        from util.common.signal_bus import signal_bus
        from util.parse.episode.tree import EpisodeData
        from util.parse.parser import dynamic
        from util.parse.worker import ProgressParseWorker

        EpisodeData.table.clear()
        EpisodeData._active_parsers = 0
        # 不自动加入下载列表（会建任务、写库）；链接之间的 0.5 秒间隔在回放时没有意义
        config.set(config.auto_add_to_download_list, False, save=False)
        sleep = dynamic.time.sleep
        if self.mode == "replay":
            dynamic.time.sleep = lambda _s: None

        got: dict = {}
        appended: list = []
        errors: list = []

        def on_tree(title, category, root, current):
            got.update(title=title, category=category, root=root, current=current)

        def on_append(nodes):
            appended.extend(nodes)

        signal_bus.parse.update_parse_list.connect(on_tree)
        signal_bus.parse.append_parse_list_nodes.connect(on_append)
        worker = ProgressParseWorker(AutoParsePayload(url=urls[0], url_list=list(urls), parser_type=ParserType.BATCH))
        worker.error.connect(lambda msg, kind: errors.append({"message": msg, "kind": str(kind)}))
        try:
            worker.run()
        finally:
            signal_bus.parse.update_parse_list.disconnect(on_tree)
            signal_bus.parse.append_parse_list_nodes.disconnect(on_append)
            dynamic.time.sleep = sleep

        result = {"urls": list(urls), "parser_type": "batch", "errors": errors}
        if "root" in got:
            # update_episode_list 在根节点外又包了一层；节点挂在里面那一层（DynamicEpisodeParser.root_node）
            inner = got["root"].child(0)
            for n in appended:
                inner.add_child(n)
            ids: dict[str, str] = {}
            result.update(
                title=got["title"],
                category=got["category"],
                current=None,
                tree=serialize(got["root"], ids),
                episode_data=_episode_data(EpisodeData.table, ids),
            )
        return result


    def parse_interactive(self, url: str) -> dict:
        """互动视频：先跑单链接解析，拿到 2.x 弹出"是否探查全部节点"对话框时的数据（show_interactive_video_dialog），
        再按对话框的默认选项（自动探查全部节点）跑 ProgressParseWorker + ParserType.INTERACTIVE_VIDEO，
        收集追加的节点，按单链接的同一格式序列化（P3 清单第 4 项）。

        录制模式下每次请求互动视频节点（edgeinfo_v2）前等待 3 秒（R5 §8.2）；2.x 自身是连续请求的。
        """
        from util.common.data.auto_parse import AutoParsePayload
        from util.common.enum import ParserType
        from util.common.signal_bus import signal_bus
        from util.parse.episode.tree import EpisodeData
        from util.parse.parser import video as video_parser
        from util.parse.worker import ParseWorker, ProgressParseWorker

        EpisodeData.table.clear()
        EpisodeData._active_parsers = 0
        dialog: list = []
        errors: list = []
        signal_bus.parse.show_interactive_video_dialog.connect(lambda d: dialog.append(d))
        worker = ParseWorker(url, 1)
        worker.error.connect(lambda msg, kind: errors.append({"message": msg, "kind": str(kind)}))
        try:
            worker.run()
        finally:
            signal_bus.parse.show_interactive_video_dialog.disconnect()
        # 链接类型仍是投稿（ParseWorker 识别的 parser_type），探查结果是同一来源的第 1 页
        result = {"url": url, "pn": 1, "parser_type": worker.parser_type, "errors": errors, "redirects": []}
        if not dialog:
            return result

        got: dict = {}
        appended: list = []

        def on_tree(title, category, root, current):
            got.update(title=title, category=category, root=root, current=current)

        def on_append(nodes):
            appended.extend(nodes)

        real_edge = video_parser.InteractiveVideoParser.get_edge_info
        if self.mode == "record":
            import time

            def slow_edge(parser, cid, edge_id=0):
                time.sleep(3.0)
                return real_edge(parser, cid, edge_id)
            video_parser.InteractiveVideoParser.get_edge_info = slow_edge
        signal_bus.parse.update_parse_list.connect(on_tree)
        signal_bus.parse.append_parse_list_nodes.connect(on_append)
        pw = ProgressParseWorker(AutoParsePayload(data=dialog[0], auto_parse=True,
                                                  parser_type=ParserType.INTERACTIVE_VIDEO))
        pw.error.connect(lambda msg, kind: errors.append({"message": msg, "kind": str(kind)}))
        try:
            pw.run()
        finally:
            signal_bus.parse.update_parse_list.disconnect(on_tree)
            signal_bus.parse.append_parse_list_nodes.disconnect(on_append)
            video_parser.InteractiveVideoParser.get_edge_info = real_edge
        if "root" in got:
            inner = got["root"].child(0)
            for n in appended:
                inner.add_child(n)
            ids: dict[str, str] = {}
            result.update(
                title=got["title"],
                category=got["category"],
                current=None,
                tree=serialize(got["root"], ids),
                episode_data=_episode_data(EpisodeData.table, ids),
            )
        return result


def serialize(node, ids: dict) -> dict:
    """递归序列化 EpisodeTree。episode_id（uuid4）按出现顺序替换为稳定编号。"""
    d = node.to_dict()
    if d.get("episode_id"):
        d["episode_id"] = ids.setdefault(d["episode_id"], f"E{len(ids) + 1:04d}")
    d["children"] = [serialize(c, ids) for c in node.children]
    return d


def _episode_data(table: dict, ids: dict) -> dict:
    out = {}
    for k, v in table.items():
        out[ids.get(k, k)] = copy.deepcopy(v)
    return dict(sorted(out.items()))
