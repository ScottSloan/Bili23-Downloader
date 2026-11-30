"""
覆盖率报告：ADR-001"必须等价"的各类别是否都有样例。
输出到终端，并写 fixtures/COVERAGE.md 与 fixtures/MANIFEST.json。
"""

from __future__ import annotations

import hashlib
import json

from . import paths, __version__
from .record import load_samples

LINK_TYPES = ["video", "bangumi", "cheese", "lesson", "list", "favlist", "space", "popular",
              "watch_later", "history", "festival", "b23", "audio"]
STREAM_TYPES = ["video", "bangumi", "cheese", "lesson", "audio"]
REQUIRED = {
    "parse": "13 类链接的解析结果（规范化树 JSON）",
    "streams": "取流参数与可用流列表（5 种取流接口）",
    "wbi": "wbi 签名",
    "risk": "风控参数生成（buvid_fp、bili_ticket、ExClimbWuzhi 等）",
    "danmaku": "弹幕 XML 与 JSON",
    "subtitle": "字幕各格式",
    "ffmpeg": "FFmpeg 产物的流信息",
    "sanitize": "文件名清洗的安全规则",
}
# P1 新增的辅助类别（P1 执行清单第 2 项）：不属于 ADR-001 的"必须等价"清单本身，
# 分别服务于"13 类链接"的分类一致性与 Plan 8.1"命名引擎能表达 2.x 全部内置预设"
SUPPLEMENTARY = {
    "url": "链接 → 解析类型（13 类链接的分类）",
    "naming": "内置命名预设与命名测试用例的渲染结果",
    # P2 第 10 项：批量解析（#497 / `21829991`），对应 parse 类别中 2.x 的另一条解析路径
    "parse_batch": "批量解析一组稿件链接（每条只保留目标稿件）",
    # P3 清单第 4、5 项：互动视频的增量探查（parse 的另一条解析路径）、下载地址与候选、下载阶段的选流
    "parse_interactive": "互动视频探查全部节点后的解析树",
    "cdn": "取流响应中的下载地址与 CDN 候选（过滤、镜像改写、地区顺序）",
    "stream_select": "下载阶段按偏好选流（画质 / 编码 / 音质）",
}
PHASE = {"parse_batch": "P2", "parse_interactive": "P3", "cdn": "P3", "stream_select": "P3"}


def _cases(cat: str) -> list[dict]:
    d = paths.FIXTURES / "golden" / cat
    return [json.loads(p.read_text(encoding="utf-8")) for p in sorted(d.glob("*.json"))] if d.exists() else []


def run() -> int:
    samples = {s["id"]: s for s in load_samples()}
    lines = ["# 黄金样例覆盖率", "", "由 `python -m golden_export coverage` 生成，请勿手工编辑。", "",
             "| 类别 | 说明 | 样例数 | 状态 |", "|---|---|---:|---|"]
    gaps = []
    for cat, desc in REQUIRED.items():
        n = len(_cases(cat))
        ok = n > 0
        lines.append(f"| `{cat}` | {desc} | {n} | {'✅' if ok else '❌ 缺失'} |")
        if not ok:
            gaps.append(f"类别 {cat} 没有样例")
    for cat, desc in SUPPLEMENTARY.items():
        n = len(_cases(cat))
        phase = PHASE.get(cat, "P1")
        lines.append(f"| `{cat}`（{phase} 辅助） | {desc} | {n} | {'✅' if n else '❌ 缺失'} |")
        if not n:
            gaps.append(f"类别 {cat} 没有样例")

    def covered(cat, types):
        got = {}
        for c in _cases(cat):
            sid = c["case"].split(".")[0]
            t = samples.get(sid, {}).get("type")
            ok = bool(c["output"].get("tree")) if cat == "parse" else not c["output"].get("error_occurred", True)
            got.setdefault(t, []).append((c["case"], ok))
        return got

    for cat, types, title in (("parse", LINK_TYPES, "13 类链接"), ("streams", STREAM_TYPES, "5 种取流接口")):
        got = covered(cat, types)
        lines += ["", f"## {title}", "", "| 类型 | 样例（✓ 成功 / ✗ 2.x 返回错误） |", "|---|---|"]
        for t in types:
            cases = got.get(t, [])
            lines.append(f"| `{t}` | {'、'.join(f'{c} {chr(10003) if ok else chr(10007)}' for c, ok in cases) or '❌ 缺失'} |")
            if not any(ok for _, ok in cases):
                gaps.append(f"{title}：{t} 没有成功的样例")

    lines += ["", "## 缺口", ""] + ([f"- {g}" for g in gaps] or ["无"])
    (paths.FIXTURES / "COVERAGE.md").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")

    from . import oracle
    manifest = {"tool_version": __version__, "oracle_ref": paths.ORACLE_REF,
                "oracle_sha": oracle.resolve_ref(paths.ORACLE_REF),
                "files": {}}
    for p in sorted(paths.FIXTURES.rglob("*.json")):
        if p.name == "MANIFEST.json" or not p.is_file():
            continue
        manifest["files"][p.relative_to(paths.FIXTURES).as_posix()] = hashlib.sha256(p.read_bytes()).hexdigest()
    (paths.FIXTURES / "MANIFEST.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1) + "\n",
                                                  encoding="utf-8", newline="\n")
    print("\n".join(lines))
    return 1 if gaps else 0
