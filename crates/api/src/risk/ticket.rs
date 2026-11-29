//! `bili_ticket`：GenWebTicket（R5 R02；2.x `auth/cookie.py:159-187,239-248`）。
//!
//! `key_id` 与 HMAC 密钥都是 Web 端的公开常量（R5 §6.2 第 2 项），只在这里定义一份。

use hmac::{KeyInit as _, Mac as _};

use crate::endpoints;
use crate::net::ApiRequest;

/// `key_id`
pub const KEY_ID: &str = "ec02";
/// HMAC 密钥（Web 端公开常量）
pub const HMAC_KEY: &str = "XgwSnGZ1p";
/// 响应中没有 `ttl` 时使用的有效期（2.x 写死 3 天）
pub const FALLBACK_TTL_SECS: i64 = 3 * 24 * 3600;

/// HMAC-SHA256，输出小写十六进制。
///
/// # Panics
///
/// 不会 panic：HMAC 接受任意长度的密钥，`new_from_slice` 对 HMAC 恒为成功。
pub fn hmac_sha256_hex(key: &str, message: &str) -> String {
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes())
        .expect("HMAC 接受任意长度的密钥");
    mac.update(message.as_bytes());
    let mut out = String::with_capacity(64);
    for b in mac.finalize().into_bytes() {
        out.push(char::from(b"0123456789abcdef"[usize::from(b >> 4)]));
        out.push(char::from(b"0123456789abcdef"[usize::from(b & 0xF)]));
    }
    out
}

/// GenWebTicket 请求。`csrf` 是 `bili_jct`，未登录时为空串。
pub fn request(ts: i64, csrf: &str) -> ApiRequest {
    ApiRequest::new(&endpoints::GEN_WEB_TICKET)
        .param("key_id", KEY_ID)
        .param("hexsign", hmac_sha256_hex(HMAC_KEY, &format!("ts{ts}")))
        .param("context[ts]", ts.to_string())
        .param("csrf", csrf)
}

/// 从响应中取 ticket 与到期时间（`created_at + ttl`，F4；缺字段时按 `now + 3 天`）。
pub fn parse(v: &serde_json::Value, now: i64) -> Option<(String, i64)> {
    let data = v.get("data")?;
    let ticket = data.get("ticket")?.as_str()?.to_owned();
    if ticket.is_empty() {
        return None;
    }
    let created = data
        .get("created_at")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(now);
    let ttl = data
        .get("ttl")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(FALLBACK_TTL_SECS);
    Some((ticket, created + ttl))
}

/// 响应中附带的 wbi 密钥（`data.nav.img` / `data.nav.sub`，F4），作为 nav 之外的备用来源。
pub fn wbi_keys(v: &serde_json::Value) -> Option<(String, String)> {
    let nav = v.get("data")?.get("nav")?;
    let img = nav.get("img")?.as_str()?;
    let sub = nav.get("sub")?.as_str()?;
    (img.len() == 32 && sub.len() == 32).then(|| (img.to_owned(), sub.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_and_parse() {
        let r = request(10, "");
        let keys: Vec<&str> = r.params.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["key_id", "hexsign", "context[ts]", "csrf"]);
        let v = json!({"code": 0, "data": {"ticket": "t", "created_at": 100, "ttl": 50, "nav": {"img": "a".repeat(32), "sub": "b".repeat(32)}}});
        assert_eq!(parse(&v, 0), Some(("t".into(), 150)));
        assert_eq!(wbi_keys(&v), Some(("a".repeat(32), "b".repeat(32))));
        assert_eq!(
            parse(&json!({"data": {"ticket": "t"}}), 7),
            Some(("t".into(), 7 + FALLBACK_TTL_SECS))
        );
        assert_eq!(parse(&json!({"data": {"ticket": ""}}), 7), None);
        assert_eq!(parse(&json!({}), 7), None);
        assert_eq!(
            wbi_keys(&json!({"data": {"nav": {"img": "x", "sub": "y"}}})),
            None
        );
    }
}
