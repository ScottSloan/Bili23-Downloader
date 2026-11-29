"""补录（fetch）：按请求清单联网请求并录制（P2 清单 Q7）。

3.x 有意新增或改变的请求（例如歌单分页取全），在 2.x 跑 samples.toml 时不会发出，P0 的录制里也就没有。
`bili23 dev parse --record-missing <清单>` 把回放时缺失的请求键写成 JSON Lines（每行一个与
`net.request_key` 相同结构的对象），这里逐条用 2.x 的网络层发出，经同一套脱敏规则写进录制目录。

- 请求中的测试账号 mid 占位符（回放时上游响应已经脱敏）换回真实的 mid 再发出，录制时再脱敏回去；
- 原样请求体（`<form-or-raw-body>`）无法还原，跳过并提示；
- 请求之间间隔 3 秒；遇到风控（412 / -412 / -352）立即停止，不重试（R5 §8.2）。
"""

from __future__ import annotations

from pathlib import Path
import json
import time

from . import redact

INTERVAL = 3.0


def run(identity: str, requests_file: Path) -> int:
    from .session import Session
    s = Session(identity, "record")
    from util.network.request import SyncNetWorkRequest, RequestType, ResponseType

    lines = [ln for ln in requests_file.read_text(encoding="utf-8").splitlines() if ln.strip()]
    done = skipped = 0
    for ln in lines:
        key = json.loads(ln)
        if key.get("body") == "<form-or-raw-body>":
            print("   跳过（原样请求体无法还原）：", key["url"])
            skipped += 1
            continue
        mid = s.account_mid
        params = {k: (mid if mid and v == str(redact.PLACEHOLDER_MID) else v) for k, v in key["params"].items()}
        body = key.get("body")
        if body and mid:
            body = body.replace(str(redact.PLACEHOLDER_MID), mid)
        req = SyncNetWorkRequest(
            key["url"],
            request_type=RequestType[key["method"]],
            params=params,
            response_type=ResponseType[key["response_type"]],
            json_data=json.loads(body) if body else None,
        )
        print(f"== [{identity}] {key['method']} {key['url']}")
        try:
            value = req.run()
        except Exception as e:  # 风控与网络错误：停止，不重试
            print("   请求失败，停止补录：", repr(e)[:200])
            return 1
        if isinstance(value, dict) and value.get("code") in (-412, -352):
            print("   风控，停止补录：", value.get("code"))
            return 1
        done += 1
        time.sleep(INTERVAL)
    print(f"补录完成：{done} 个请求，跳过 {skipped} 个，录制 {len(s.recorder.saved)} 个响应")
    return 0
