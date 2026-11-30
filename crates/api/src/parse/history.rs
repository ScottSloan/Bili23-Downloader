//! 历史记录（P15；2.x `parse/parser/history.py`、`parse/episode/history.py`）。只访问登录账号本人的记录（ADR-000 R6）。

use bili23_domain::{ContentKind, CoreError, LinkKind, ParsedItem, ParsedSource, SourceKind};
use serde_json::{Value, json};

use super::build::{Counter, arr, episode_duration, i, s, schema, u};
use super::flat::{self, Flat};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 每页条数。2.x 不把它发给接口（接口默认 20），只用于计算总页数（`history.py:12,61-70`）。
pub const PAGE_SIZE: u32 = 20;

const CATEGORY: &str = "HISTORY";

/// 已失效条目的角标（2.x `Translator.TIP_MESSAGES("EXPIRED")` 的英文原文）。
const EXPIRED: &str = "Expired";

/// 解析历史记录。
///
/// 2.x 在请求前检查本地登录状态（`history.py:21`，`base.py:227-235`）；3.x 的登录状态归 app 层，
/// 这里不预检，未登录时由接口的 `-101` 映射为 `AUTH_REQUIRED`。
///
/// # Errors
///
/// 未登录（`AUTH_REQUIRED`）、接口错误、结构不符。
pub async fn parse(api: &ApiClient, url: &str, opts: &ParseOptions) -> Result<Outcome, CoreError> {
    let page = flat::page(opts);
    let keyword = flat::keyword(url, "keyword", opts);
    // 参数与顺序同 2.x `history.py:34-44`
    let req = ApiRequest::new(&endpoints::HISTORY)
        .param("pn", i64::from(page))
        .param("keyword", keyword.as_str())
        .param("business", "archive")
        .param("add_time_start", 0)
        .param("add_time_end", 0)
        .param("arc_max_duration", 0)
        .param("arc_min_duration", 0)
        .param("device_type", 0)
        .param("web_location", "333.1391");
    let v = api.json(&req).await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P15", "missing data"))?;
    Ok(Outcome::Source(Box::new(build(data, &keyword, page))))
}

/// 由 P15 的 `data` 建树（2.x `HistoryEpisodeParser`）。
pub fn build(data: &Value, keyword: &str, page: u32) -> ParsedSource {
    let mut c = Counter::default();
    let items = arr(data, "list").iter().map(|v| item(v, &mut c)).collect();
    let total = data.get("page").map(|p| u(p, "total"));
    Flat {
        link_kind: LinkKind::History,
        category: CATEGORY,
        // 无关键词时为空，来源标题回退为类别名（2.x `episode/history.py:12-14`）
        node_title: flat::with_keyword("", keyword),
        items,
        // 入口固定标签（2.x `episode/history.py:16-24`）
        meta: json!({"source_title": flat::type_name(CATEGORY)}),
        page,
        pagination: flat::pagination(page, PAGE_SIZE, total),
    }
    .into_source()
}

/// 一条历史记录（2.x `episode/history.py:26-88`）。
///
/// 有意差异 D20：2.x 不给 `aid`（恒为 0；`history.oid` 对投稿而言就是 aid，但没有使用）；3.x 对投稿
/// （`business == "archive"`）取 `history.oid` 作为 aid。`ep_id` 取 `history.epid`，
/// 地址优先用接口给的 `uri`。`duration` 为 0 视为已失效（2.x 另有 `expired` 字段，不进入 `to_dict`，3.x 没有对应字段）。
fn item(v: &Value, c: &mut Counter) -> ParsedItem {
    let h = &v["history"];
    let business = s(h, "business");
    let bvid = s(h, "bvid");
    // 2.x `episode_data.get("duration") == 0`：字段缺失时不算失效
    let expired = v.get("duration").and_then(Value::as_f64) == Some(0.0);
    let show_title = s(v, "show_title");
    let title = if business == "pgc" && !show_title.is_empty() {
        format!("{} - {show_title}", s(v, "title"))
    } else {
        s(v, "title")
    };
    let uri = s(v, "uri");
    ParsedItem {
        order: c.bump(),
        title,
        cid: u(h, "cid"),
        aid: if business == "archive" {
            u(h, "oid")
        } else {
            0
        },
        ep_id: u(h, "epid"),
        url: if uri.is_empty() {
            flat::video_url(&bvid)
        } else {
            uri
        },
        bvid,
        cover: s(v, "cover"),
        duration: episode_duration(v),
        viewtime: i(v, "view_at"),
        badge: if expired {
            EXPIRED.to_owned()
        } else {
            s(v, "badge")
        },
        // archive 以及一切没见过的 business 都按投稿处理（2.x `episode/history.py:68-85`）
        content: match business.as_str() {
            "pgc" => ContentKind::Pgc,
            "cheese" => ContentKind::Cheese,
            _ => ContentKind::Ugc,
        },
        source: Some(SourceKind::History),
        unresolved: true,
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn business_titles_and_expired() {
        let row = |business: &str, extra: Value| {
            let mut v = json!({"title": "T", "cover": "c", "duration": 5, "view_at": 9, "badge": "b", "uri": "",
                "show_title": "S", "history": {"business": business, "bvid": "BV1", "cid": 2, "epid": 3}});
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            v
        };
        let data = json!({"page": {"total": 4}, "list": [
            row("archive", json!({})),
            row("pgc", json!({"uri": "u"})),
            row("pgc", json!({"show_title": ""})),
            row("cheese", json!({"duration": 0})),
            row("live", json!({})),
        ]});
        let src = build(&data, "", 1);
        assert_eq!(src.title, "History");
        assert_eq!(src.pagination.unwrap().total, Some(4));
        let it = src.root.items();
        assert_eq!((it[0].title.as_str(), it[0].aid, it[0].ep_id), ("T", 0, 3));
        assert_eq!(it[0].url, flat::video_url("BV1"));
        assert_eq!((it[1].title.as_str(), it[1].url.as_str()), ("T - S", "u"));
        assert_eq!(
            (it[1].content, it[2].title.as_str()),
            (ContentKind::Pgc, "T")
        );
        assert_eq!(
            (it[3].content, it[3].badge.as_str()),
            (ContentKind::Cheese, "Expired")
        );
        assert_eq!(
            (it[4].content, it[4].badge.as_str()),
            (ContentKind::Ugc, "b")
        );
        let searched = build(&json!({}), "k", 2);
        assert_eq!((searched.title.as_str(), searched.page), ("Search: k", 2));
    }
}
