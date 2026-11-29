//! 跳转类链接：短链（P23）、活动页（P24）。添加来源时就展开成最终链接（草案 01 §8）。

use bili23_domain::{CoreError, ErrorCode};

use super::build::invalid_link;
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest, Payload};

/// 展开短链（2.x `parse/parser/b23.py`）：跟随跳转取最终地址；最终地址与原地址相同时视为短链失效。
/// 只跟随站内跳转（网络层的跳转策略），`b23.tv` 与 `bili2233.cn` 都支持
/// （2.x 只处理 `b23`，`bili2233.cn` 会落到"未知的解析类型"，有意差异）。
///
/// # Errors
///
/// 地址中找不到 `https://`（`ARG_INVALID_URL`）；短链失效（`PARSE_SHORT_LINK_INVALID`）；网络错误。
pub async fn expand_short(api: &ApiClient, url: &str) -> Result<String, CoreError> {
    // 去掉协议头之前的无效字符（2.x `_normalize_url`）
    let url = match url.find("https://") {
        Some(p) => &url[p..],
        None => return Err(invalid_link(url, "short link must start with https://")),
    };
    let host_matches =
        |ep: &endpoints::Endpoint| url::Url::parse(url).is_ok_and(|u| ep.matches_url(&u));
    let ep = if host_matches(&endpoints::SHORT_LINK_ALT) {
        &endpoints::SHORT_LINK_ALT
    } else {
        &endpoints::SHORT_LINK
    };
    let req = ApiRequest::with_url(ep, url).map_err(|e| invalid_link(url, &e))?;
    let resp = api.send(&req).await?;
    let Payload::Redirect(to) = resp.payload else {
        return Err(super::build::schema(ep.id, "expected redirect"));
    };
    if to == url {
        return Err(
            CoreError::new(ErrorCode::ParseShortLinkInvalid, "short link expired").with("url", url),
        );
    }
    Ok(to)
}

/// 活动页（2.x `parse/parser/festival.py`）：从 `window.__INITIAL_STATE__` 中取 `videoInfo.bvid`。
///
/// # Errors
///
/// 页面中找不到初始状态或 BV 号时返回 `PARSE_SCHEMA_CHANGED`；网络错误。
pub async fn expand_festival(api: &ApiClient, url: &str) -> Result<String, CoreError> {
    let req = ApiRequest::with_url(&endpoints::FESTIVAL, url).map_err(|e| invalid_link(url, &e))?;
    let resp = api.send(&req).await?;
    let Payload::Text(html) = resp.payload else {
        return Err(super::build::schema("P24", "expected html"));
    };
    let bvid = initial_state(&html)
        .and_then(|v| v["videoInfo"]["bvid"].as_str().map(str::to_owned))
        .filter(|b| !b.is_empty())
        .ok_or_else(|| super::build::schema("P24", "no videoInfo.bvid in __INITIAL_STATE__"))?;
    Ok(format!("{}{bvid}", endpoints::VIDEO_PAGE))
}

/// 取 `window.__INITIAL_STATE__ = {...};` 中的 JSON（与 2.x 的正则 `({.*?});` 一致：到第一个能解析的 `};` 为止）。
fn initial_state(html: &str) -> Option<serde_json::Value> {
    let start = html.find("window.__INITIAL_STATE__")?;
    let rest = &html[start + "window.__INITIAL_STATE__".len()..];
    let rest = rest.trim_start().strip_prefix('=')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    // 非贪婪匹配到 `};`：从左到右逐个候选尝试解析
    let mut from = 0;
    while let Some(pos) = rest[from..].find("};") {
        let end = from + pos + 1;
        if let Ok(v) = serde_json::from_str(&rest[..end]) {
            return Some(v);
        }
        from = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_extraction() {
        let html = r#"<script>window.__INITIAL_STATE__ = {"a":"};","videoInfo":{"bvid":"BV1"}};(function(){})</script>"#;
        assert_eq!(initial_state(html).unwrap()["videoInfo"]["bvid"], "BV1");
        assert!(initial_state("<html></html>").is_none());
        assert!(initial_state("window.__INITIAL_STATE__ = [1];").is_none());
        assert!(initial_state("window.__INITIAL_STATE__ {").is_none());
        assert!(initial_state("window.__INITIAL_STATE__={bad};").is_none());
    }
}
