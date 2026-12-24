//! 合集 / 系列列表（P17、P18、P19，播放页另用 P01；2.x `parse/parser/list.py`、`parse/episode/list.py`）。
//!
//! 三种链接（2.x `list.py:51-73`）：
//!
//! - `space.bilibili.com/{mid}/lists/{id}?type=season`：合集，P18；
//! - `space.bilibili.com/{mid}/lists/{id}?type=series`：系列，P19 + P17（系列接口不含 meta）；
//! - 播放页 `www.bilibili.com/list/{mid}?sid=…&oid=…&bvid=…`：先查链接里的稿件（P01）判断它所属的合集，
//!   判断不了再用 P17 探测 sid 是不是系列（2.x `list.py:81-141`）。

use bili23_domain::{
    ContentKind, CoreError, LinkKind, ListRef, ParsedItem, ParsedSource, SourceKind,
};
use serde_json::{Value, json};

use super::build::{Counter, arr, episode_duration, i, invalid_link, s, schema, u};
use super::flat::{self, Flat, truthy};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 每页条数（2.x `list.py:13`）。
pub const PAGE_SIZE: u32 = 30;

const CATEGORY: &str = "COLLECTION_LIST";

/// 解析合集 / 系列列表链接。
///
/// 播放页链接指向列表中的某个稿件时，2.x 把它的 bvid 作为定位目标（`list.py:120-122`、`episode/list.py:26-31`），
/// 3.x 给出 `TargetKey::Bvid`，由 app 在已加载的页中定位，找不到时继续加载后续页（W7-3）。
///
/// # Errors
///
/// 路径中没有 mid、链接中没有列表信息（`ARG_INVALID_URL`，2.x 的"无效的链接"）、接口错误、结构不符。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    mid: Option<u64>,
    list: &ListRef,
    opts: &ParseOptions,
) -> Result<Outcome, CoreError> {
    // 2.x 先取路径中的 mid，取不到就报错（`list.py:15-20,55`），播放页也不例外
    let mid = mid.ok_or_else(|| invalid_link(url, "missing mid in path"))?;
    let page = flat::page(opts);
    let data = match list {
        ListRef::Season { id } => season_archives(api, mid, *id, page).await?,
        ListRef::Series { id } => series_archives(api, mid, *id, page, None).await?,
        ListRef::PlayPage { sid, oid, bvid } => {
            play_page(api, url, mid, *sid, *oid, bvid.as_deref(), page).await?
        }
        ListRef::Unspecified => return Err(invalid_link(url, "no season or series in link")),
    };
    let mut src = build(&data, page)?;
    if let ListRef::PlayPage { bvid, oid, .. } = list {
        src.target = bvid
            .clone()
            .or_else(|| oid.and_then(crate::bvid::aid_to_bvid))
            .map(bili23_domain::TargetKey::Bvid);
    }
    Ok(Outcome::Source(Box::new(src)))
}

/// 播放页（2.x `list.py:81-122`）：链接带稿件时先查它所属的合集，与 sid 一致（或没给 sid）就按合集解析；
/// 否则按 sid 探测；两者都没有则链接无效。
async fn play_page(
    api: &ApiClient,
    url: &str,
    mid: u64,
    sid: Option<u64>,
    oid: Option<u64>,
    bvid: Option<&str>,
    page: u32,
) -> Result<Value, CoreError> {
    // 2.x `list.py:143-166`：bvid 优先，其次 oid（即 aid）；都没有时不发请求
    let req = match (bvid, oid) {
        (Some(b), _) => Some(ApiRequest::new(&endpoints::VIEW).param("bvid", b)),
        (None, Some(a)) => Some(ApiRequest::new(&endpoints::VIEW).param("aid", a.to_string())),
        (None, None) => None,
    };
    let video = match req {
        Some(r) => Some(
            api.json(&r)
                .await?
                .get("data")
                .cloned()
                .ok_or_else(|| schema("P01", "missing data"))?,
        ),
        None => None,
    };
    let season = video
        .as_ref()
        .and_then(|v| v.get("ugc_season"))
        .filter(|s| truthy(Some(s)));
    if let Some(season) = season.filter(|s| sid.is_none_or(|sid| u(s, "id") == sid)) {
        // mid 与 season_id 一律用接口给的（2.x `list.py:106-110`）
        return season_archives(api, u(season, "mid"), u(season, "id"), page).await;
    }
    let Some(sid) = sid else {
        return Err(invalid_link(url, "no season or series in link"));
    };
    // sid 是合集还是系列：系列接口对非系列的 id 返回非 0 的 code（2.x `list.py:124-141,168-187`）
    let probe = api
        .json(
            &ApiRequest::new(&endpoints::SERIES_META)
                .param("series_id", sid.to_string())
                .param("web_location", "333.1387")
                .no_code_check(),
        )
        .await?;
    if probe.get("code").and_then(Value::as_i64) == Some(0) {
        let meta = probe
            .pointer("/data/meta")
            .cloned()
            .ok_or_else(|| schema("P17", "missing data.meta"))?;
        series_archives(api, mid, sid, page, Some(meta)).await
    } else {
        season_archives(api, mid, sid, page).await
    }
}

/// 合集稿件列表（P18，2.x `list.py:189-208`）。返回接口的 `data`（自带 `meta`）。
async fn season_archives(
    api: &ApiClient,
    mid: u64,
    season_id: u64,
    page: u32,
) -> Result<Value, CoreError> {
    let req = ApiRequest::new(&endpoints::SEASON_ARCHIVES)
        .param("mid", mid.to_string())
        .param("season_id", season_id.to_string())
        .param("sort_reverse", "false")
        .param("page_size", i64::from(PAGE_SIZE))
        .param("page_num", i64::from(page))
        .param("web_location", "333.1387");
    data_of(api.json(&req).await?, "P18")
}

/// 系列稿件列表（P19，2.x `list.py:210-231`），再补上系列的 meta（P17，2.x `list.py:233-251`；探测时已取得的直接复用）。
async fn series_archives(
    api: &ApiClient,
    mid: u64,
    series_id: u64,
    page: u32,
    meta: Option<Value>,
) -> Result<Value, CoreError> {
    let req = ApiRequest::new(&endpoints::SERIES_ARCHIVES)
        .param("mid", mid.to_string())
        .param("current_mid", 0)
        .param("series_id", series_id.to_string())
        .param("only_normal", "true")
        .param("sort", "desc")
        .param("ps", i64::from(PAGE_SIZE))
        .param("pn", i64::from(page))
        .param("web_location", "333.1387");
    let mut data = data_of(api.json(&req).await?, "P19")?;
    let meta = if let Some(m) = meta {
        m
    } else {
        let v = api
            .json(
                &ApiRequest::new(&endpoints::SERIES_META)
                    .param("series_id", series_id.to_string())
                    .param("web_location", "333.1387"),
            )
            .await?;
        v.pointer("/data/meta")
            .cloned()
            .ok_or_else(|| schema("P17", "missing data.meta"))?
    };
    if let Value::Object(m) = &mut data {
        m.insert("meta".to_owned(), meta);
    }
    Ok(data)
}

fn data_of(mut v: Value, endpoint: &str) -> Result<Value, CoreError> {
    v.get_mut("data")
        .filter(|d| d.is_object())
        .map(Value::take)
        .ok_or_else(|| schema(endpoint, "missing data"))
}

/// 由合集 / 系列的 `data`（含 `meta`）建树（2.x `ListEpisodeParser`）。
///
/// # Errors
///
/// `meta` 中既没有 `title` 也没有 `name` 时返回 `PARSE_SCHEMA_CHANGED`。
pub fn build(data: &Value, page: u32) -> Result<ParsedSource, CoreError> {
    let meta = data
        .get("meta")
        .ok_or_else(|| schema("P18", "missing data.meta"))?;
    // 合集的 meta 有 title，系列的只有 name（2.x `episode/list.py:10-15`：看的是键是否存在）
    let title = if meta.get("title").is_some() {
        s(meta, "title")
    } else if meta.get("name").is_some() {
        s(meta, "name")
    } else {
        return Err(schema("P17", "meta has neither title nor name"));
    };
    let mut c = Counter::default();
    // 系列没有 season_id：它和合集不是一回事，编号也各自独立，不按合集归组
    let collection_id = u(meta, "season_id");
    let items = arr(data, "archives")
        .iter()
        .map(|v| ParsedItem {
            collection_id,
            ..item(v, &mut c)
        })
        .collect();
    let mut snapshot = json!({"collection_title": title});
    if collection_id > 0 {
        snapshot["collection"] = super::video::collection_meta(
            collection_id,
            &s(meta, "cover"),
            &s(meta, "description"),
        );
    }
    let total = data.get("page").map(|p| u(p, "total"));
    Ok(Flat {
        link_kind: LinkKind::List,
        category: CATEGORY,
        meta: snapshot,
        node_title: title,
        items,
        page,
        pagination: flat::pagination(page, PAGE_SIZE, total),
    }
    .into_source())
}

/// 一条稿件（2.x `episode/list.py:33-50`）。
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
        pubtime: i(v, "pubdate"),
        content: ContentKind::Ugc,
        source: Some(SourceKind::CollectionList),
        in_collection: true,
        unresolved: true,
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::net::client::tests::{FakeHooks, Scripted};
    use crate::net::{CookieStore, Payload, ProxyMode, WireResponse};

    fn api(replies: Vec<Value>) -> (ApiClient, Arc<Scripted>) {
        let t = Scripted::new(
            replies
                .into_iter()
                .map(|v| Ok(WireResponse::ok(Payload::Json(v))))
                .collect(),
        );
        let api = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled);
        api.set_hooks(Arc::new(FakeHooks::default()));
        (api, t)
    }

    fn archives(meta: &Value) -> Value {
        json!({"code": 0, "data": {"meta": meta, "page": {"total": 1}, "archives": [
            {"aid": 1, "bvid": "BV1", "pic": "p", "duration": 2, "pubdate": 3, "title": "t"}
        ]}})
    }

    fn paths(t: &Scripted) -> Vec<String> {
        t.seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.url.rsplit('/').next().unwrap_or_default().to_owned())
            .collect()
    }

    fn query(t: &Scripted, idx: usize, key: &str) -> Option<String> {
        t.seen.lock().unwrap()[idx]
            .query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }

    fn play(sid: Option<u64>, oid: Option<u64>, bvid: Option<&str>) -> ListRef {
        ListRef::PlayPage {
            sid,
            oid,
            bvid: bvid.map(str::to_owned),
        }
    }

    async fn run(
        api: &ApiClient,
        mid: Option<u64>,
        list: &ListRef,
    ) -> Result<ParsedSource, CoreError> {
        match parse(api, "u", mid, list, &ParseOptions::default()).await? {
            Outcome::Source(s) => Ok(*s),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn titles_and_items() {
        let src = build(&archives(&json!({"title": "合集", "name": "n"}))["data"], 1).unwrap();
        assert_eq!(src.title, "合集");
        assert_eq!(src.metas[0], json!({"collection_title": "合集"}));
        let it = src.root.items();
        assert!(it[0].in_collection && it[0].unresolved);
        assert_eq!(src.pagination.unwrap().total, Some(1));
        let series = build(&archives(&json!({"name": "系列"}))["data"], 1).unwrap();
        assert_eq!(series.title, "系列");
        assert!(build(&archives(&json!({}))["data"], 1).is_err());
        assert!(build(&json!({}), 1).is_err());
    }

    #[tokio::test]
    async fn invalid_links_send_nothing() {
        let (a, t) = api(vec![]);
        assert!(run(&a, None, &ListRef::Season { id: 1 }).await.is_err());
        assert!(run(&a, Some(1), &ListRef::Unspecified).await.is_err());
        assert!(run(&a, Some(1), &play(None, None, None)).await.is_err());
        assert_eq!(t.count(), 0);
    }

    #[tokio::test]
    async fn play_page_uses_video_season() {
        // 稿件属于合集 7（mid 9），链接没给 sid：按合集解析，mid 与 season_id 取接口的
        let (a, t) = api(vec![
            json!({"code": 0, "data": {"bvid": "BV1", "ugc_season": {"id": 7, "mid": 9}}}),
            archives(&json!({"title": "C"})),
        ]);
        let src = run(&a, Some(1), &play(None, Some(5), None)).await.unwrap();
        assert_eq!(src.title, "C");
        assert_eq!(paths(&t), ["view", "seasons_archives_list"]);
        assert_eq!(query(&t, 0, "aid").as_deref(), Some("5"));
        assert_eq!(query(&t, 1, "mid").as_deref(), Some("9"));
        assert_eq!(query(&t, 1, "season_id").as_deref(), Some("7"));
    }

    #[tokio::test]
    async fn play_page_probes_series() {
        // 稿件所属合集与 sid 不一致：探测 sid，命中系列时复用探针的 meta
        let (a, t) = api(vec![
            json!({"code": 0, "data": {"bvid": "BV1", "ugc_season": {"id": 7, "mid": 9}}}),
            json!({"code": 0, "data": {"meta": {"name": "S"}}}),
            archives(&Value::Null),
        ]);
        let src = run(&a, Some(1), &play(Some(8), None, Some("BV1")))
            .await
            .unwrap();
        assert_eq!(src.title, "S");
        assert_eq!(paths(&t), ["view", "series", "archives"]);
        assert_eq!(query(&t, 0, "bvid").as_deref(), Some("BV1"));
        assert_eq!(query(&t, 2, "mid").as_deref(), Some("1"));
        assert_eq!(query(&t, 2, "series_id").as_deref(), Some("8"));
    }

    #[tokio::test]
    async fn play_page_falls_back_to_season() {
        // 没有稿件，系列探针不命中：按合集解析 sid
        let (a, t) = api(vec![
            json!({"code": 147_002, "message": "视频列表已失效"}),
            archives(&json!({"title": "C"})),
        ]);
        let src = run(&a, Some(1), &play(Some(8), None, None)).await.unwrap();
        assert_eq!(src.title, "C");
        assert_eq!(paths(&t), ["series", "seasons_archives_list"]);
        assert_eq!(query(&t, 1, "season_id").as_deref(), Some("8"));
    }

    #[tokio::test]
    async fn series_fetches_meta() {
        let (a, t) = api(vec![
            archives(&Value::Null),
            json!({"code": 0, "data": {"meta": {"name": "S"}}}),
        ]);
        let src = run(&a, Some(1), &ListRef::Series { id: 3 }).await.unwrap();
        assert_eq!(src.title, "S");
        assert_eq!(paths(&t), ["archives", "series"]);
        assert_eq!(query(&t, 0, "only_normal").as_deref(), Some("true"));
    }
}
