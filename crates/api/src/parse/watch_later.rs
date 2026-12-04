//! 稍后再看（P16；2.x `parse/parser/watch_later.py`、`parse/episode/watch_later.py`）。只访问登录账号本人的列表（ADR-000 R6）。

use bili23_domain::{ContentKind, CoreError, LinkKind, ParsedItem, ParsedSource, SourceKind};
use serde_json::{Value, json};

use super::build::{Counter, arr, episode_duration, i, s, schema, u};
use super::flat::{self, Flat, truthy};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 每页条数（2.x `watch_later.py:12`）。
pub const PAGE_SIZE: u32 = 20;

const CATEGORY: &str = "WATCH_LATER";

/// 解析稍后再看。
///
/// 2.x 在请求前检查本地登录状态（`watch_later.py:21`，`base.py:227-235`）；3.x 的登录状态归 app 层，
/// 这里不预检，未登录时由接口的 `-101` 映射为 `AUTH_REQUIRED`。
///
/// # Errors
///
/// 未登录（`AUTH_REQUIRED`）、接口错误、结构不符。
pub async fn parse(api: &ApiClient, url: &str, opts: &ParseOptions) -> Result<Outcome, CoreError> {
    let page = flat::page(opts);
    // 稍后再看接口的关键词参数名为 key（2.x `search_url.py:9`）
    let keyword = flat::keyword(url, "key", opts);
    // 参数与顺序同 2.x `watch_later.py:34-42`；布尔值按 Python `str()` 写成 `False` / `True`
    let req = ApiRequest::new(&endpoints::WATCH_LATER)
        .param("pn", i64::from(page))
        .param("ps", i64::from(PAGE_SIZE))
        .param("viewed", 0)
        .param("key", keyword.as_str())
        .param("asc", "False")
        .param("need_split", "True")
        .param("web_location", "333.881");
    let v = api.json(&req).await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P16", "missing data"))?;
    let mut src = build(data, &keyword, page);
    // 网页版链接带 bvid 时定位到这个视频（v2.22.0，2.x #525），与列表播放页一样由 app 在已加载的页中定位
    src.target = crate::url::watch_later_bvid(url).map(bili23_domain::TargetKey::Bvid);
    Ok(Outcome::Source(Box::new(src)))
}

/// 由 P16 的 `data` 建树（2.x `WatchLaterEpisodeParser`）。
pub fn build(data: &Value, keyword: &str, page: u32) -> ParsedSource {
    let mut c = Counter::default();
    let items = arr(data, "list").iter().map(|v| item(v, &mut c)).collect();
    Flat {
        link_kind: LinkKind::WatchLater,
        category: CATEGORY,
        // 无关键词时为空，来源标题回退为类别名（2.x `episode/watch_later.py:10-12`）
        node_title: flat::with_keyword("", keyword),
        items,
        // 入口固定标签（2.x `episode/watch_later.py:14-22`）
        meta: json!({"source_title": flat::type_name(CATEGORY)}),
        page,
        pagination: flat::pagination(page, PAGE_SIZE, data.get("count").map(|_| u(data, "count"))),
    }
    .into_source()
}

/// 一条稍后再看（2.x `episode/watch_later.py:24-59`）。番剧条目的 `ep_id` 取 `bangumi.ep_id`，其余为空（`""`，即 0）。
fn item(v: &Value, c: &mut Counter) -> ParsedItem {
    let bangumi = truthy(v.get("bangumi"));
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
        ep_id: if bangumi {
            u(&v["bangumi"], "ep_id")
        } else {
            0
        },
        pubtime: i(v, "pubdate"),
        favtime: i(v, "add_at"),
        badge: if bangumi {
            s(v, "pgc_label")
        } else {
            String::new()
        },
        content: if bangumi {
            ContentKind::Pgc
        } else {
            ContentKind::Ugc
        },
        source: Some(SourceKind::WatchLater),
        unresolved: true,
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangumi_and_titles() {
        let data = json!({"count": 2, "list": [
            {"aid": 1, "bvid": "BV1", "cid": 2, "pic": "p", "duration": 3, "pubdate": 4, "add_at": 5, "title": "v", "pgc_label": ""},
            {"aid": 6, "bvid": "BV2", "cid": 7, "title": "b", "pgc_label": "番剧", "bangumi": {"ep_id": 8}}
        ]});
        let src = build(&data, "", 1);
        assert_eq!(src.title, "Watch Later");
        assert_eq!(src.root.title, "");
        assert_eq!(src.metas[0], json!({"source_title": "Watch Later"}));
        let it = src.root.items();
        assert_eq!(
            (it[0].ep_id, it[0].favtime, it[0].badge.as_str()),
            (0, 5, "")
        );
        assert_eq!(
            (it[1].ep_id, it[1].badge.as_str(), it[1].content),
            (8, "番剧", ContentKind::Pgc)
        );
        let searched = build(&json!({}), "k", 1);
        assert_eq!(searched.title, "Search: k");
        assert_eq!(searched.pagination.unwrap().total, None);
    }
}
