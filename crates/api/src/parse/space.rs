//! 个人空间（P21、P22；2.x `parse/parser/space.py`、`parse/episode/space.py`）。

use bili23_domain::{
    ContentKind, CoreError, ItemFlags, LinkKind, ParsedItem, ParsedSource, SourceKind,
};
use serde_json::{Value, json};

use super::build::{Counter, arr, b, episode_duration, i, s, schema, u};
use super::flat::{self, Flat};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};
use crate::risk::fingerprint::DM_SPACE;

/// 每页条数（2.x `space.py:23`）。
pub const PAGE_SIZE: u32 = 40;

const CATEGORY: &str = "PROFILE";

/// 解析个人空间链接。
///
/// 2.x 用类级字典缓存 UP 主用户名（`space.py:16-17,77-90`），3.x 每页都查一次 P22（缓存归 app 层）。
///
/// # Errors
///
/// 接口错误、结构不符。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    mid: u64,
    opts: &ParseOptions,
) -> Result<Outcome, CoreError> {
    let page = flat::page(opts);
    let keyword = flat::keyword(url, "keyword", opts);
    let mid_text = mid.to_string();
    // 参数与顺序同 2.x `space.py:50-66`
    let req = ApiRequest::new(&endpoints::SPACE_ARCS)
        .param("pn", i64::from(page))
        .param("ps", i64::from(PAGE_SIZE))
        .param("tid", 0)
        .param("special_type", "")
        .param("order", "pubdate")
        .param("mid", mid_text.as_str())
        .param("index", 0)
        .param("keyword", keyword.as_str())
        .param("order_avoided", "true")
        .param("platform", "web")
        .param("web_location", "333.1387");
    let arcs = api.json(&DM_SPACE.apply(req)).await?;
    let card = api
        .json(&ApiRequest::new(&endpoints::USER_CARD).param("mid", mid_text.as_str()))
        .await?;
    let name = card
        .pointer("/data/card/name")
        .and_then(Value::as_str)
        .ok_or_else(|| schema("P22", "missing data.card.name"))?;
    let data = arcs
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P21", "missing data"))?;
    Ok(Outcome::Source(Box::new(build(
        data, &mid_text, name, &keyword, page,
    ))))
}

/// 由 P21 的 `data` 建树（2.x `SpaceEpisodeParser`）。`mid` 是链接路径中的原文，写进 `space_owner_id`
/// （2.x 是字符串，3.x 为整数，有意差异 D21）。
pub fn build(data: &Value, mid: &str, name: &str, keyword: &str, page: u32) -> ParsedSource {
    let mut c = Counter::default();
    // 按关键词搜索没有结果时 vlist 可能缺失（2.x `episode/space.py:7-9`）
    let items = data
        .get("list")
        .map(|l| arr(l, "vlist"))
        .unwrap_or_default()
        .iter()
        .map(|v| item(v, &mut c))
        .collect();
    let total = data.get("page").map(|p| u(p, "count"));
    Flat {
        link_kind: LinkKind::Space,
        category: CATEGORY,
        node_title: flat::with_keyword(name, keyword),
        items,
        // 有意差异 D21：2.x 的 space_owner_id 是字符串（`space.py:84-87`），3.x 为整数（不是数字时保留原文）
        meta: json!({"space_owner": name, "space_owner_id": mid.parse::<u64>().map_or_else(|_| json!(mid), |n| json!(n))}),
        page,
        pagination: flat::pagination(page, PAGE_SIZE, total),
    }
    .into_source()
}

/// 角标（2.x `episode/space.py:38-48`）。
fn badge(v: &Value) -> &'static str {
    if b(v, "is_charging_arc") {
        "充电专属"
    } else if b(v, "is_lesson_video") {
        "课程"
    } else if b(v, "is_union_video") {
        "合作"
    } else {
        ""
    }
}

/// 标记可以同时有几个，不像角标只取一个。
fn flags(v: &Value) -> ItemFlags {
    let mut f = ItemFlags::empty();
    f.set(ItemFlags::CHARGING, b(v, "is_charging_arc"));
    f.set(ItemFlags::COOPERATION, b(v, "is_union_video"));
    f
}

/// 一条投稿（2.x `episode/space.py:23-36,50-57`）。
fn item(v: &Value, c: &mut Counter) -> ParsedItem {
    let bvid = s(v, "bvid");
    ParsedItem {
        order: c.bump(),
        title: s(v, "title"),
        aid: u(v, "aid"),
        url: flat::video_url(&bvid),
        bvid,
        cover: s(v, "pic"),
        duration: episode_duration(v),
        // 有意差异 D18：2.x 把稿件所属合集的 season_id 放进 ep_id（`episode/space.py:30`）。
        // 3.x 的 ep_id 只表示番剧 / 课堂的剧集，投稿为 0；合集 ID 放进 collection_id
        collection_id: u(v, "season_id"),
        pubtime: i(v, "created"),
        badge: badge(v).to_owned(),
        flags: flags(v),
        content: if b(v, "is_lesson_video") {
            ContentKind::Cheese
        } else {
            ContentKind::Ugc
        },
        source: Some(SourceKind::Space),
        unresolved: true,
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_content_and_keyword() {
        let v = |extra: Value| {
            let mut base = json!({"bvid": "BV1", "aid": 1, "title": "t", "pic": "p", "length": "01:02", "created": 5,
                "is_charging_arc": false, "is_lesson_video": 0, "is_union_video": 0});
            base.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            base
        };
        let data = json!({"list": {"vlist": [
            v(json!({})),
            v(json!({"is_charging_arc": true, "is_lesson_video": 1})),
            v(json!({"is_lesson_video": 1, "is_union_video": 1, "season_id": 9})),
            v(json!({"is_union_video": 1})),
        ]}, "page": {"count": 4}});
        let src = build(&data, "42", "UP", "k", 2);
        assert_eq!(src.title, "UP - Search: k");
        assert_eq!(
            src.metas[0],
            json!({"space_owner": "UP", "space_owner_id": 42})
        );
        assert_eq!(src.pagination.unwrap().total, Some(4));
        let items = src.root.items();
        assert_eq!(
            items.iter().map(|i| i.badge.as_str()).collect::<Vec<_>>(),
            ["", "充电专属", "课程", "合作"]
        );
        // 角标只显示一个，标记都保留
        assert_eq!(
            items.iter().map(|i| i.flags).collect::<Vec<_>>(),
            [
                ItemFlags::empty(),
                ItemFlags::CHARGING,
                ItemFlags::COOPERATION,
                ItemFlags::COOPERATION
            ]
        );
        assert_eq!(items[0].duration, 62);
        assert_eq!(items[1].content, ContentKind::Cheese);
        assert_eq!((items[2].ep_id, items[2].collection_id), (0, 9));
        assert_eq!(items[3].order, 4);
        // 搜索无结果：vlist 缺失
        let empty = build(&json!({"list": {}}), "42", "UP", "", 1);
        assert!(empty.root.children.is_empty());
        assert_eq!(empty.title, "UP");
        assert_eq!(empty.pagination.unwrap().total, None);
    }
}
