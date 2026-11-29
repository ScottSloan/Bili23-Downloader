"""
FFmpeg 产物的流信息（ADR-001 必须等价：编码、轨道、封面附件、章节、字幕）。

做法：
1. 用 lavfi 合成与 B 站 DASH 相似的输入（fMP4 分片，视频音频分离）、封面、字幕、章节文件、FLV 分段；
2. 用 2.x 的 FFmpegCommand 为每个场景生成 argv，替换为本机 ffmpeg 后执行；
3. 对产物运行 ffprobe，规范化后导出（argv 只作参考，一并保存）。

Dolby Vision 需要真实的 DV 源，P0 不覆盖（见 P0 报告的缺口清单）。
"""

from __future__ import annotations

from pathlib import Path
import json
import shutil
import subprocess

from .. import paths, writer

CATEGORY = "ffmpeg"
WORK = paths.CACHE / "ffmpeg-work"


def _which(name: str) -> str:
    exe = shutil.which(name)
    if not exe:
        raise SystemExit(f"找不到 {name}，请把 FFmpeg 加入 PATH")
    return exe


def _run(args: list[str]):
    proc = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"命令失败：{' '.join(args)}\n{proc.stderr[-2000:]}")
    return proc


FRAG = ["-movflags", "frag_keyframe+empty_moov+default_base_moof"]


def make_inputs(ff: str) -> dict:
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    w = lambda n: str(WORK / n)  # noqa: E731
    src_v = ["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=3"]
    src_a = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3"]
    jobs = {
        "v_avc.m4s": [*src_v, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "25", *FRAG, "-f", "mp4"],
        "v_hevc.m4s": [*src_v, "-c:v", "libx265", "-pix_fmt", "yuv420p", "-x265-params", "log-level=error",
                       "-tag:v", "hev1", *FRAG, "-f", "mp4"],
        "a_aac.m4s": [*src_a, "-c:a", "aac", "-b:a", "128k", *FRAG, "-f", "mp4"],
        "a_flac.m4s": [*src_a, "-c:a", "flac", "-strict", "-2", *FRAG, "-f", "mp4"],
        "a_ec3.m4s": [*src_a, "-c:a", "eac3", "-ac", "6", "-movflags", "frag_keyframe+default_base_moof", "-f", "mp4"],
        "a_aac.m4a": [*src_a, "-c:a", "aac", "-b:a", "128k", "-f", "mp4"],
        "cover.jpg": ["-f", "lavfi", "-i", "color=c=red:size=160x90", "-frames:v", "1"],
        "cover.png": ["-f", "lavfi", "-i", "color=c=blue:size=160x90", "-frames:v", "1"],
        "part1.flv": [*src_v, *src_a, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"],
        "part2.flv": [*src_v, *src_a, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"],
    }
    for name, args in jobs.items():
        _run([ff, "-hide_banner", "-loglevel", "error", "-y", *args, w(name)])

    ass = ("[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 240\n\n"
           "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, "
           "BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, "
           "Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
           "Style: Default,Arial,20,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n\n"
           "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
           "Dialogue: 0,0:00:00.50,0:00:02.00,Default,,0,0,0,,{text}\n")
    (WORK / "sub_zh.ass").write_text(ass.format(text="中文字幕"), encoding="utf-8", newline="\n")
    (WORK / "danmaku.ass").write_text(ass.format(text="弹幕"), encoding="utf-8", newline="\n")
    (WORK / "chapter.txt").write_text(
        ";FFMETADATA1\n\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1000\ntitle=第一章\n\n"
        "[CHAPTER]\nTIMEBASE=1/1000\nSTART=1000\nEND=3000\ntitle=第二章 \\=转义\n", encoding="utf-8", newline="\n")
    (WORK / "parts.txt").write_text(
        f"file '{(WORK / 'part1.flv').as_posix()}'\nfile '{(WORK / 'part2.flv').as_posix()}'\n", encoding="utf-8", newline="\n")
    return {k: w(k) for k in [*jobs, "sub_zh.ass", "danmaku.ass", "chapter.txt", "parts.txt"]}


def scenarios(f: dict) -> dict:
    from util.ffmpeg.command import FFmpegCommand as C
    subs = [
        {"file": f["sub_zh.ass"], "title": "中文（中国）", "language": "chi", "default": True, "kind": "subtitle"},
        {"file": f["danmaku.ass"], "title": "弹幕", "language": "chi", "default": False, "kind": "danmaku"},
    ]
    o = lambda n: str(WORK / "out" / n)  # noqa: E731
    return {
        "merge_avc_aac_mp4": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("a.mp4")),
        "merge_avc_aac_mkv": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("a.mkv")),
        "merge_hevc_aac_mp4": C.merge_video_audio(f["v_hevc.m4s"], f["a_aac.m4s"], o("h.mp4"), hevc=True),
        "merge_hevc_aac_mkv": C.merge_video_audio(f["v_hevc.m4s"], f["a_aac.m4s"], o("h.mkv"), hevc=True),
        "merge_hevc_flac_mkv": C.merge_video_audio(f["v_hevc.m4s"], f["a_flac.m4s"], o("hf.mkv"), hevc=True),
        "merge_avc_ec3_mp4": C.merge_video_audio(f["v_avc.m4s"], f["a_ec3.m4s"], o("e.mp4")),
        "cover_jpg_mp4": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("c.mp4"), cover_path=f["cover.jpg"]),
        "cover_png_mkv": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("c.mkv"), cover_path=f["cover.png"]),
        "chapters_mp4": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("ch.mp4"), chapter_path=f["chapter.txt"]),
        "chapters_mkv": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("ch.mkv"), chapter_path=f["chapter.txt"]),
        "subtitles_mkv": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("s.mkv"), subtitle_list=subs),
        "all_in_mkv": C.merge_video_audio(f["v_hevc.m4s"], f["a_aac.m4s"], o("all.mkv"), cover_path=f["cover.jpg"],
                                          chapter_path=f["chapter.txt"], subtitle_list=subs, hevc=True),
        "all_in_mp4": C.merge_video_audio(f["v_avc.m4s"], f["a_aac.m4s"], o("all.mp4"), cover_path=f["cover.png"],
                                          chapter_path=f["chapter.txt"]),
        "flv_parts_mp4": C.merge_video_parts(f["parts.txt"], o("p.mp4")),
        "flv_parts_cover_mkv": C.merge_video_parts(f["parts.txt"], o("p.mkv"), cover_path=f["cover.jpg"],
                                                   chapter_path=f["chapter.txt"]),
        "m4a_to_mp3": C.convert_m4a_to_mp3(f["a_aac.m4a"], o("a.mp3")),
        "remux_m4a": C.remux_audio(f["a_aac.m4s"], o("r.m4a")),
        "remux_flac": C.remux_audio(f["a_flac.m4s"], o("r.flac")),
        "remux_ec3": C.remux_audio(f["a_ec3.m4s"], o("r.ec3")),
    }


KEEP_STREAM = ("index", "codec_type", "codec_name", "codec_tag_string", "profile", "width", "height",
               "pix_fmt", "sample_rate", "channels", "channel_layout")
KEEP_TAGS = ("language", "title", "mimetype", "filename")


def probe(ffprobe: str, path: str) -> dict:
    out = _run([ffprobe, "-v", "error", "-print_format", "json", "-show_streams", "-show_format",
                "-show_chapters", path]).stdout
    raw = json.loads(out)
    streams = []
    for s in raw.get("streams", []):
        d = {k: s[k] for k in KEEP_STREAM if k in s}
        d["disposition"] = sorted(k for k, v in (s.get("disposition") or {}).items() if v)
        tags = {k.lower(): v for k, v in (s.get("tags") or {}).items()}
        d["tags"] = {k: tags[k] for k in KEEP_TAGS if k in tags}
        streams.append(d)
    fmt = raw.get("format", {})
    return {
        "format_name": fmt.get("format_name"),
        "nb_streams": fmt.get("nb_streams"),
        "duration_s": round(float(fmt["duration"]), 1) if fmt.get("duration") else None,
        "streams": streams,
        "chapters": [{"start_s": round(float(c["start_time"]), 3), "end_s": round(float(c["end_time"]), 3),
                      "title": (c.get("tags") or {}).get("title")} for c in raw.get("chapters", [])],
    }


def _placeholder(argv: list[str]) -> list[str]:
    root = str(WORK)
    return [a.replace(root, "<work>").replace(str(WORK).replace("\\", "/"), "<work>") for a in argv]


def run():
    ff, fp = _which("ffmpeg"), _which("ffprobe")
    version = _run([ff, "-version"]).stdout.splitlines()[0]
    files = make_inputs(ff)
    (WORK / "out").mkdir()
    for name, cmd in scenarios(files).items():
        argv = cmd.build()
        out_path = argv[-1]
        _run([ff, "-hide_banner", "-loglevel", "error", *argv[1:]])
        writer.write(CATEGORY, name, compare="exact",
                     input={"argv_reference": _placeholder(argv), "inputs": "lavfi 合成，见 ffmpeg.py make_inputs"},
                     output={"probe": probe(fp, out_path)},
                     notes=f"比对 ffprobe 规范化后的流信息，argv 只作参考（ADR-001）。生成所用 FFmpeg：{version}")
