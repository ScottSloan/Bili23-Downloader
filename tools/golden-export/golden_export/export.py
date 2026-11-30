"""
导出（export）：只回放录制、不联网。

- 纯函数与 FFmpeg 类别：exporters.pure / exporters.ffmpeg；
- 解析树、取流、真实附加内容：按 samples.toml 与 fixtures/api/<身份>/ 回放 2.x 流程。

每种身份在独立子进程中运行（2.x 的 config 是进程级全局状态）。
"""

from __future__ import annotations

import base64
import os
import subprocess
import sys

from . import paths, writer


def run(only: str | None = None) -> int:
    """only：逗号分隔的纯函数类别（例如 `url,naming`），只导出这些类别，不回放录制。"""
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    rc = 0
    if only:
        jobs = [["pure", "--only", only]]
    else:
        from . import net
        jobs = [] if os.environ.get("BILI23_GOLDEN_OUT") else [["pure"]]
        jobs += [["replay", i] for i in ("anon", "normal", "vip") if (net.STORE_ROOT / i).exists()]
    for job in jobs:
        print("== export", *job)
        rc |= subprocess.call([sys.executable, "-B", "-m", "golden_export", "_inner", *job], env=env)
    return rc


def inner(args: list[str]) -> int:
    from . import bootstrap, oracle
    if args[0] == "pure":
        bootstrap.boot(oracle.current(), profile="export-pure")
        from .exporters import pure, ffmpeg, p1, p3
        only = set(args[args.index("--only") + 1].split(",")) if "--only" in args else None
        pure.run(only)
        p1.run(only)
        p3.run(only)
        if only is None or "ffmpeg" in only:
            ffmpeg.run()
        return 0
    if args[0] == "replay":
        return replay(args[1])
    raise SystemExit(f"未知子命令 {args}")


def replay(identity: str) -> int:
    from .session import Session
    from .record import load_samples
    from . import drivers, net
    from .exporters import pure

    s = Session(identity, "replay")
    missing = 0
    for x in load_samples():
        if identity not in x["identities"] or x["url"] == "TODO":
            continue
        case = f"{x['id']}.{identity}"
        before = len(s.replayer.missed)
        batch = x["type"] == "batch"
        interactive = x["type"] == "interactive"
        try:
            if batch:
                r = s.parse_batch(x["urls"])
            elif interactive:
                r = s.parse_interactive(x["url"])
            else:
                r = s.parse(x["url"], x.get("pn", 1))
        except net.MissingRecording:
            pass
        if len(s.replayer.missed) > before:
            # 2.x 的 worker 会吞掉异常，所以按回放器的记录判断，而不是按异常
            print(f"   缺少录制，跳过：{x['id']}（{identity}）{s.replayer.missed[before]['url']}")
            missing += 1
            continue
        if batch:
            writer.write("parse_batch", case, compare="exact",
                         input={"urls": x["urls"], "type": x["type"], "identity": identity},
                         output=r, notes=f"{x.get('note', '')}；规范化：episode_id 按出现顺序编号")
            continue
        if interactive:
            writer.write("parse_interactive", case, compare="exact",
                         input={"url": x["url"], "type": x["type"], "identity": identity},
                         output=r, notes=f"{x.get('note', '')}；规范化：episode_id 按出现顺序编号")
            continue
        inp = {"url": x["url"], "type": x["type"], "identity": identity}
        if x.get("pn", 1) != 1:
            inp["pn"] = x["pn"]
        writer.write("parse", case, compare="exact", input=inp,
                     output=r, notes=f"{x.get('note', '')}；规范化：episode_id 按出现顺序编号")
        if "tree" not in r:
            continue
        leaf = drivers.first_playable(r["tree"])
        if not leaf:
            continue
        before = len(s.replayer.missed)
        try:
            if x.get("streams"):
                info = drivers.stream_info(leaf)
                inp = {"url": x["url"], "identity": identity,
                       "episode": {k: leaf.get(k) for k in ("attribute", "bvid", "cid", "aid",
                                                            "ep_id", "sid", "title")}}
                writer.write("streams", case, compare="exact", input=inp,
                             output=info, notes="2.x Previewer 的可用画质 / 编码 / 音质（不含 URL）")
                if not info["error_occurred"]:
                    from .exporters import p3
                    p3.export_real_cdn(case, inp)
                    p3.export_stream_select(case, inp, leaf)
            if x.get("extras") and leaf.get("cid"):
                ext = drivers.player_and_extras(leaf, danmaku=identity == "anon")
                _export_extras(case, leaf, ext)
        except net.MissingRecording:
            pass
        if len(s.replayer.missed) > before:
            print(f"   缺少录制（取流或附加内容）：{x['id']}（{identity}）{s.replayer.missed[before]['url']}")
            missing += 1
    del pure
    print(f"replay {identity}：缺少 {missing} 处录制")
    return 1 if missing else 0


def _export_extras(case: str, leaf: dict, ext: dict):
    from util.parse.additional.danmaku import DanmakuParser
    from util.parse.additional.file.danmaku_xml import DanmakuXML
    from util.parse.additional.subtitles import SubtitlesParser
    from util.parse.additional.file.subtitle_ass import SubtitlesASS
    from util.parse.additional.chapter import ChapterParser
    from util.common._json import dumps

    dl = DanmakuParser._proto_to_dict_list(None, ext["danmaku_segments"]) if ext["danmaku_segments"] else None
    if dl is not None:
        writer.write("danmaku", f"real_{case}", compare="exact",
                     input={"cid": leaf["cid"], "segments_base64": [base64.b64encode(b).decode()
                                                                   for b in ext["danmaku_segments"]]},
                     output={"count": len(dl), "xml": DanmakuXML(dl, leaf["cid"]).generate(),
                             "json": dumps(dl, indent=2)},
                     notes="真实弹幕第 1 段（seg.so）")
    for sub in ext["subtitles"]:
        outs = {}
        for fmt, fn in (("srt", SubtitlesParser._to_srt), ("lrc", SubtitlesParser._to_lrc),
                        ("txt", SubtitlesParser._to_txt), ("json", SubtitlesParser._to_json)):
            outs[fmt] = fn(None, sub["data"])[0]
        outs["ass"] = SubtitlesASS(sub["data"], leaf.get("title", "")).generate()
        writer.write("subtitle", f"real_{case}.{sub['lan']}", compare="exact",
                     input={"lan": sub["lan"], "lan_doc": sub["lan_doc"], "data": sub["data"],
                            "title": leaf.get("title", "")},
                     output=outs, notes="真实字幕的各格式输出")
    vps = ext["player"].get("view_points") or []
    if vps:
        parser = ChapterParser.__new__(ChapterParser)
        parser.task_info = type("T", (), {"Episode": type("E", (), {"duration": leaf.get("duration", 0)})})
        writer.write("chapter", f"real_{case}", compare="exact",
                     input={"view_points": vps, "duration": leaf.get("duration", 0)},
                     output={"ffmetadata": parser._to_ffmetadata(vps)}, notes="真实分段章节")
