"""
接口响应的录制与回放。

替换点：`util.network.request.SyncNetWorkRequest.run`（类级别），所有 parser 都经过它。
请求键会去掉每次都变的参数（wts、w_rid、dm_img_* 等），所以回放时无需真实的 wbi 密钥。

录制结果存放在 fixtures/api/<身份>/<主机>/<路径>/<键摘要>.json：
- 不保存任何请求头与 Cookie；
- 响应先经过 redact.redact_response 脱敏；
- BYTES 响应（弹幕 protobuf）以 base64 保存。
"""

from __future__ import annotations

from pathlib import Path
from urllib.parse import urlsplit, parse_qsl
import base64
import copy
import hashlib
import json
import os

from . import paths, redact

# 每次请求都会变、且不影响响应语义的参数
VOLATILE_PARAMS = {
    "wts", "w_rid", "dm_img_list", "dm_img_str", "dm_cover_img_str", "dm_img_inter",
    "hexsign", "context[ts]", "csrf",
    # 字幕文件地址上的临时签名；脱敏后响应里的地址变成 ?REDACTED
    "auth_key", "REDACTED",
}

IDENTITIES = ("anon", "normal", "vip")


def _norm_value(v):
    return str(v)


def request_key(req) -> dict:
    """规范化的请求描述，用作录制与回放的键。"""
    parts = urlsplit(req.url)
    params = dict(parse_qsl(parts.query, keep_blank_values=True))
    for k, v in (req.params or {}).items():
        params[k] = _norm_value(v)
    params = {k: v for k, v in sorted(params.items()) if k not in VOLATILE_PARAMS}
    body = None
    if req.json_data is not None:
        body = json.dumps(req.json_data, sort_keys=True, ensure_ascii=False)
    elif req.data is not None:
        body = "<form-or-raw-body>"  # ExClimbWuzhi 的 payload 每次都变，不参与键
    return {
        "method": req.request_type.name,
        "url": f"{parts.scheme}://{parts.netloc}{parts.path}",
        "params": params,
        "body": body,
        "response_type": req.response_type.name,
    }


def key_digest(key: dict) -> str:
    return hashlib.sha256(json.dumps(key, sort_keys=True, ensure_ascii=False).encode()).hexdigest()[:16]


# 录制根目录。样例探查（discover）时改到 .cache/，不污染 fixtures/；
# 真实冒烟用 --store（环境变量 BILI23_API_STORE）写到 .cache/smoke-<日期>/，不进仓库（P2 清单 Q9）
STORE_ROOT = Path(os.environ["BILI23_API_STORE"]) if os.environ.get("BILI23_API_STORE") else paths.FIXTURES / "api"


def _store_path(identity: str, key: dict) -> Path:
    parts = urlsplit(key["url"])
    slug = (parts.netloc + parts.path).strip("/").replace("/", "__")
    return STORE_ROOT / identity / slug / f"{key_digest(key)}.json"


def _encode(response_type: str, value):
    if response_type == "BYTES":
        return {"kind": "bytes", "base64": base64.b64encode(value).decode()}
    if response_type == "JSON":
        return {"kind": "json", "value": value}
    if response_type in ("TEXT", "REDIRECT_URL"):
        return {"kind": "text", "value": value}
    raise NotImplementedError(f"不支持录制的响应类型：{response_type}")


def _decode(entry):
    if entry["kind"] == "bytes":
        return base64.b64decode(entry["base64"])
    return copy.deepcopy(entry["value"])


class Recorder:
    """真实请求 + 录制。只用于"未登录 / 测试账号"三种身份。"""

    def __init__(self, identity: str, account_mid: str | None = None):
        assert identity in IDENTITIES
        self.identity = identity
        self.account_mid = account_mid
        self.saved: list[Path] = []

    def install(self):
        from util.network import request as req_mod
        original = req_mod.SyncNetWorkRequest.run
        recorder = self

        def run(self_req):
            value = original(self_req)
            recorder.save(self_req, value)
            return value

        req_mod.SyncNetWorkRequest.run = run

    def save(self, req, value):
        key = request_key(req)
        clean = redact.redact_response(key, value, self.account_mid)
        path = _store_path(self.identity, key)
        path.parent.mkdir(parents=True, exist_ok=True)
        entry = {"request": redact.redact_request(key, self.account_mid),
                 "response": _encode(key["response_type"], clean)}
        path.write_text(json.dumps(entry, ensure_ascii=False, indent=1, sort_keys=True) + "\n",
                        encoding="utf-8", newline="\n")
        self.saved.append(path)


class MissingRecording(KeyError):
    pass


class Replayer:
    """只回放，不联网。找不到录制时抛 MissingRecording。"""

    def __init__(self, identity: str):
        self.identity = identity
        self.used: set[Path] = set()
        self.missed: list[dict] = []

    def install(self):
        from util.network import request as req_mod
        replayer = self

        def run(self_req):
            return replayer.lookup(self_req)

        req_mod.SyncNetWorkRequest.run = run

    def lookup(self, req):
        key = request_key(req)
        path = _store_path(self.identity, key)
        if not path.exists():
            self.missed.append(key)
            raise MissingRecording(json.dumps(key, ensure_ascii=False))
        self.used.add(path)
        entry = json.loads(path.read_text(encoding="utf-8"))
        return _decode(entry["response"])
