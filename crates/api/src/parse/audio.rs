//! 音频（P07～P09；2.x `parse/parser/audio.py`、`parse/episode/audio.py`）：单曲 `au` 与歌单 `am`。
//!
//! 树的结构：一个根分组（标题为歌单名，单曲为空），下面直接挂条目；条目只有音频内容类型，不标形态
//! （2.x `episode/audio.py:116-139` 只设 `AUDIO_BIT`）。

use bili23_domain::{
    AudioRef, ContentKind, CoreError, ErrorCode, LinkKind, NodeKind, ParsedGroup, ParsedItem,
    ParsedNode, ParsedSource, SourceKind, Uploader,
};
use serde_json::Value;

use super::Outcome;
use super::build::{Counter, arr, i, s, schema, source_title, titles, u};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 歌单每页的曲目数（2.x `parser/audio.py:74`）。
const MENU_PAGE_SIZE: u64 = 100;

/// 歌单最多翻的页数（防止接口给出异常的总数时无限翻页）。
const MENU_MAX_PAGES: u64 = 100;

/// 解析音频链接。
///
/// # Errors
///
/// 接口错误（曲目不存在等）、结构不符。
pub async fn parse(api: &ApiClient, target: &AudioRef) -> Result<Outcome, CoreError> {
    let src = match *target {
        AudioRef::Song(sid) => {
            let v = api
                .json(&ApiRequest::new(&endpoints::AUDIO_SONG).param("sid", sid.to_string()))
                .await?;
            let song = v
                .get("data")
                .filter(|d| d.is_object())
                .ok_or_else(|| schema("P07", "missing data"))?;
            build("", std::slice::from_ref(song), false)
        }
        AudioRef::Menu(sid) => {
            let songs = menu_songs(api, sid).await?;
            let v = api
                .json(&ApiRequest::new(&endpoints::AUDIO_MENU).param("sid", sid.to_string()))
                .await?;
            let menu = v
                .get("data")
                .filter(|d| d.is_object())
                .ok_or_else(|| schema("P08", "missing data"))?;
            build(&s(menu, "title"), &songs, true)
        }
    };
    Ok(Outcome::Source(Box::new(src)))
}

/// 歌单曲目。第 1 页与 2.x 完全相同（`pn=1, ps=100`，`parser/audio.py:70-84`）；
/// 3.x 有意差异：总数超过一页时继续取后续页（2.x 只取第一页，超出 100 首的曲目会丢失）。
async fn menu_songs(api: &ApiClient, sid: u64) -> Result<Vec<Value>, CoreError> {
    let mut songs = Vec::new();
    let mut pn = 1;
    loop {
        let v = api
            .json(
                &ApiRequest::new(&endpoints::AUDIO_MENU_SONGS)
                    .param("sid", sid.to_string())
                    .param("pn", pn.to_string())
                    .param("ps", MENU_PAGE_SIZE.to_string()),
            )
            .await
            .map_err(menu_gone)?;
        let data = v
            .get("data")
            .filter(|d| d.is_object())
            .ok_or_else(|| schema("P09", "missing data"))?;
        let page = arr(data, "data");
        songs.extend(page.iter().cloned());
        if !has_next_page(data, pn, page.len()) {
            return Ok(songs);
        }
        pn += 1;
    }
}

/// 曲目接口直接回 HTTP 404 时按"不存在或已下架"报错。
///
/// 2026-12-23 实测：网页端已经停用歌单，热门榜上的歌单也是这样，网页自己显示"音频不见了"。
fn menu_gone(e: CoreError) -> CoreError {
    if e.code == ErrorCode::NetHttpStatus && e.dev_message == "http 404" {
        return CoreError::new(ErrorCode::ResNotFound, "audio menu: http 404");
    }
    e
}

/// 是否还有下一页：优先看 `pageCount`，没有时按 `totalSize` 推算；本页为空或到达上限时停止。
fn has_next_page(data: &Value, pn: u64, got: usize) -> bool {
    if got == 0 || pn >= MENU_MAX_PAGES {
        return false;
    }
    let pages = match u(data, "pageCount") {
        0 => u(data, "totalSize").div_ceil(MENU_PAGE_SIZE),
        n => n,
    };
    pn < pages
}

/// 由曲目列表建树（2.x `AudioEpisodeParser.audio_menu_parser`，`episode/audio.py:23-57`）。
fn build(menu_title: &str, songs: &[Value], from_menu: bool) -> ParsedSource {
    let mut counter = Counter::default();
    let mut root = ParsedGroup::new(NodeKind::Root, menu_title);
    for song in songs {
        root.children.push(ParsedNode::Item(Box::new(item(
            song,
            menu_title,
            from_menu,
            &mut counter,
        ))));
    }
    let category = "AUDIO".to_owned();
    ParsedSource {
        link_kind: LinkKind::Audio,
        title: source_title(&root, &category),
        category,
        page: 1,
        pagination: None,
        target: None,
        redirects: Vec::new(),
        root,
        metas: Vec::new(),
    }
}

fn item(song: &Value, menu_title: &str, from_menu: bool, c: &mut Counter) -> ParsedItem {
    let sid = song.get("statistic").map_or(0, |st| u(st, "sid"));
    let author = s(song, "author");
    ParsedItem {
        order: c.bump(),
        title: s(song, "title"),
        sid,
        cover: s(song, "cover"),
        duration: u(song, "duration"),
        pubtime: i(song, "passtime"),
        // 歌单名属于"来源列表名称"而非结构上级，所以是 source_title；单曲为空串（2.x `episode/audio.py:43-47`）
        titles: titles(&[("source_title", menu_title)]),
        url: format!("{}{sid}", endpoints::AUDIO_PAGE),
        content: ContentKind::Audio,
        source: from_menu.then_some(SourceKind::AudioMenu),
        // 作者名为空时 2.x 不输出 uploader_info（`episode/tree.py:306`）；音频接口不给作者 uid，记为 0
        uploader: (!author.is_empty()).then_some(Uploader {
            name: author,
            uid: 0,
        }),
        ..ParsedItem::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::client::tests::Scripted;
    use crate::net::{CookieStore, Payload, ProxyMode, WireResponse};
    use serde_json::json;
    use std::sync::Arc;

    fn api(replies: &[Value]) -> (ApiClient, Arc<Scripted>) {
        let t = Scripted::new(
            replies
                .iter()
                .map(|v| Ok(WireResponse::ok(Payload::Json(v.clone()))))
                .collect(),
        );
        let api = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled);
        (api, t)
    }

    fn song(sid: u64) -> Value {
        json!({"title": format!("t{sid}"), "cover": "c", "duration": 3, "passtime": 9,
               "author": "a", "statistic": {"sid": sid}})
    }

    fn tree(out: Outcome) -> ParsedSource {
        match out {
            Outcome::Source(s) => *s,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn menu_fetches_all_pages() {
        let page = |pn: u64, n: u64| {
            let songs: Vec<Value> = (0..n).map(|i| song(pn * 1000 + i)).collect();
            json!({"code": 0, "data": {"curPage": pn, "pageCount": 2, "totalSize": 101, "data": songs}})
        };
        let (api, t) = api(&[
            page(1, 100),
            page(2, 1),
            json!({"code": 0, "data": {"title": "M"}}),
        ]);
        let src = tree(parse(&api, &AudioRef::Menu(7)).await.unwrap());
        assert_eq!(src.title, "M");
        assert_eq!(src.root.items().len(), 101);
        assert_eq!(src.root.items()[100].order, 101);
        let seen = t.seen.lock().unwrap();
        let pn: Vec<&str> = seen
            .iter()
            .filter(|r| r.endpoint == "P09")
            .filter_map(|r| {
                r.query
                    .iter()
                    .find(|(k, _)| k == "pn")
                    .map(|(_, v)| v.as_str())
            })
            .collect();
        assert_eq!(pn, ["1", "2"]);
    }

    #[tokio::test]
    async fn song_and_schema_errors() {
        let (a, _) = api(&[json!({"code": 0, "data": song(5)})]);
        let src = tree(parse(&a, &AudioRef::Song(5)).await.unwrap());
        assert_eq!(src.title, "t5");
        assert_eq!(src.category, "AUDIO");
        let (a, _) = api(&[json!({"code": 0, "data": null})]);
        assert!(parse(&a, &AudioRef::Song(5)).await.is_err());
        let (a, _) = api(&[json!({"code": 0})]);
        assert!(parse(&a, &AudioRef::Menu(5)).await.is_err());
        let (a, _) = api(&[json!({"code": 0, "data": {"data": []}}), json!({"code": 0})]);
        assert!(parse(&a, &AudioRef::Menu(5)).await.is_err());
    }

    #[tokio::test]
    async fn retired_menu_is_not_found() {
        let mut gone = WireResponse::ok(Payload::Text("<!DOCTYPE HTML>".to_owned()));
        gone.status = 404;
        let api = ApiClient::new(
            Scripted::new(vec![Ok(gone)]),
            Arc::new(CookieStore::new()),
            ProxyMode::Disabled,
        );
        let e = parse(&api, &AudioRef::Menu(5)).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::ResNotFound);
    }

    #[test]
    fn next_page_rules() {
        assert!(!has_next_page(&json!({"pageCount": 1}), 1, 34));
        assert!(has_next_page(&json!({"pageCount": 3}), 2, 100));
        assert!(!has_next_page(&json!({"pageCount": 3}), 3, 100));
        assert!(has_next_page(&json!({"totalSize": 150}), 1, 100));
        assert!(!has_next_page(&json!({"totalSize": 100}), 1, 100));
        assert!(!has_next_page(&json!({"pageCount": 5}), 1, 0));
        assert!(!has_next_page(
            &json!({"pageCount": 500}),
            MENU_MAX_PAGES,
            100
        ));
    }

    #[test]
    fn build_tree() {
        let song = |sid: u64, author: &str| {
            json!({"title": format!("t{sid}"), "cover": "c", "duration": 3, "passtime": 9,
                   "author": author, "statistic": {"sid": sid}})
        };
        let src = build("M", &[song(1, "a"), song(2, "")], true);
        assert_eq!(src.title, "M");
        let items = src.root.items();
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].order, items[1].order), (1, 2));
        assert_eq!(items[0].url, "https://www.bilibili.com/audio/au1");
        assert_eq!(items[0].titles["source_title"], "M");
        assert_eq!(items[0].source, Some(SourceKind::AudioMenu));
        assert_eq!(
            items[0].uploader.as_ref().map(|u| u.name.as_str()),
            Some("a")
        );
        assert!(items[1].uploader.is_none());
        let single = build("", &[song(5, "x")], false);
        assert_eq!(single.title, "t5");
        assert_eq!(single.root.items()[0].source, None);
    }
}
