"""
P3 新增的黄金样例（P3 清单第 5 项）：

- `cdn`：候选地址。合成用例（纯函数，不回放）与真实取流响应（回放 streams 样例）两部分。
  2.x `CDN.get_candidate_urls` 在 (地区 CN/OV) × (镜像优先 是/否) 下的结果；节点健康度清空，不模拟冷却。
  真实部分另外导出每条流的原始地址（`QueryWorker.get_download_urls`）。
- `stream_select`：选流。在 streams 样例的同一份取流响应上，按若干组偏好跑 2.x 下载阶段的
  `VideoInfoParser.get_video_info` 与 `AudioInfoParser.get_audio_info`。按画质补取（`fetch_video_streams`）
  不联网：记录补取的画质后返回空列表，与"补取失败"一致。
"""

from __future__ import annotations

import sys
from types import SimpleNamespace

from .. import writer

CATEGORY_CDN = "cdn"
CATEGORY_SELECT = "stream_select"

CONFIGS = [("CN", True), ("CN", False), ("OV", True), ("OV", False)]

# 2.x 的"自动"取值：画质 200、编码 20、音质 30300
PREFS = [
    {"name": "auto_default"},
    {"name": "auto_low_first",
     "video_quality_priority": [16, 32, 64, 80, 100, 112, 116, 120, 122, 125, 126, 127],
     "video_codec_priority": [13, 12, 7],
     "audio_quality_priority": [30216, 30232, 30280, 30250, 30251]},
    {"name": "fixed_80_hevc_192k", "video_quality_id": 80, "video_codec_id": 12, "audio_quality_id": 30280},
    {"name": "fixed_64_av1_hires", "video_quality_id": 64, "video_codec_id": 13, "audio_quality_id": 30251},
    {"name": "fixed_112_avc_132k", "video_quality_id": 112, "video_codec_id": 7, "audio_quality_id": 30232},
    {"name": "fixed_127_auto_codec", "video_quality_id": 127, "video_codec_id": 20, "audio_quality_id": 30300},
    {"name": "narrow_priorities", "video_quality_priority": [116, 74], "video_codec_priority": [12],
     "audio_quality_priority": [30251]},
]

DEFAULT_PRIORITY = {
    "video_quality_priority": [127, 126, 125, 122, 120, 116, 112, 100, 80, 64, 32, 16],
    "video_codec_priority": [7, 12, 13],
    "audio_quality_priority": [30251, 30250, 30280, 30232, 30216],
}


def _candidates(urls: list[str], area: str, prefer: bool) -> list[str]:
    from util.common.config import config
    from util.common.enum import Area
    from util.network.cdn import CDN, HostHealth

    config.set(config.area, Area.CN if area == "CN" else Area.OV, save=False)
    config.set(config.prefer_cdn_server_provider, prefer, save=False)
    HostHealth._failures.clear()
    HostHealth._cooldown_until.clear()
    return CDN.get_candidate_urls(list(urls))


def _candidate_table(urls: list[str]) -> list[dict]:
    return [{"area": a, "prefer_mirrors": p, "urls": _candidates(urls, a, p)} for a, p in CONFIGS]


# ---------------------------------------------------------------------------
SYNTHETIC = {
    "plain": [
        "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/1/1/1_1-1-30080.m4s?e=x",
        "https://upos-sz-mirrorali.bilivideo.com/upgcxcode/1/1/1_1-1-30080.m4s?e=x",
    ],
    "blacklisted_mixed": [
        "https://xy1x2x3x4xy.mcdn.bilivideo.cn:4483/upgcxcode/1/1/a.m4s?e=x",
        "https://cn-gdfs-ct-01-01.bilivideo.com/upgcxcode/1/1/a.m4s?e=x",
        "https://abc.edge.mountaintoys.cn:4483/upgcxcode/1/1/a.m4s?e=x",
        "https://upos-sz-mirror14b.bilivideo.com/upgcxcode/1/1/a.m4s?e=x",
        "https://upos-sz-mirrorhw.bilivideo.com/upgcxcode/1/1/a.m4s?from=pcdn",
    ],
    "all_blacklisted": [
        "https://a.mcdn.bilivideo.cn/upgcxcode/1/1/a.m4s",
        "",
        "https://a.mcdn.bilivideo.cn/upgcxcode/1/1/a.m4s",
        "https://b.szbdyd.com/upgcxcode/1/1/a.m4s",
    ],
    "mall_course": [
        "https://upos-sz-mirrorcos.bilivideo.com/mallxcodeboss/1/1/v.mp4?e=x",
        "https://cn-zjjh-ct-01-01.bilivideo.com/x/v.mp4?gen=playurlv2_itemsvideo",
    ],
    "host_equals_mirror": [
        "https://upos-sz-mirror08c.bilivideo.com/upgcxcode/1/1/a.m4s?e=x",
        "https://upos-sz-mirroraliov.bilivideo.com/upgcxcode/1/1/a.m4s?e=x",
    ],
    "port_and_userinfo": [
        "https://u:p@upos-hz-mirrorakam.akamaized.net:443/upgcxcode/1/1/a.m4s?e=x#frag",
    ],
    "empty": [],
}


def export_cdn():
    for name, urls in SYNTHETIC.items():
        writer.write(CATEGORY_CDN, f"synthetic_{name}", compare="exact",
                     input={"urls": urls},
                     output={"candidates": _candidate_table(urls)},
                     notes="2.x CDN.get_candidate_urls（节点健康度清空）；area × prefer_cdn_server_provider")


ALL = [export_cdn]


def run(only: set[str] | None = None):
    for fn in ALL:
        if only is not None and fn.__name__.removeprefix("export_") not in only:
            continue
        fn()
        print(f"  {fn.__name__} 完成", file=sys.stderr)


# ---------------------------------------------------------------------------
# 回放部分：在 export.replay 中、streams 样例取流之后调用（PreviewerInfo 中是这次取流的响应）

def _info_data() -> tuple[dict, object]:
    from util.parse.preview.info import PreviewerInfo
    return PreviewerInfo.info_data, PreviewerInfo.media_type


def export_real_cdn(case: str, inp: dict):
    from util.common.enum import MediaType
    from util.download.parse.query_worker import QueryWorker
    from util.download.parse.audio_info import AudioInfoParser

    info_data, media_type = _info_data()
    get = QueryWorker.get_download_urls
    out: dict = {"media_type": media_type.name, "video": [], "audio": [], "durl": []}
    if media_type == MediaType.DASH:
        vmap: dict = {}
        for e in info_data["dash"]["video"]:
            vmap.setdefault(e["id"], {})[e["codecid"]] = e
        for q, codecs in vmap.items():
            for c, e in codecs.items():
                out["video"].append({"qn": q, "codecid": c, "urls": get(None, e)})
    elif media_type in (MediaType.MP4, MediaType.FLV):
        out["durl"] = [get(None, e) for e in info_data.get("durl") or []]
    if media_type in (MediaType.DASH, MediaType.M4A):
        ti = SimpleNamespace(Download=SimpleNamespace(media_type=media_type))
        ap = AudioInfoParser(info_data, ti)
        ap.get_available_list()
        out["audio"] = [{"id": q, "urls": get(None, e)} for q, e in ap.audio_quality_info_map.items()]

    reps = []
    if out["video"]:
        reps.append(("video", out["video"][0]["urls"]))
    if out["durl"]:
        reps.append(("durl0", out["durl"][0]))
    if out["audio"]:
        reps.append(("audio", out["audio"][0]["urls"]))
    out["candidates"] = [{"stream": s, **c} for s, urls in reps for c in _candidate_table(urls)]
    writer.write(CATEGORY_CDN, f"real_{case}", compare="exact", input=inp, output=out,
                 notes="真实取流响应：每条流的原始地址（query_worker.get_download_urls）；"
                       "第一条视频流（或第一段 durl）与第一条音频流的候选地址（CDN.get_candidate_urls）")


def export_stream_select(case: str, inp: dict, leaf: dict):
    import util.download.parse.video_info as vi
    from util.common.config import config
    from util.download.parse.audio_info import AudioInfoParser

    info_data, media_type = _info_data()
    supplements: list = []
    real_fetch = vi.fetch_video_streams

    def fake_fetch(bvid, cid, quality_id):
        supplements.append(quality_id)
        return []

    vi.fetch_video_streams = fake_fetch
    results = []
    try:
        for pref in PREFS:
            for key, default in DEFAULT_PRIORITY.items():
                config.set(getattr(config, key), list(pref.get(key, default)), save=False)
            vq = pref.get("video_quality_id", 200)
            vc = pref.get("video_codec_id", 20)
            aq = pref.get("audio_quality_id", 30300)
            ti = SimpleNamespace(
                Episode=SimpleNamespace(attribute=leaf.get("attribute", 0), bvid=leaf.get("bvid"),
                                        cid=leaf.get("cid")),
                Download=SimpleNamespace(media_type=media_type, video_quality_id=vq, video_codec_id=vc,
                                         audio_quality_id=aq),
            )
            supplements.clear()
            v = vi.VideoInfoParser(info_data, ti).get_video_info(vq, vc)
            a = AudioInfoParser(info_data, ti).get_audio_info(aq)
            results.append({
                "pref": {"name": pref["name"], "video_quality_id": vq, "video_codec_id": vc, "audio_quality_id": aq,
                         **{k: list(pref.get(k, d)) for k, d in DEFAULT_PRIORITY.items()}},
                "video": {"qn": v["id"], "codecid": v["codecid"]} if v else None,
                "supplement_qn": supplements[0] if supplements else None,
                "audio": a["id"] if a else None,
            })
    finally:
        vi.fetch_video_streams = real_fetch
        for key, default in DEFAULT_PRIORITY.items():
            config.set(getattr(config, key), list(default), save=False)
    writer.write(CATEGORY_SELECT, case, compare="exact", input=inp, output={"results": results},
                 notes="2.x 下载阶段的选流（video_info.get_video_info / audio_info.get_audio_info），"
                       "作用于 streams 样例的同一份取流响应；按画质补取时不联网，返回空列表")
