"""
脱敏规则（ADR-001：导出的接口响应必须去掉 Cookie、mid、签名参数）。

- 请求：不保存请求头与 Cookie；wts / w_rid / csrf 等已在 net.VOLATILE_PARAMS 中剔除；
  其余参数中等于测试账号 mid 的值替换为占位符。
- 响应：
  * 测试账号自己的 mid（出现在任何位置）替换为 PLACEHOLDER_MID；
  * nav（登录状态）只保留 isLogin、vipStatus、vipType 与占位的 wbi_img；
  * 设备标识（buvid3/4）、bili_ticket 替换为占位符；
  * CDN 地址的查询串（含客户端 IP 编码 oi、签名 upsig、deadline 等）整体替换；
  * 活动页 HTML 只保留 window.__INITIAL_STATE__ 一段。

verify() 对 fixtures/ 做独立复查，发现残留就失败。
"""

from __future__ import annotations

from pathlib import Path
import json
import re

PLACEHOLDER_MID = 10000001
REDACTED = "REDACTED"

CDN_HOST = re.compile(r"(bilivideo|akamaized|mcdn|szbdyd|bilicdn|hdslb\.com/.*\?|cn-[a-z]+-[a-z]+-\d+|auth_key="
                      r"|[?&](upsig|deadline|oi|nbs|trid|uipk|mid|platform|gen|os|og)="
                      r"|\.(m4s|flv|mp4|m4a|mp3|flac)\?)", re.I)
URL_WITH_QUERY = re.compile(r"^((?:https?:)?//[^?\s]+)\?.+$")
# 与客户端 IP、登录者身份相关的字段，出现在任何位置都整体替换
SENSITIVE_KEYS = {"ip_info", "ip", "zone_ip", "login_mid_hash", "client_ip", "addr"}
INITIAL_STATE = re.compile(r"window\.__INITIAL_STATE__\s*=\s*(\{.*?\});", re.S)


def _is_mid(value, mid: str | None) -> bool:
    return mid is not None and str(value) == str(mid)


def _walk(obj, mid: str | None):
    if isinstance(obj, dict):
        return {k: (REDACTED if k in SENSITIVE_KEYS else _walk(v, mid)) for k, v in obj.items()}
    if isinstance(obj, list):
        return [_walk(v, mid) for v in obj]
    if isinstance(obj, bool):
        return obj
    if isinstance(obj, int) and _is_mid(obj, mid):
        return PLACEHOLDER_MID
    if isinstance(obj, str):
        if _is_mid(obj, mid):
            return str(PLACEHOLDER_MID)
        m = URL_WITH_QUERY.match(obj)
        if m and CDN_HOST.search(obj):
            return f"{m.group(1)}?{REDACTED}"
        if mid and len(str(mid)) >= 5 and str(mid) in obj:
            return obj.replace(str(mid), str(PLACEHOLDER_MID))
    return obj


def _endpoint(key: dict) -> str:
    return key["url"].split("://", 1)[-1]


def redact_response(key: dict, value, mid: str | None):
    ep = _endpoint(key)
    if isinstance(value, (bytes, bytearray)):
        return bytes(value)
    if isinstance(value, str):
        if "/festival/" in ep:
            m = INITIAL_STATE.search(value)
            if m:
                return f"<script>window.__INITIAL_STATE__={m.group(1)};</script>"
        return _walk(value, mid)

    value = _walk(value, mid)
    data = value.get("data") if isinstance(value, dict) else None
    if ep.endswith("/x/web-interface/nav") and isinstance(data, dict):
        value["data"] = {
            "isLogin": data.get("isLogin"),
            "vipStatus": data.get("vipStatus"),
            "vipType": data.get("vipType"),
            "wbi_img": {"img_url": "https://i0.hdslb.com/bfs/wbi/" + "0" * 32 + ".png",
                        "sub_url": "https://i0.hdslb.com/bfs/wbi/" + "0" * 32 + ".png"},
        }
    if ep.endswith("/x/frontend/finger/spi") and isinstance(data, dict):
        value["data"] = {k: REDACTED for k in data}
    if ep.endswith("/x/player/wbi/v2") and isinstance(data, dict) and data.get("name"):
        data["name"] = REDACTED  # 登录者昵称
    if "Ticket/GenWebTicket" in ep and isinstance(data, dict):
        data["ticket"] = REDACTED
        if isinstance(data.get("nav"), dict):
            data["nav"] = {k: "0" * 32 for k in data["nav"]}
    return value


def redact_request(key: dict, mid: str | None) -> dict:
    out = dict(key)
    out["params"] = {k: (str(PLACEHOLDER_MID) if _is_mid(v, mid) else v)
                     for k, v in key["params"].items()}
    if out.get("body") and mid:
        out["body"] = out["body"].replace(str(mid), str(PLACEHOLDER_MID))
    return out


# ---------------------------------------------------------------------------
# 独立复查
# ---------------------------------------------------------------------------

LEAK_PATTERNS = [
    (re.compile(r"SESSDATA", re.I), "Cookie 名 SESSDATA"),
    (re.compile(r"bili_jct", re.I), "Cookie 名 bili_jct"),
    (re.compile(r"DedeUserID", re.I), "Cookie 名 DedeUserID"),
    (re.compile(r"buvid[34]=", re.I), "设备标识 Cookie"),
    (re.compile(r"[?&](oi|upsig|deadline|uipk|nbs|trid|mid)=", re.I), "CDN 地址中的个人或签名参数"),
    (re.compile(r"[?&](w_rid|wts|csrf)=", re.I), "签名参数"),
    # compliance-allow(A3): 这里是检测录制中是否混入令牌字段，本身不使用该参数
    (re.compile(r'"(access_key|refresh_token)"\s*:', re.I), "令牌字段"),
    (re.compile(r"auth_key=", re.I), "带签名的字幕地址"),
    (re.compile(r'"(ip|zone_ip|client_ip)"\s*:\s*"(?!REDACTED)', re.I), "客户端 IP"),
]


WBI_EXEMPT = {"签名参数", "CDN 地址中的个人或签名参数"}


def verify(root: Path, account_mids: list[str]) -> list[str]:
    problems = []
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        rel = path.relative_to(root.parent).as_posix()
        if path.stat().st_size > 1024 * 1024:
            problems.append(f"{rel}：单文件超过 1 MB")
        for pat, desc in LEAK_PATTERNS:
            # wbi 黄金样例的输出本来就是带 wts / w_rid 的查询串（密钥是虚构的），不算泄漏
            if rel.startswith("fixtures/golden/wbi/") and desc in WBI_EXEMPT:
                continue
            if pat.search(text):
                problems.append(f"{rel}：发现{desc}")
        for mid in account_mids:
            if re.search(rf"(?<!\d){re.escape(mid)}(?!\d)", text):
                problems.append(f"{rel}：发现测试账号 mid")
    total = sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
    if total > 20 * 1024 * 1024:
        problems.append(f"fixtures/ 合计 {total / 1024 / 1024:.1f} MB，超过 20 MB")
    return problems
