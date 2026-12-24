//! 投稿（P01；2.x `parse/parser/video.py`、`parse/episode/video.py`）：单P、分P、合集；互动视频与跳转。

use bili23_domain::{
    ContentKind, CoreError, ItemFlags, LinkKind, NodeKind, ParsedGroup, ParsedItem, ParsedNode,
    ParsedSource, Shape, TargetKey, VideoRef,
};
use serde_json::{Value, json};

use super::build::{Counter, arr, b, episode_duration, i, s, schema, source_title, titles, u};
use super::{Outcome, ParseOptions};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 合集稿件 `attribute` 中各位对应的角标（2.x `util/common/data/badge.py`）。
const BADGE_BITS: [(u32, &str, ItemFlags); 1] = [(3, "充电专属", ItemFlags::CHARGING)];

/// 互动视频：需要用户确认后再增量探查（草案 01 §8），不直接给出树。
#[derive(Debug, Clone, PartialEq)]
pub struct Interactive {
    /// aid
    pub aid: u64,
    /// bvid
    pub bvid: String,
    /// 起始节点的 cid
    pub cid: u64,
    /// 标题
    pub title: String,
    /// 封面
    pub cover: String,
    /// 发布时间
    pub pubtime: i64,
    /// 角标（充电专属）
    pub badge: String,
    /// 标记（充电专属）
    pub flags: ItemFlags,
    /// 稿件级元数据快照（与普通投稿相同的字段）
    pub meta: Value,
}

/// 链接中的 `p=` 页码（2.x 的正则 `p=(\d+)`）。
fn page_number(url: &str) -> Option<u64> {
    let pos = url.find("p=")?;
    let digits: String = url[pos + 2..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// 解析投稿链接。
///
/// # Errors
///
/// 接口错误（稿件不存在等）、结构不符。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    video: &VideoRef,
    opts: &ParseOptions,
) -> Result<Outcome, CoreError> {
    let bvid = match video {
        // 能在本地判断的先在本地判断：格式不对的 BV 号（不是 `BV1` 加 9 个编码字符）不发请求，
        // 否则接口只回 `-400 请求错误`，看不出是编号写错了（B10）
        VideoRef::Bvid(b) if crate::bvid::bvid_to_aid(b).is_none() => {
            return Err(super::build::invalid_link(url, "malformed bvid")
                .with("reason", "bad_bvid")
                .with("bvid", b.as_str()));
        }
        VideoRef::Bvid(b) => b.clone(),
        VideoRef::Aid(a) => crate::bvid::aid_to_bvid(*a)
            .ok_or_else(|| super::build::invalid_link(url, "aid out of range"))?,
    };
    let v = api
        .json(&ApiRequest::new(&endpoints::VIEW).param("bvid", bvid.as_str()))
        .await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P01", "missing data"))?;
    if let Some(to) = data.get("redirect_url").and_then(Value::as_str) {
        return Ok(Outcome::Redirect(to.to_owned()));
    }
    if data["rights"]["is_stein_gate"].as_i64() == Some(1) {
        return Ok(Outcome::Interactive(Interactive {
            aid: u(data, "aid"),
            bvid: s(data, "bvid"),
            cid: u(data, "cid"),
            title: s(data, "title"),
            cover: s(data, "pic"),
            pubtime: i(data, "pubdate"),
            badge: upower_badge(data),
            flags: upower_flags(data),
            meta: video_meta(data)?,
        }));
    }
    Ok(Outcome::Source(Box::new(build(
        data,
        page_number(url),
        opts.target_bvid.as_deref(),
    )?)))
}

/// 由 P01 的 `data` 建树（2.x `VideoEpisodeParser.parse`）。`target_bvid`：批量模式只保留该稿件（`TargetOnly`，#497 后半）。
///
/// # Errors
///
/// 缺少 `owner` 等必要字段时返回 `PARSE_SCHEMA_CHANGED`。
pub fn build(
    data: &Value,
    page: Option<u64>,
    target_bvid: Option<&str>,
) -> Result<ParsedSource, CoreError> {
    let mut meta = video_meta(data)?;
    // 3.x 新增：合集自己的封面与简介，供媒体库按作品显示（与 2.x 的比对去掉这个键）
    if let Some(season) = data.get("ugc_season").filter(|v| v.is_object()) {
        meta["collection"] =
            collection_meta(u(season, "id"), &s(season, "cover"), &s(season, "intro"));
    }
    let mut counter = Counter::default();
    let root = match data.get("ugc_season") {
        Some(season) if !season.is_null() => ugc_season(season, &mut counter, target_bvid),
        _ if arr(data, "pages").len() > 1 => pages(data, &mut counter),
        _ => single(data, &mut counter),
    };
    // 目标：链接中有 p= 时取对应分P的 cid，否则取稿件的 cid（2.x `get_cid`）
    let cid = page
        .and_then(|p| {
            arr(data, "pages")
                .iter()
                .find(|pg| u(pg, "page") == p)
                .map(|pg| u(pg, "cid"))
        })
        .unwrap_or_else(|| u(data, "cid"));
    let category = "USER_UPLOADS".to_owned();
    let mut root = root;
    set_meta(&mut root, 0);
    Ok(ParsedSource {
        link_kind: LinkKind::Video,
        title: source_title(&root, &category),
        category,
        page: 1,
        pagination: None,
        target: Some(TargetKey::Cid(cid)),
        redirects: Vec::new(),
        root,
        metas: vec![meta],
    })
}

/// 稿件级元数据快照（2.x `episode/base.py:88-104`）。
///
/// # Errors
///
/// 缺少 `owner` 时返回 `PARSE_SCHEMA_CHANGED`。
pub fn video_meta(data: &Value) -> Result<Value, CoreError> {
    let owner = data
        .get("owner")
        .ok_or_else(|| schema("P01", "missing owner"))?;
    Ok(json!({
        "description": s(data, "desc"),
        "tid": u(data, "tid"),
        "tid_v2": u(data, "tid_v2"),
        "uploader": s(owner, "name"),
        "uploader_uid": u(owner, "mid"),
        "uploader_face": s(owner, "face"),
    }))
}

/// 合集自己的元数据（放在稿件级元数据的 `collection` 键下）。
pub(crate) fn collection_meta(id: u64, cover: &str, description: &str) -> Value {
    json!({"id": id, "cover": cover, "description": description})
}

/// 所有条目都引用同一份稿件级元数据（2.x 同一次解析共用一个 `episode_id`）。
fn set_meta(g: &mut ParsedGroup, idx: usize) {
    for c in &mut g.children {
        match c {
            ParsedNode::Group(g) => set_meta(g, idx),
            ParsedNode::Item(it) => it.meta = Some(idx),
        }
    }
}

pub(crate) fn upower_badge(data: &Value) -> String {
    if b(data, "is_upower_exclusive") {
        "充电专属".to_owned()
    } else {
        String::new()
    }
}

fn upower_flags(data: &Value) -> ItemFlags {
    if b(data, "is_upower_exclusive") {
        ItemFlags::CHARGING
    } else {
        ItemFlags::empty()
    }
}

pub(crate) fn video_url(bvid: &str, page: Option<u64>) -> String {
    match page {
        Some(p) => format!("{}{bvid}?p={p}", endpoints::VIDEO_PAGE),
        None => format!("{}{bvid}", endpoints::VIDEO_PAGE),
    }
}

fn single(data: &Value, c: &mut Counter) -> ParsedGroup {
    let mut root = ParsedGroup::new(NodeKind::Root, "");
    let bvid = s(data, "bvid");
    root.children.push(ParsedNode::Item(Box::new(ParsedItem {
        order: c.bump(),
        title: s(data, "title"),
        aid: u(data, "aid"),
        cid: u(data, "cid"),
        cover: s(data, "pic"),
        duration: episode_duration(data),
        pubtime: i(data, "pubdate"),
        badge: upower_badge(data),
        flags: upower_flags(data),
        url: video_url(&bvid, None),
        bvid,
        content: ContentKind::Ugc,
        shape: Some(Shape::Single),
        ..ParsedItem::default()
    })));
    root
}

fn pages(data: &Value, c: &mut Counter) -> ParsedGroup {
    let parent = s(data, "title");
    let mut root = ParsedGroup::new(NodeKind::MultiPart, parent.clone());
    let bvid = s(data, "bvid");
    for p in arr(data, "pages") {
        root.children.push(ParsedNode::Item(Box::new(ParsedItem {
            order: c.bump(),
            title: s(p, "part"),
            aid: u(data, "aid"),
            bvid: bvid.clone(),
            cid: u(p, "cid"),
            cover: s(data, "pic"),
            duration: episode_duration(p),
            pubtime: i(p, "ctime"),
            part_number: u(p, "page"),
            badge: upower_badge(data),
            flags: upower_flags(data),
            titles: titles(&[("parent_title", &parent)]),
            url: video_url(&bvid, Some(u(p, "page"))),
            content: ContentKind::Ugc,
            shape: Some(Shape::Part),
            ..ParsedItem::default()
        })));
    }
    root
}

fn episode_badge(ep: &Value) -> String {
    let attr = u(ep, "attribute");
    BADGE_BITS
        .iter()
        .find(|(bit, ..)| attr & (1 << bit) != 0)
        .map(|(_, t, _)| (*t).to_owned())
        .unwrap_or_default()
}

fn episode_flags(ep: &Value) -> ItemFlags {
    let attr = u(ep, "attribute");
    BADGE_BITS
        .iter()
        .filter(|(bit, ..)| attr & (1 << bit) != 0)
        .map(|(.., f)| *f)
        .collect()
}

fn ugc_season(season: &Value, c: &mut Counter, target_bvid: Option<&str>) -> ParsedGroup {
    let collection = s(season, "title");
    let collection_id = u(season, "id");
    let mut root = ParsedGroup::new(NodeKind::Collection, collection.clone());
    let sections = arr(season, "sections");
    let multi = sections.len() > 1;
    for sec in sections {
        let sec_title = s(sec, "title");
        let shown_section = if multi { sec_title.as_str() } else { "" };
        let mut sec_node = ParsedGroup::new(NodeKind::Section, sec_title.clone());
        for ep in arr(sec, "episodes") {
            if target_bvid.is_some_and(|t| s(ep, "bvid") != t) {
                continue;
            }
            let bvid = s(ep, "bvid");
            let arc = ep.get("arc").cloned().unwrap_or(Value::Null);
            let node = if arr(ep, "pages").len() > 1 {
                let parent = s(ep, "title");
                let mut part_node = ParsedGroup::new(NodeKind::MultiPart, parent.clone());
                for p in arr(ep, "pages") {
                    part_node
                        .children
                        .push(ParsedNode::Item(Box::new(ParsedItem {
                            order: c.bump(),
                            title: s(p, "part"),
                            aid: u(ep, "aid"),
                            bvid: bvid.clone(),
                            cid: u(p, "cid"),
                            cover: s(&arc, "pic"),
                            duration: episode_duration(p),
                            pubtime: i(&arc, "pubdate"),
                            part_number: u(p, "page"),
                            badge: episode_badge(ep),
                            flags: episode_flags(ep),
                            titles: titles(&[
                                ("collection_title", &collection),
                                ("section_title", shown_section),
                                ("parent_title", &parent),
                            ]),
                            url: video_url(&bvid, Some(u(p, "page"))),
                            content: ContentKind::Ugc,
                            in_collection: true,
                            collection_id,
                            ..ParsedItem::default()
                        })));
                }
                ParsedNode::Group(part_node)
            } else {
                ParsedNode::Item(Box::new(ParsedItem {
                    order: c.bump(),
                    title: s(ep, "title"),
                    aid: u(ep, "aid"),
                    cid: u(ep, "cid"),
                    cover: s(&arc, "pic"),
                    duration: episode_duration(ep),
                    pubtime: i(&arc, "pubdate"),
                    badge: episode_badge(ep),
                    flags: episode_flags(ep),
                    titles: titles(&[
                        ("collection_title", &collection),
                        ("section_title", shown_section),
                    ]),
                    url: video_url(&bvid, None),
                    bvid,
                    content: ContentKind::Ugc,
                    in_collection: true,
                    collection_id,
                    ..ParsedItem::default()
                }))
            };
            if multi {
                sec_node.children.push(node);
            } else {
                // 只有一个章节时省去章节层（2.x `episode/video.py:190-195`）
                root.children.push(node);
            }
        }
        // 3.x：按目标过滤后空的章节不保留（草案 01 §8；2.x 会残留空分组）
        if multi && !(target_bvid.is_some() && sec_node.children.is_empty()) {
            root.children.push(ParsedNode::Group(sec_node));
        }
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_number_regex() {
        assert_eq!(
            page_number("https://www.bilibili.com/video/BV1?p=3&t=1"),
            Some(3)
        );
        assert_eq!(page_number("https://www.bilibili.com/video/BV1"), None);
        assert_eq!(page_number("https://x/?p=x"), None);
    }

    #[test]
    fn target_only_drops_empty_sections() {
        let ep = |bvid: &str| json!({"bvid": bvid, "aid": 1, "cid": 2, "title": bvid, "pages": [{"cid": 2, "page": 1}], "arc": {"pic": "c", "pubdate": 3, "duration": 4}, "attribute": 8});
        let data = json!({"owner": {"name": "u", "mid": 1, "face": ""}, "cid": 2, "ugc_season": {"title": "C", "sections": [
            {"title": "S1", "episodes": [ep("BVa"), ep("BVb")]},
            {"title": "S2", "episodes": [ep("BVc")]}
        ]}});
        let all = build(&data, None, None).unwrap();
        assert_eq!(all.root.items().len(), 3);
        assert_eq!(all.root.items()[0].badge, "充电专属");
        assert_eq!(all.root.items()[0].flags, ItemFlags::CHARGING);
        let only = build(&data, None, Some("BVb")).unwrap();
        assert_eq!(only.root.children.len(), 1);
        assert_eq!(only.root.items().len(), 1);
        assert_eq!(only.root.items()[0].order, 1);
        assert!(build(&json!({}), None, None).is_err());
    }

    /// 格式不对的 BV 号在本地报错，不发请求（B10）。
    #[tokio::test]
    async fn malformed_bvid_fails_locally() {
        use crate::net::client::tests::Scripted;
        use crate::net::{CookieStore, ProxyMode};
        use bili23_domain::ErrorCode;
        let t = Scripted::new(Vec::new());
        let api = ApiClient::new(
            t.clone(),
            std::sync::Arc::new(CookieStore::new()),
            ProxyMode::Disabled,
        );
        let opts = ParseOptions::default();
        for bad in ["BV1xxINVALIDxx", "BV1GJ411x7h", "BV1GJ411x7h0"] {
            let e = parse(&api, "u", &VideoRef::Bvid(bad.into()), &opts)
                .await
                .unwrap_err();
            assert_eq!(e.code, ErrorCode::ArgInvalidUrl, "{bad}");
            assert_eq!(e.context["reason"], "bad_bvid");
            assert_eq!(e.context["bvid"], bad);
        }
        assert_eq!(t.count(), 0);
    }
}
