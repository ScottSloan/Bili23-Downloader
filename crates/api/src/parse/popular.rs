//! 每周必看（P20；2.x `parse/parser/popular.py`、`parse/episode/popular.py`）。

use bili23_domain::{ContentKind, CoreError, LinkKind, ParsedItem, ParsedSource, SourceKind};
use serde_json::{Value, json};

use super::Outcome;
use super::build::{Counter, arr, episode_duration, i, invalid_link, s, schema, titles, u};
use super::flat::{self, Flat};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

const CATEGORY: &str = "WEEKLY";

/// 解析每周必看链接（`num=` 期数）。不分页，页码恒为 1。
///
/// # Errors
///
/// 链接中没有期数（`ARG_INVALID_URL`，2.x `popular.py:10-12` 的"无效的链接"）、接口错误、结构不符。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    weekly_number: Option<u32>,
) -> Result<Outcome, CoreError> {
    let number = weekly_number.ok_or_else(|| invalid_link(url, "missing weekly number"))?;
    // 2.x `popular.py:25-29`
    let req = ApiRequest::new(&endpoints::POPULAR_WEEKLY)
        .param("number", i64::from(number))
        .param("web_location", "333.934");
    let v = api.json(&req).await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P20", "missing data"))?;
    Ok(Outcome::Source(Box::new(build(data)?)))
}

/// 由 P20 的 `data` 建树（2.x `PopularEpisodeParser`）。
///
/// # Errors
///
/// 缺少 `config.label` 时返回 `PARSE_SCHEMA_CHANGED`。
pub fn build(data: &Value) -> Result<ParsedSource, CoreError> {
    let label = data
        .pointer("/config/label")
        .and_then(Value::as_str)
        .ok_or_else(|| schema("P20", "missing data.config.label"))?;
    let mut c = Counter::default();
    let items = arr(data, "list")
        .iter()
        .map(|v| item(v, label, &mut c))
        .collect();
    Ok(Flat {
        link_kind: LinkKind::Popular,
        category: CATEGORY,
        node_title: label.to_owned(),
        items,
        // 2.x 只建一份空的 episode_data（`episode/popular.py:13-14`）
        meta: json!({}),
        page: 1,
        pagination: None,
    }
    .into_source())
}

/// 一条稿件（2.x `episode/popular.py:16-36`）。有 cid，不需要二次解析（2.x 不设 `NEED_PARSE_BIT`）。
fn item(v: &Value, label: &str, c: &mut Counter) -> ParsedItem {
    let bvid = s(v, "bvid");
    ParsedItem {
        order: c.bump(),
        title: s(v, "title"),
        aid: u(v, "aid"),
        cid: u(v, "cid"),
        url: flat::video_url(&bvid),
        bvid,
        cover: s(v, "pic"),
        duration: episode_duration(v),
        pubtime: i(v, "pubdate"),
        // 本期名称（来源列表名，不是结构上级）
        titles: titles(&[("source_title", label)]),
        content: ContentKind::Ugc,
        source: Some(SourceKind::Popular),
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_missing_label() {
        let data = json!({"config": {"label": "第1期"}, "list": [
            {"aid": 1, "bvid": "BV1", "cid": 2, "pic": "p", "duration": 3, "pubdate": 4, "title": "t"}
        ]});
        let src = build(&data).unwrap();
        assert_eq!(
            (src.title.as_str(), src.page, src.pagination),
            ("第1期", 1, None)
        );
        let it = src.root.items();
        assert_eq!((it[0].cid, it[0].unresolved), (2, false));
        assert_eq!(it[0].titles["source_title"], "第1期");
        assert_eq!(src.metas[0], json!({}));
        assert!(build(&json!({"list": []})).is_err());
    }
}
