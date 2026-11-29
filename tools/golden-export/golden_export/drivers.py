"""
驱动 2.x 的取流预览与附加内容请求。录制与回放两种模式共用这一份驱动代码，
保证回放时发出的请求与录制时完全一致。
"""

from __future__ import annotations

from types import SimpleNamespace

STREAM_BITS = ("VIDEO_BIT", "BANGUMI_BIT", "CHEESE_BIT", "LESSON_BIT", "AUDIO_BIT")


def first_playable(tree: dict) -> dict | None:
    from util.parse.episode.tree import Attribute
    mask = 0
    for name in STREAM_BITS:
        mask |= getattr(Attribute, name)

    def walk(n):
        if not n["children"] and n.get("attribute", 0) & mask:
            return n
        for c in n["children"]:
            if (r := walk(c)):
                return r
        return None
    return walk(tree)


_previewer = None


def stream_info(leaf: dict) -> dict:
    """走 2.x Previewer 的完整流程，返回可用画质 / 编码 / 音质列表（不含任何 URL）。"""
    global _previewer
    from util.thread import async_
    async_.AsyncTask.run = staticmethod(lambda worker, *a, **k: worker.run())
    from util.common.signal_bus import signal_bus
    from util.parse.preview.previewer import Previewer
    from util.parse.preview.info import PreviewerInfo

    if _previewer is None:
        _previewer = Previewer()
    ep = {k: v for k, v in leaf.items() if k != "children"}
    signal_bus.parse.preview_init.emit([ep], False)

    p = _previewer
    out = {
        "error_occurred": PreviewerInfo.error_occurred,
        "error_message": PreviewerInfo.error_message if PreviewerInfo.error_occurred else "",
        "media_type": PreviewerInfo.media_type.name,
        "video_quality_choice": dict(PreviewerInfo.video_quality_choice_data),
        "video_codec_choice": dict(PreviewerInfo.video_codec_choice_data),
        "audio_quality_choice": dict(PreviewerInfo.audio_quality_choice_data),
    }
    if not PreviewerInfo.error_occurred:
        vmap = p.video_info_parser.video_info_map
        out["video_streams"] = {
            str(q): {str(c): {k: e.get(k) for k in ("id", "codecid", "codecs", "width", "height",
                                                   "frame_rate", "bandwidth", "mime_type")
                              if k in e} for c, e in sorted(codecs.items())}
            for q, codecs in sorted(vmap.items(), reverse=True)
        }
        out["declared_quality_map"] = {str(k): v for k, v in (p.video_info_parser.declared_quality_map or {}).items()}
        amap = p.audio_info_parser.audio_quality_info_map
        out["audio_streams"] = {str(q): {k: e.get(k) for k in ("id", "codecs", "bandwidth", "mime_type") if k in e}
                                for q, e in amap.items()}
    return out


def player_and_extras(leaf: dict, duration: int = 0, danmaku: bool = True) -> dict:
    """x/player/wbi/v2（字幕列表与章节）、字幕文件、第 1 段弹幕。返回原始数据供导出使用。

    弹幕与登录状态基本无关，体积又大，只在未登录身份下录制（danmaku=False 时跳过）。
    """
    from util.parse.additional.player import PlayerInfoParser
    from util.network.request import SyncNetWorkRequest, ResponseType
    from util.parse.parser.base import enc_wbi

    ti = SimpleNamespace(Episode=SimpleNamespace(cid=leaf["cid"], bvid=leaf.get("bvid"), aid=leaf.get("aid"),
                                                 duration=leaf.get("duration") or duration))
    player = PlayerInfoParser(ti).get_data()
    subtitles = []
    for entry in (player.get("subtitle") or {}).get("subtitles") or []:
        url = f"https:{entry.get('subtitle_url')}" if entry.get("subtitle_url", "").startswith("//") \
            else entry.get("subtitle_url")
        if url:
            subtitles.append({"lan": entry.get("lan"), "lan_doc": entry.get("lan_doc"),
                              "data": SyncNetWorkRequest(url).run()})
    segments = []
    if danmaku:
        params = {"type": 1, "oid": leaf["cid"], "segment_index": 1}
        segments.append(SyncNetWorkRequest(f"https://api.bilibili.com/x/v2/dm/wbi/web/seg.so?{enc_wbi(params)}",
                                           response_type=ResponseType.BYTES).run())
    return {"player": player, "subtitles": subtitles, "danmaku_segments": segments}
