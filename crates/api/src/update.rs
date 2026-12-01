//! 检查更新（ADR-005 §4：只检查、不自动更新；R2 U1；R4：不用 verhub 的 Rust SDK，直接调用它的 HTTP API）。
//!
//! verhub 是第三方的版本发布服务（不是 B 站接口，不进接口目录）。请求用**独立的、不带 B 站 Cookie 的**
//! 传输层（由 app 按应用的代理配置建立），只发版本号、是否包含预发布与语言偏好，不做任何事件采集。
//! 接口与 2.x 使用的 SDK 相同（`verhub_sdk/public_api.py:119-156`）：
//! `POST {VERHUB_BASE}/public/{projectKey}/versions/check-update`。

use bili23_domain::{CoreError, ErrorCode, UpdateInfo};
use serde_json::{Value, json};

use crate::net::request::{Body, Method, ResponseKind};
use crate::net::{Payload, ProxyMode, Transport, WireRequest};

/// verhub 的 API 根地址（2.x `util/misc/update.py:14`）。
pub const VERHUB_BASE: &str = "https://verhub.hanloth.cn/api/v1";
/// 项目标识（2.x `util/misc/update.py:15`）。
pub const PROJECT_KEY: &str = "scottsloan-bili23-downloader";

/// 一次检查的参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateQuery {
    /// 当前版本（语义化版本号，例如 `3.0.0-alpha.0`）
    pub current_version: String,
    /// 当前的可比较版本号（例如 `3.0.0`）
    pub comparable_version: String,
    /// 是否把预发布版本纳入比较（配置 `update.include_prerelease`）
    pub include_preview: bool,
    /// 语言偏好（`zh-CN` / `zh-TW` / `en-US`；`None` 表示不提）
    pub locale: Option<String>,
    /// User-Agent 末尾追加的应用标识
    pub app_identifier: String,
}

/// 语义化版本号的可比较部分：去掉预发布与构建元数据（`3.0.0-alpha.0` → `3.0.0`）。
pub fn comparable_version(version: &str) -> String {
    version
        .split(['-', '+'])
        .next()
        .unwrap_or(version)
        .to_owned()
}

/// 界面语言 → verhub 的语言标签（2.x `to_verhub_locale`，`update.py:37-59`）。
pub fn verhub_locale(language: &str) -> Option<String> {
    let tag = language.trim().replace('_', "-").to_ascii_lowercase();
    if tag.is_empty() || tag == "auto" {
        return None;
    }
    let mut sub = tag.split('-');
    if sub.next() == Some("zh") {
        let traditional = sub.any(|s| matches!(s, "tw" | "hk" | "mo" | "hant"));
        return Some(if traditional { "zh-TW" } else { "zh-CN" }.to_owned());
    }
    Some("en-US".to_owned())
}

fn bad(msg: &str) -> CoreError {
    CoreError::new(ErrorCode::ParseSchemaChanged, msg.to_owned()).with("endpoint", "verhub")
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 解析 `check-update` 的响应（`skipped` 由 app 按配置填写）。
///
/// # Errors
///
/// 缺少 `should_update` 或 `latest_version.version` 时返回 `PARSE_SCHEMA_CHANGED`。
pub fn parse_response(v: &Value, current_version: &str) -> Result<UpdateInfo, CoreError> {
    let should_update = v
        .get("should_update")
        .and_then(Value::as_bool)
        .ok_or_else(|| bad("missing should_update"))?;
    let latest = v
        .get("latest_version")
        .filter(|l| l.is_object())
        .ok_or_else(|| bad("missing latest_version"))?;
    let version = latest
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("missing latest_version.version"))?;
    Ok(UpdateInfo {
        should_update,
        required: v.get("required").and_then(Value::as_bool).unwrap_or(false),
        current_version: current_version.to_owned(),
        version: version.to_owned(),
        title: latest
            .get("title")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        notes: text(latest, "content"),
        url: text(latest, "download_url"),
        prerelease: latest
            .get("is_preview")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        skipped: false,
    })
}

/// 请求一次 `check-update`。
///
/// # Errors
///
/// 网络错误（`NET_*`）、非 2xx（`NET_HTTP_STATUS`）、响应格式不对（`PARSE_SCHEMA_CHANGED`）。
pub async fn check(
    transport: &dyn Transport,
    proxy_mode: ProxyMode,
    q: &UpdateQuery,
) -> Result<UpdateInfo, CoreError> {
    let mut body = json!({
        "current_version": q.current_version,
        "current_comparable_version": q.comparable_version,
        "include_preview": q.include_preview,
    });
    if let Some(l) = &q.locale {
        body["locale"] = json!(l);
    }
    let req = WireRequest {
        endpoint: "verhub",
        method: Method::Post,
        url: format!("{VERHUB_BASE}/public/{PROJECT_KEY}/versions/check-update"),
        query: Vec::new(),
        headers: vec![
            ("Accept".into(), "application/json".into()),
            ("X-Verhub-Platform".into(), std::env::consts::OS.into()),
        ],
        body: Some(Body::Json(body)),
        response: ResponseKind::Json,
    };
    let resp = transport
        .execute(&req)
        .await
        .map_err(|e| e.into_core("verhub", proxy_mode))?;
    if !(200..300).contains(&resp.status) {
        return Err(
            CoreError::new(ErrorCode::NetHttpStatus, format!("http {}", resp.status))
                .with("endpoint", "verhub")
                .with("http_status", resp.status)
                .retryable(resp.status >= 500),
        );
    }
    match resp.payload {
        Payload::Json(v) => parse_response(&v, &q.current_version),
        _ => Err(bad("expected json payload")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_locales() {
        assert_eq!(comparable_version("3.0.0-alpha.0"), "3.0.0");
        assert_eq!(comparable_version("3.1.2+abc"), "3.1.2");
        assert_eq!(comparable_version("3.1.2"), "3.1.2");
        assert_eq!(verhub_locale("zh-CN").as_deref(), Some("zh-CN"));
        assert_eq!(verhub_locale("zh_HK").as_deref(), Some("zh-TW"));
        assert_eq!(verhub_locale("zh-Hant-TW").as_deref(), Some("zh-TW"));
        assert_eq!(verhub_locale("en").as_deref(), Some("en-US"));
        assert_eq!(verhub_locale("Auto"), None);
        assert_eq!(verhub_locale(""), None);
    }

    #[test]
    fn parse() {
        let v = json!({
            "should_update": true,
            "required": false,
            "latest_version": {"version": "3.0.1", "title": "", "content": "修复", "download_url": "https://example.com/d", "is_preview": false}
        });
        let u = parse_response(&v, "3.0.0").unwrap();
        assert!(u.should_update);
        assert_eq!(u.version, "3.0.1");
        assert_eq!(u.title, None);
        assert_eq!(u.notes, "修复");
        assert_eq!(u.url, "https://example.com/d");
        assert_eq!(u.current_version, "3.0.0");
        assert!(parse_response(&json!({"should_update": true}), "3").is_err());
        assert!(parse_response(&json!({}), "3").is_err());
    }
}
