"""
测试账号凭据：只存本机系统凭据库，不进仓库、不进 CI、不进日志（P0 清单 Q4、ADR-007）。

Windows 上使用凭据管理器的"普通凭据"，目标名为 `bili23-next-dev:<账号>`，
账号取 `test-normal`（无大会员）或 `test-vip`（有大会员）。
以后 P2 的 `cargo xtask smoke --live` 读同一处凭据。
"""

from __future__ import annotations

import datetime
import getpass
import json
import sys

ACCOUNTS = ("test-normal", "test-vip")
SERVICE = "bili23-next-dev"


def _target(account: str) -> str:
    if account not in ACCOUNTS:
        raise SystemExit(f"未知账号 {account}，只能是 {', '.join(ACCOUNTS)}")
    return f"{SERVICE}:{account}"


if sys.platform == "win32":
    import ctypes
    from ctypes import wintypes

    CRED_TYPE_GENERIC = 1
    CRED_PERSIST_LOCAL_MACHINE = 2

    class CREDENTIAL(ctypes.Structure):
        _fields_ = [
            ("Flags", wintypes.DWORD),
            ("Type", wintypes.DWORD),
            ("TargetName", wintypes.LPWSTR),
            ("Comment", wintypes.LPWSTR),
            ("LastWritten", wintypes.FILETIME),
            ("CredentialBlobSize", wintypes.DWORD),
            ("CredentialBlob", ctypes.POINTER(ctypes.c_char)),
            ("Persist", wintypes.DWORD),
            ("AttributeCount", wintypes.DWORD),
            ("Attributes", ctypes.c_void_p),
            ("TargetAlias", wintypes.LPWSTR),
            ("UserName", wintypes.LPWSTR),
        ]

    _advapi = ctypes.WinDLL("advapi32", use_last_error=True)
    _advapi.CredWriteW.argtypes = [ctypes.POINTER(CREDENTIAL), wintypes.DWORD]
    _advapi.CredReadW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                                  ctypes.POINTER(ctypes.POINTER(CREDENTIAL))]
    _advapi.CredDeleteW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD]
    _advapi.CredFree.argtypes = [ctypes.c_void_p]

    def _write(target: str, secret: str) -> None:
        blob = json.dumps({"cookie": secret, "set_at": datetime.date.today().isoformat()}).encode("utf-8")
        buf = ctypes.create_string_buffer(blob, len(blob))
        cred = CREDENTIAL()
        cred.Type = CRED_TYPE_GENERIC
        cred.TargetName = target
        cred.Comment = "Bili23 Downloader 3.x 开发用测试账号（golden-export）"
        cred.CredentialBlobSize = len(blob)
        cred.CredentialBlob = ctypes.cast(buf, ctypes.POINTER(ctypes.c_char))
        cred.Persist = CRED_PERSIST_LOCAL_MACHINE
        cred.UserName = target.split(":", 1)[1]
        if not _advapi.CredWriteW(ctypes.byref(cred), 0):
            raise OSError(ctypes.get_last_error(), "CredWriteW 失败")

    def _read(target: str) -> dict | None:
        p = ctypes.POINTER(CREDENTIAL)()
        if not _advapi.CredReadW(target, CRED_TYPE_GENERIC, 0, ctypes.byref(p)):
            return None
        try:
            c = p.contents
            raw = ctypes.string_at(c.CredentialBlob, c.CredentialBlobSize)
            return json.loads(raw.decode("utf-8"))
        finally:
            _advapi.CredFree(p)

    def _delete(target: str) -> bool:
        return bool(_advapi.CredDeleteW(target, CRED_TYPE_GENERIC, 0))
else:  # 目前只在维护者的 Windows 机器上使用
    def _write(target: str, secret: str) -> None:
        raise SystemExit("目前只支持 Windows 凭据管理器")

    def _read(target: str) -> dict | None:
        return None

    def _delete(target: str) -> bool:
        return False


def set_interactive(account: str) -> None:
    target = _target(account)
    print(f"请粘贴 {account} 的 Cookie（输入不会回显，回车结束）。不要把 Cookie 发到对话、issue 或日志中。")
    secret = getpass.getpass("Cookie: ").strip()
    if "SESSDATA=" not in secret:
        raise SystemExit("看起来不是完整的 Cookie（缺少 SESSDATA），未保存。")
    _write(target, secret)
    print(f"已保存到系统凭据库：{target}")


def show() -> None:
    """只显示是否已录入与录入日期，不回显内容。"""
    for a in ACCOUNTS:
        v = _read(_target(a))
        print(f"{a}: {'已录入（' + v.get('set_at', '?') + '）' if v else '未录入'}")


def delete(account: str) -> None:
    print("已删除" if _delete(_target(account)) else "没有该凭据")


def get_cookie(account: str) -> str | None:
    """供录制使用。返回值只在内存中使用，绝不写入文件或日志。"""
    v = _read(_target(account))
    return v["cookie"] if v else None
