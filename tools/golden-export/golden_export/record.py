"""联网录制（record）。每次只用一种身份，按 samples.toml 依次录制。"""

from __future__ import annotations

from pathlib import Path
import os
import time
import tomllib

from . import drivers

# 样例清单。可用 --samples（环境变量 BILI23_SAMPLES）换成别的清单，例如真实冒烟的 smoke.toml（P2 清单 Q9）
SAMPLES = Path(os.environ.get("BILI23_SAMPLES") or Path(__file__).resolve().parent.parent / "samples.toml")
INTERVAL = 3.0  # 样例之间的间隔（秒），避免触发风控（R5 §8.2：≥ 3 秒；P2 第 10 项由 2 秒改为 3 秒）


def load_samples() -> list[dict]:
    """样例清单。`pn`：页码（分页的来源，默认 1）；`type = "batch"` 的样例用 `urls` 列出一组链接，走 2.x 的批量解析。"""
    samples = tomllib.loads(SAMPLES.read_text(encoding="utf-8"))["sample"]
    for x in samples:
        if x["type"] == "batch":
            x.setdefault("url", x["urls"][0])
    return samples


def run(identity: str, only: str | None) -> int:
    from .session import Session
    s = Session(identity, "record")
    todo = [x for x in load_samples() if identity in x["identities"] and x.get("url") != "TODO"
            and (only is None or x["id"] in only.split(","))]
    failed = 0
    for x in todo:
        print(f"== [{identity}] {x['id']}  {x['url']}" + (f"  pn={x['pn']}" if x.get("pn") else ""))
        try:
            if x["type"] == "batch":
                r = s.parse_batch(x["urls"])
            elif x["type"] == "interactive":
                r = s.parse_interactive(x["url"])
            else:
                r = s.parse(x["url"], x.get("pn", 1))
            if r["errors"]:
                print("   解析报错（作为样例照样保留）：", r["errors"][0]["message"][:120])
            if "tree" in r and (x.get("streams") or x.get("extras")):
                leaf = drivers.first_playable(r["tree"])
                if leaf:
                    if x.get("streams"):
                        info = drivers.stream_info(leaf)
                        print("   取流：", "失败 " + info["error_message"][:80] if info["error_occurred"]
                              else list(info["video_quality_choice"]))
                    if x.get("extras") and leaf.get("cid"):
                        drivers.player_and_extras(leaf, danmaku=identity == "anon")
                        print("   附加内容：已录制 player/v2、字幕、弹幕第 1 段")
        except Exception as e:  # 录制阶段的异常不中断其他样例
            failed += 1
            print("   录制失败：", repr(e)[:200])
        time.sleep(INTERVAL)
    print(f"录制完成：{len(s.recorder.saved)} 个响应，失败 {failed} 个样例")
    return 1 if failed else 0
