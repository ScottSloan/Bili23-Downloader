//! 收藏夹（P10；2.x `parse/parser/favlist.py`、`parse/episode/favlist.py`）。

use bili23_domain::{ContentKind, CoreError, LinkKind, ParsedItem, ParsedSource, SourceKind};
use serde_json::{Value, json};

use super::build::{Counter, arr, episode_duration, i, invalid_link, s, schema, u};
use super::flat::{self, Flat, truthy};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 每页条数（2.x `favlist.py:13`）。
pub const PAGE_SIZE: u32 = 40;

const CATEGORY: &str = "FAVORITES";

/// 解析收藏夹链接（`ml{id}` 或 `fid=`）。
///
/// # Errors
///
/// 链接中没有 `media_id`（`ARG_INVALID_URL`，2.x `favlist.py:15-21` 的"无效的链接"）、接口错误、结构不符。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    media_id: Option<u64>,
    opts: &ParseOptions,
) -> Result<Outcome, CoreError> {
    let media_id = media_id.ok_or_else(|| invalid_link(url, "missing favlist media_id"))?;
    let page = flat::page(opts);
    let keyword = flat::keyword(url, "keyword", opts);
    // 参数与顺序同 2.x `favlist.py:41-51`
    let req = ApiRequest::new(&endpoints::FAV_RESOURCES)
        .param("media_id", media_id.to_string())
        .param("pn", i64::from(page))
        .param("ps", i64::from(PAGE_SIZE))
        .param("keyword", keyword.as_str())
        .param("order", "mtime")
        .param("type", 0)
        .param("tid", 0)
        .param("platform", "web")
        .param("web_location", "333.1387");
    let v = api.json(&req).await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P10", "missing data"))?;
    Ok(Outcome::Source(Box::new(build(data, &keyword, page)?)))
}

/// 由 P10 的 `data` 建树（2.x `FavlistEpisodeParser`）。
///
/// # Errors
///
/// 缺少 `info`、`info.upper` 时返回 `PARSE_SCHEMA_CHANGED`。
pub fn build(data: &Value, keyword: &str, page: u32) -> Result<ParsedSource, CoreError> {
    let info = data
        .get("info")
        .filter(|i| i.is_object())
        .ok_or_else(|| schema("P10", "missing data.info"))?;
    let upper = info
        .get("upper")
        .filter(|u| u.is_object())
        .ok_or_else(|| schema("P10", "missing data.info.upper"))?;
    let title = s(info, "title");
    // 2.x `episode/favlist.py:16-22`
    let meta = json!({
        "favorites_name": title,
        "favorites_id": u(info, "id"),
        "favorites_owner": s(upper, "name"),
        "favorites_owner_id": u(upper, "mid"),
    });
    let mut c = Counter::default();
    // 搜索无结果时 medias 为 null（2.x `episode/favlist.py:7-8`）
    let items = arr(data, "medias")
        .iter()
        .map(|m| item(m, &mut c))
        .collect();
    Ok(Flat {
        link_kind: LinkKind::Favlist,
        category: CATEGORY,
        node_title: flat::with_keyword(&title, keyword),
        items,
        meta,
        page,
        pagination: flat::pagination(
            page,
            PAGE_SIZE,
            info.get("media_count").map(|_| u(info, "media_count")),
        ),
    }
    .into_source())
}

/// 一条收藏（2.x `episode/favlist.py:24-68`）。
///
/// 有意差异 D19：2.x 不给 `aid`（恒为 0），而把资源 ID（`id`，投稿即 aid）放进 `ep_id`（`episode/favlist.py:24-36`）。
/// 3.x 对投稿把 `id` 作为 aid，`ep_id` 为 0（番剧条目要二次解析后才知道剧集）。
fn item(m: &Value, c: &mut Counter) -> ParsedItem {
    let ogv = truthy(m.get("ogv"));
    let pages = u(m, "page");
    let bvid = s(m, "bvid");
    let (title, badge) = if ogv {
        (
            format!("{} - {}", s(m, "title"), s(m, "intro")),
            s(&m["ogv"], "type_name"),
        )
    } else if pages > 1 {
        (s(m, "title"), "分P".to_owned())
    } else {
        (s(m, "title"), String::new())
    };
    ParsedItem {
        order: c.bump(),
        title,
        badge,
        url: flat::video_url(&bvid),
        bvid,
        cover: s(m, "cover"),
        duration: episode_duration(m),
        aid: if ogv { 0 } else { u(m, "id") },
        pubtime: i(m, "pubtime"),
        favtime: i(m, "fav_time"),
        page_count: u32::try_from(pages).unwrap_or(u32::MAX),
        content: if ogv {
            ContentKind::Pgc
        } else {
            ContentKind::Ugc
        },
        source: Some(SourceKind::Favlist),
        fav_multi_part: pages > 1,
        unresolved: true,
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogv_multi_part_and_empty() {
        let data = json!({"info": {"title": "F", "id": 7, "media_count": 3, "upper": {"name": "U", "mid": 9}},
        "medias": [
            {"bvid": "BV1", "id": 1, "title": "a", "intro": "i", "page": 1, "cover": "c", "duration": 3, "pubtime": 4, "fav_time": 5, "ogv": null},
            {"bvid": "BV2", "id": 2, "title": "b", "intro": "i", "page": 3, "ogv": {}},
            {"bvid": "BV3", "id": 3, "title": "o", "intro": "第1集", "page": 2, "ogv": {"type_name": "番剧"}}
        ]});
        let src = build(&data, "", 1).unwrap();
        assert_eq!(src.title, "F");
        assert_eq!(src.metas[0]["favorites_owner_id"], 9);
        assert_eq!(src.pagination.unwrap().total, Some(3));
        let it = src.root.items();
        assert_eq!((it[0].aid, it[0].ep_id, it[0].favtime), (1, 0, 5));
        assert_eq!((it[0].badge.as_str(), it[0].fav_multi_part), ("", false));
        assert_eq!(
            (it[1].badge.as_str(), it[1].fav_multi_part, it[1].page_count),
            ("分P", true, 3)
        );
        assert_eq!(it[1].content, ContentKind::Ugc);
        assert_eq!(
            (it[2].title.as_str(), it[2].badge.as_str()),
            ("o - 第1集", "番剧")
        );
        assert_eq!(it[2].content, ContentKind::Pgc);
        let empty = build(
            &json!({"info": {"title": "F", "upper": {}}, "medias": null}),
            "k",
            1,
        )
        .unwrap();
        assert_eq!(empty.title, "F - Search: k");
        assert!(empty.root.children.is_empty());
        assert!(build(&json!({}), "", 1).is_err());
        assert!(build(&json!({"info": {}}), "", 1).is_err());
    }
}
