//! 开发用（feature `dev`，发布产物不开启，P2 清单 Q15）：读取 golden-export 录入的测试账号 Cookie。
//!
//! golden-export 把测试账号的 Cookie 存在 Windows 凭据管理器的普通凭据中，目标名 `bili23-next-dev:<账号>`，
//! 内容是 `{"cookie": "...", "set_at": "..."}`（`tools/golden-export/golden_export/cred.py`）。
//! 这里只读，不写、不删；其他平台上返回 `None`（目前只在维护者的 Windows 机器上使用）。

/// 测试账号的 Cookie（请求头形式）；没有录入时返回 `None`。`account` 为 `test-normal` 或 `test-vip`。
///
/// # Errors
///
/// 账号名不是这两者之一，或凭据内容损坏时返回错误文本。
pub fn test_account_cookie(account: &str) -> Result<Option<String>, String> {
    if !matches!(account, "test-normal" | "test-vip") {
        return Err(format!("unknown test account {account}"));
    }
    let Some(blob) = read_generic(&format!("bili23-next-dev:{account}")) else {
        return Ok(None);
    };
    let v: serde_json::Value =
        serde_json::from_slice(&blob).map_err(|e| format!("corrupted credential: {e}"))?;
    Ok(v.get("cookie")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned))
}

#[cfg(windows)]
#[allow(unsafe_code)] // 凭据管理器只有 C 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
fn read_generic(target: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };
    let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY：wide 以 0 结尾；成功时 p 指向系统分配的 CREDENTIALW，用完后 CredFree 释放
    let ok = unsafe { CredReadW(wide.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut p) };
    if ok == 0 || p.is_null() {
        return None;
    }
    // SAFETY：CredReadW 成功时 CredentialBlob 指向 CredentialBlobSize 字节的有效缓冲区
    let out = unsafe {
        let c = &*p;
        if c.CredentialBlob.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        }
    };
    // SAFETY：p 由 CredReadW 分配
    unsafe { CredFree(p.cast()) };
    Some(out)
}

#[cfg(not(windows))]
fn read_generic(_target: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_accounts() {
        assert!(test_account_cookie("someone").is_err());
        // 没有录入时返回 None（CI 上没有这类凭据）；录入了也只检查格式，不打印内容
        if let Ok(Some(c)) = test_account_cookie("test-normal") {
            assert!(c.contains("SESSDATA="));
        }
    }
}
