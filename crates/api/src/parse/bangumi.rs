//! 番剧 / 影视（P03、P04；2.x `parse/parser/bangumi.py`、`parse/episode/bangumi.py`）。
//!
//! 链接三种形式：`ep` / `ss` 直接请求 P04；`md` 先用 P03 换成 `season_id`（2.x `parser/bangumi.py:24-35`）。
//! 树：季（根）→ 章节（"正片" + 接口的 `section`）→ 剧集，序号在来源内全局连续。

use std::collections::HashMap;
use std::time::Duration;

use bili23_domain::{
    BangumiRef, ContentKind, CoreError, ItemFlags, LinkKind, NodeKind, ParsedGroup, ParsedItem,
    ParsedNode, ParsedSource, TargetKey,
};
use serde_json::{Map, Value, json};

use super::Outcome;
use super::build::{
    Counter, arr, category_label, episode_duration, i, raw_or, s, schema, source_title, titles,
    truthy, u,
};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 预告的角标：接口没有别的字段标出预告（2.x `episode/bangumi.py:103-111`）。
const PREVIEW_BADGE: &str = "预告";

/// 季信息里没有可用的剧集时，隔多久再请求一次。
const EMPTY_RETRY_DELAY: Duration = Duration::from_millis(800);

/// 季信息 `type` → 类别键（2.x `util/common/data/bangumi_type.py`）。未知的类型为空串（2.x 为 `None`）。
pub fn category_of(season_type: u64) -> &'static str {
    match season_type {
        1 => "ANIME",
        2 => "MOVIE",
        3 => "DOCUMENTARY",
        4 => "CHN_ANIME",
        5 => "TV",
        7 => "VARIETY",
        _ => "",
    }
}

/// 解析番剧链接。
///
/// # Errors
///
/// 接口错误（季不存在、风控等）、结构不符（缺少 `result`）。
pub async fn parse(api: &ApiClient, target: &BangumiRef) -> Result<Outcome, CoreError> {
    // 2.x `parser/bangumi.py:37-51`：ep / ss 直接作为 P04 的参数，md 先换成 season_id
    let (key, id, current) = match *target {
        BangumiRef::Episode(ep) => ("ep_id", ep, Some(ep)),
        BangumiRef::Season(ss) => ("season_id", ss, None),
        BangumiRef::Media(md) => ("season_id", media_to_season(api, md).await?, None),
    };
    let req = ApiRequest::new(&endpoints::PGC_SEASON).param(key, id.to_string());
    let v = api.json(&req).await?;
    let result = season_result(&v).ok_or_else(|| schema("P04", "missing result"))?;
    let src = build(result, current);
    if !src.root.items().is_empty() {
        return Ok(Outcome::Source(Box::new(src)));
    }
    // 接口偶尔返回成功、却没有可用的剧集（2026-12-23 实测同一季十几次里出现一次），隔一会儿再要一次；
    // 仍然是空的就照实返回：确实有还没上架剧集的季
    log_empty(id, result);
    tokio::time::sleep(EMPTY_RETRY_DELAY).await;
    let again = match api.json(&req).await {
        Ok(v) => season_result(&v).map(|r| build(r, current)),
        // 第一次的结果仍然有效，不因为重试失败而报错
        Err(e) => {
            tracing::warn!(season = id, error = %e, "retry of empty season failed");
            None
        }
    };
    Ok(Outcome::Source(Box::new(
        again.filter(|s| !s.root.items().is_empty()).unwrap_or(src),
    )))
}

fn season_result(v: &Value) -> Option<&Value> {
    v.get("result").filter(|r| r.is_object())
}

/// 记下空响应的形状（只有数量，没有内容），用来分清是没有给剧集，还是剧集缺字段被整章剔除。
fn log_empty(id: u64, result: &Value) {
    let eps = arr(result, "episodes");
    let lacks = |k: &str| eps.iter().filter(|e| e.get(k).is_none()).count();
    tracing::warn!(
        id,
        episodes = eps.len(),
        without_bvid = lacks("bvid"),
        without_cid = lacks("cid"),
        sections = arr(result, "section").len(),
        "season has no usable episodes, retrying once"
    );
}

/// md 号换 `season_id`（P03；2.x `parser/bangumi.py:24-35`）。
async fn media_to_season(api: &ApiClient, media_id: u64) -> Result<u64, CoreError> {
    let v = api
        .json(&ApiRequest::new(&endpoints::PGC_REVIEW_USER).param("media_id", media_id.to_string()))
        .await?;
    v.get("result")
        .and_then(|r| r.get("media"))
        .filter(|m| m.get("season_id").is_some())
        .map(|m| u(m, "season_id"))
        .ok_or_else(|| schema("P03", "missing result.media.season_id"))
}

/// 由 P04 的 `result` 建树（2.x `BangumiEpisodeParser.parse`）。`current_ep_id`：链接是 `ep` 形式时的 `ep_id`
/// （2.x `parser/bangumi.py:62-63` 写进 `current_ep_id`）。
pub fn build(result: &Value, current_ep_id: Option<u64>) -> ParsedSource {
    let category = category_of(u(result, "type")).to_owned();
    let meta = season_meta(result, &category);
    let root = sections(result);
    // 目标（2.x `episode/bangumi.py:173-181`）：链接中的 ep，否则正片的第一集
    let target = current_ep_id
        .or_else(|| arr(result, "episodes").first().map(|ep| u(ep, "ep_id")))
        .map(TargetKey::EpId);
    ParsedSource {
        link_kind: LinkKind::Bangumi,
        title: source_title(&root, &category),
        category,
        page: 1,
        pagination: None,
        target,
        redirects: Vec::new(),
        root,
        metas: vec![meta],
    }
}

/// 剧集标题：`show_title` 非空时用它，否则 `title`（2.x `episode/bangumi.py:164-171`）。
fn episode_title(ep: &Value) -> String {
    match ep.get("show_title") {
        Some(t) if truthy(Some(t)) => t.as_str().unwrap_or_default().to_owned(),
        _ => s(ep, "title"),
    }
}

/// 正片所在章节的标题；其余章节（花絮、PV 等）的标题由接口给出。
pub const MAIN_SECTION: &str = "正片";

/// 章节：（标题，剧集）。
type Sections<'a> = Vec<(String, &'a [Value])>;

/// 章节列表与集号表（2.x `episode/bangumi.py:90-117`）。
///
/// - 章节："正片"（`episodes`）在前，接口的 `section` 依次在后；
/// - 集号：只按正片中角标不是"预告"的剧集编号，以 cid 为键（未登录时预告与正片混在一起）；
/// - 含有缺少 `bvid` 或 `cid` 的剧集的章节（"UP主陪你看"）整个剔除。空章节保留（`all` 对空列表为真）。
fn section_list(result: &Value) -> (Sections<'_>, HashMap<u64, u64>) {
    let mut list: Sections<'_> = vec![(MAIN_SECTION.to_owned(), arr(result, "episodes"))];
    if truthy(result.get("section")) {
        list.extend(
            arr(result, "section")
                .iter()
                .map(|sec| (s(sec, "title"), arr(sec, "episodes"))),
        );
    }
    let mut numbers = HashMap::new();
    let mut n = 0;
    for ep in arr(result, "episodes") {
        if s(ep, "badge") != PREVIEW_BADGE {
            n += 1;
            numbers.insert(u(ep, "cid"), n);
        }
    }
    list.retain(|(_, eps)| {
        eps.iter()
            .all(|ep| ep.get("bvid").is_some() && ep.get("cid").is_some())
    });
    (list, numbers)
}

/// 建树（2.x `episode/bangumi.py:29-88`）。
fn sections(result: &Value) -> ParsedGroup {
    let season_title = s(result, "season_title");
    let mut root = ParsedGroup::new(NodeKind::Root, season_title.clone());
    let (list, numbers) = section_list(result);
    let mut counter = Counter::default();
    for (sec_title, eps) in list {
        let mut sec = ParsedGroup::new(NodeKind::Section, sec_title.clone());
        for ep in eps {
            let title = episode_title(ep);
            sec.children.push(ParsedNode::Item(Box::new(ParsedItem {
                order: counter.bump(),
                episode_plot: format!("《{season_title}》{title}"),
                title,
                aid: u(ep, "aid"),
                bvid: s(ep, "bvid"),
                cid: u(ep, "cid"),
                ep_id: u(ep, "ep_id"),
                // 接口的时长单位是毫秒（2.x `int(duration / 1000)`）
                duration: episode_duration(ep) / 1000,
                pubtime: i(ep, "pub_time"),
                cover: s(ep, "cover"),
                badge: s(ep, "badge"),
                flags: if s(ep, "badge") == PREVIEW_BADGE {
                    ItemFlags::PREVIEW
                } else {
                    ItemFlags::empty()
                },
                episode_number: numbers.get(&u(ep, "cid")).copied().unwrap_or(0),
                url: s(ep, "link"),
                titles: titles(&[
                    ("season_title", &season_title),
                    ("section_title", &sec_title),
                ]),
                content: ContentKind::Pgc,
                meta: Some(0),
                ..ParsedItem::default()
            })));
        }
        root.children.push(ParsedNode::Group(sec));
    }
    root
}

/// 季级元数据快照（2.x `episode/bangumi.py:119-155` 的 `episode_data`）。字段原样取自接口。
fn season_meta(result: &Value, category: &str) -> Value {
    let mut m = Map::new();
    m.insert(
        "series_title".into(),
        result
            .get("series")
            .map_or(Value::Null, |x| raw_or(x, "series_title", Value::Null)),
    );
    m.insert("season_id".into(), raw_or(result, "season_id", Value::Null));
    m.insert("media_id".into(), raw_or(result, "media_id", Value::Null));
    m.insert("season_number".into(), season_number(result));
    m.insert(
        "areas".into(),
        Value::Array(
            arr(result, "areas")
                .iter()
                .map(|a| raw_or(a, "name", Value::Null))
                .collect(),
        ),
    );
    let premiered = result
        .get("publish")
        .and_then(|p| p.get("pub_time"))
        .and_then(Value::as_str)
        .and_then(beijing_timestamp)
        .unwrap_or(0);
    m.insert("premiered".into(), json!(premiered));
    m.insert("description".into(), raw_or(result, "evaluate", json!("")));
    let mut styles: Vec<Value> = arr(result, "styles").to_vec();
    // 有意差异 D17：未知的番剧类型，2.x 写成 "Bilibili None"；3.x 不追加（分类为空串，即"没有"）
    let label = category_label(category);
    if !label.is_empty() {
        styles.push(json!(format!("Bilibili {label}")));
    }
    m.insert("styles".into(), Value::Array(styles));
    m.insert("poster".into(), raw_or(result, "cover", json!("")));
    m.insert("actors".into(), raw_or(result, "actors", json!("")));
    if let Some(rating) = result.get("rating").filter(|r| truthy(Some(r))) {
        m.insert("rating".into(), raw_or(rating, "score", Value::Null));
        m.insert("rating_votes".into(), raw_or(rating, "count", Value::Null));
    }
    if let Some(up) = result.get("up_info").filter(|x| truthy(Some(x))) {
        m.insert("uploader".into(), raw_or(up, "uname", Value::Null));
        m.insert("uploader_uid".into(), raw_or(up, "mid", Value::Null));
        m.insert("uploader_face".into(), raw_or(up, "avatar", Value::Null));
    }
    Value::Object(m)
}

/// 本季在系列中的序号，从 1 开始；不在 `seasons` 中时为 `null`（2.x `episode/bangumi.py:157-162`）。
fn season_number(result: &Value) -> Value {
    let id = u(result, "season_id");
    arr(result, "seasons")
        .iter()
        .position(|x| u(x, "season_id") == id)
        .map_or(Value::Null, |p| json!(p + 1))
}

/// `YYYY-MM-DD HH:MM:SS`（北京时间）→ Unix 时间戳。
///
/// 2.x（`format/time.py:47-48`）按**本机时区**解释这段文本，结果随机器时区而变；接口给出的是北京时间，
/// 黄金样例也是在 UTC+8 的机器上生成的，这里固定按 UTC+8 换算。
fn beijing_timestamp(text: &str) -> Option<i64> {
    let (date, time) = text.split_once(' ')?;
    let num = |p: &str, max_len: usize| -> Option<i64> {
        (!p.is_empty() && p.len() <= max_len && p.bytes().all(|c| c.is_ascii_digit()))
            .then(|| p.parse().ok())
            .flatten()
    };
    let d: Vec<&str> = date.split('-').collect();
    let t: Vec<&str> = time.split(':').collect();
    let ([y, mo, da], [h, mi, se]) = (d.as_slice(), t.as_slice()) else {
        return None;
    };
    let (y, mo, da) = (num(y, 4)?, num(mo, 2)?, num(da, 2)?);
    let (h, mi, se) = (num(h, 2)?, num(mi, 2)?, num(se, 2)?);
    if !(1..=12).contains(&mo)
        || da < 1
        || da > days_in_month(y, mo)
        || h > 23
        || mi > 59
        || se > 61
    {
        return None;
    }
    Some(days_from_civil(y, mo, da) * 86_400 + h * 3600 + mi * 60 + se - 8 * 3600)
}

const fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 公历日期 → 距 1970-01-01 的天数（Howard Hinnant 的 `days_from_civil`）。
const fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::net::client::tests::Scripted;
    use crate::net::{CookieStore, Payload, ProxyMode, WireResponse};
    use std::sync::Arc;

    fn scripted(replies: Vec<Value>) -> (ApiClient, Arc<Scripted>) {
        let t = Scripted::new(
            replies
                .into_iter()
                .map(|v| Ok(WireResponse::ok(Payload::Json(v))))
                .collect(),
        );
        let api = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled);
        (api, t)
    }

    #[test]
    fn timestamp_is_beijing_time() {
        assert_eq!(beijing_timestamp("2000-10-16 00:00:01"), Some(971_625_601));
        assert_eq!(beijing_timestamp("1970-01-01 08:00:00"), Some(0));
        assert_eq!(
            beijing_timestamp("2024-02-29 12:00:00"),
            Some(1_709_179_200)
        );
        assert_eq!(beijing_timestamp("2023-02-29 12:00:00"), None);
        assert_eq!(beijing_timestamp("2000-13-01 00:00:00"), None);
        assert_eq!(beijing_timestamp("2000-10-16"), None);
        assert_eq!(beijing_timestamp("2000-10-16 00:00"), None);
        assert_eq!(beijing_timestamp(""), None);
        assert_eq!(beijing_timestamp("2000-1x-16 00:00:01"), None);
    }

    #[test]
    fn helpers_follow_python_semantics() {
        assert!(!truthy(None) && !truthy(Some(&Value::Null)) && !truthy(Some(&json!(0))));
        assert!(
            !truthy(Some(&json!(""))) && !truthy(Some(&json!([]))) && !truthy(Some(&json!({})))
        );
        assert!(
            truthy(Some(&json!(true)))
                && truthy(Some(&json!(0.5)))
                && truthy(Some(&json!({"a": 1})))
        );
        assert!(!truthy(Some(&json!(false))));
        assert_eq!(raw_or(&json!({"a": null}), "a", json!(1)), Value::Null);
        assert_eq!(raw_or(&json!({}), "a", json!(1)), json!(1));
        assert_eq!(category_of(7), "VARIETY");
        assert_eq!(category_of(6), "");
    }

    fn ep(ep_id: u64, cid: u64, badge: &str) -> Value {
        json!({"aid": 1, "bvid": "BV1", "cid": cid, "ep_id": ep_id, "badge": badge, "cover": "c",
               "duration": 1_999, "pub_time": 5, "title": "t", "show_title": "", "link": "l"})
    }

    #[test]
    fn previews_are_not_numbered_and_sections_filtered() {
        let result = json!({
            "season_title": "S", "type": 1, "season_id": 9, "media_id": 8,
            "series": {"series_title": "X"}, "seasons": [{"season_id": 3}, {"season_id": 9}],
            "publish": {"pub_time": "bad"}, "rating": {}, "up_info": {"uname": "u", "mid": 2, "avatar": "a"},
            "episodes": [ep(1, 11, ""), ep(2, 12, "预告"), ep(3, 13, "")],
            "section": [
                {"title": "PV", "episodes": [ep(4, 12, "")]},
                {"title": "UP主陪你看", "episodes": [{"ep_id": 5}]},
                {"title": "空", "episodes": []}
            ]
        });
        let src = build(&result, None);
        assert_eq!(src.target, Some(TargetKey::EpId(1)));
        assert_eq!(src.title, "S");
        let groups: Vec<&str> = src
            .root
            .children
            .iter()
            .map(|c| match c {
                ParsedNode::Group(g) => g.title.as_str(),
                ParsedNode::Item(_) => "",
            })
            .collect();
        assert_eq!(groups, ["正片", "PV", "空"]);
        let items = src.root.items();
        assert_eq!(items[1].flags, ItemFlags::PREVIEW);
        assert!(items[0].flags.is_empty());
        let nums: Vec<(u64, u64)> = items.iter().map(|i| (i.order, i.episode_number)).collect();
        assert_eq!(nums, [(1, 1), (2, 0), (3, 2), (4, 0)]);
        assert_eq!(items[0].duration, 1);
        assert_eq!(items[0].episode_plot, "《S》t");
        let meta = &src.metas[0];
        assert_eq!(meta["season_number"], 2);
        assert_eq!(meta["premiered"], 0);
        assert_eq!(meta["styles"], json!(["Bilibili Anime"]));
        assert_eq!(meta["uploader_uid"], 2);
        assert!(meta.get("rating").is_none());
        // 链接中的 ep 优先；没有正片时没有目标
        assert_eq!(build(&result, Some(3)).target, Some(TargetKey::EpId(3)));
        assert_eq!(build(&json!({}), None).target, None);
        assert_eq!(
            build(&json!({}), None).metas[0]["season_number"],
            Value::Null
        );
    }

    #[test]
    fn show_title_falls_back_to_title() {
        assert_eq!(
            episode_title(&json!({"show_title": "a", "title": "b"})),
            "a"
        );
        assert_eq!(episode_title(&json!({"show_title": "", "title": "b"})), "b");
        assert_eq!(episode_title(&json!({"title": "b"})), "b");
    }

    #[tokio::test]
    async fn media_link_resolves_season_first() {
        let (api, t) = scripted(vec![
            json!({"code": 0, "result": {"media": {"season_id": 28}}}),
            json!({"code": 0, "result": {"season_title": "S", "type": 2, "episodes": [ep(1, 11, "")]}}),
        ]);
        let Outcome::Source(src) = parse(&api, &BangumiRef::Media(7)).await.unwrap() else {
            panic!("应当给出来源");
        };
        assert_eq!(src.category, "MOVIE");
        let seen = t.seen.lock().unwrap();
        assert_eq!(seen[0].query, [("media_id".to_owned(), "7".to_owned())]);
        assert_eq!(seen[1].query, [("season_id".to_owned(), "28".to_owned())]);
    }

    #[tokio::test]
    async fn episode_link_and_schema_errors() {
        let (api, t) = scripted(vec![
            json!({"code": 0, "result": {"episodes": [ep(1, 11, "")]}}),
        ]);
        let Outcome::Source(src) = parse(&api, &BangumiRef::Episode(9)).await.unwrap() else {
            panic!("应当给出来源");
        };
        assert_eq!(src.target, Some(TargetKey::EpId(9)));
        assert_eq!(t.seen.lock().unwrap()[0].query[0].0, "ep_id");
        let (api, _) = scripted(vec![json!({"code": 0, "result": {"media": {}}})]);
        let e = parse(&api, &BangumiRef::Media(1)).await.unwrap_err();
        assert_eq!(e.code, bili23_domain::ErrorCode::ParseSchemaChanged);
        let (api, _) = scripted(vec![json!({"code": 0})]);
        let e = parse(&api, &BangumiRef::Season(1)).await.unwrap_err();
        assert_eq!(e.code, bili23_domain::ErrorCode::ParseSchemaChanged);
    }

    #[tokio::test(start_paused = true)]
    async fn empty_season_is_requested_once_more() {
        let empty = json!({"code": 0, "result": {"season_title": "S", "episodes": []}});
        let full = json!({"code": 0, "result": {"season_title": "S", "episodes": [ep(1, 11, "")]}});
        let items = |o: Outcome| match o {
            Outcome::Source(src) => (src.title.clone(), src.root.items().len()),
            _ => panic!("应当给出来源"),
        };
        // 第一次为空，第二次有
        let (api, t) = scripted(vec![empty.clone(), full.clone()]);
        let got = parse(&api, &BangumiRef::Season(9)).await.unwrap();
        assert_eq!(items(got), ("S".to_owned(), 1));
        assert_eq!(t.seen.lock().unwrap().len(), 2);
        // 剧集缺字段，被整章剔除，也算空
        let broken =
            json!({"code": 0, "result": {"season_title": "S", "episodes": [{"ep_id": 1}]}});
        let (api, _) = scripted(vec![broken, full]);
        let got = parse(&api, &BangumiRef::Season(9)).await.unwrap();
        assert_eq!(items(got).1, 1);
        // 一直为空：照实返回，只多请求一次
        let (api, t) = scripted(vec![empty.clone(), empty.clone()]);
        let got = parse(&api, &BangumiRef::Season(9)).await.unwrap();
        assert_eq!(items(got), ("S".to_owned(), 0));
        assert_eq!(t.seen.lock().unwrap().len(), 2);
        // 重试失败：保留第一次的结果
        let (api, _) = scripted(vec![empty, json!({"code": -404, "message": "x"})]);
        let got = parse(&api, &BangumiRef::Season(9)).await.unwrap();
        assert_eq!(items(got).1, 0);
    }
}
