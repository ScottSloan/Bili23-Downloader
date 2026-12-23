//! 课堂（P05；2.x `parse/parser/cheese.py`、`parse/episode/cheese.py`）。
//!
//! 树：课程（根）→ 章节 → 课时；没有课时的章节不出现。序号与集号都是来源内的全局计数。

use bili23_domain::{
    CheeseRef, ContentKind, CoreError, ItemFlags, LinkKind, NodeKind, ParsedGroup, ParsedItem,
    ParsedNode, ParsedSource, TargetKey,
};
use serde_json::{Map, Value, json};

use super::Outcome;
use super::build::{Counter, arr, episode_duration, i, raw_or, s, schema, source_title, titles, u};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 类别（2.x `ParserType.CHEESE` 的值）。
const CATEGORY: &str = "COURSE";

/// 解析课堂链接。
///
/// # Errors
///
/// 接口错误（课程不存在、风控等）、结构不符（缺少 `data`）。
pub async fn parse(api: &ApiClient, target: &CheeseRef) -> Result<Outcome, CoreError> {
    // 2.x `parser/cheese.py:22-48`：ep / ss 直接作为 P05 的参数
    let (key, id, current) = match *target {
        CheeseRef::Episode(ep) => ("ep_id", ep, Some(ep)),
        CheeseRef::Season(ss) => ("season_id", ss, None),
    };
    let v = api
        .json(&ApiRequest::new(&endpoints::PUGV_SEASON).param(key, id.to_string()))
        .await?;
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P05", "missing data"))?;
    Ok(Outcome::Source(Box::new(build(data, current))))
}

/// 由 P05 的 `data` 建树（2.x `CheeseEpisodeParser.parse`）。`current_ep_id`：链接是 `ep` 形式时的 `ep_id`。
pub fn build(data: &Value, current_ep_id: Option<u64>) -> ParsedSource {
    let root = sections(data);
    // 目标（2.x `episode/cheese.py:124-135`）：链接中的 ep，否则第一个课时
    let target = current_ep_id
        .or_else(|| {
            arr(data, "sections")
                .iter()
                .flat_map(|sec| arr(sec, "episodes"))
                .next()
                .map(|ep| u(ep, "id"))
        })
        .map(TargetKey::EpId);
    ParsedSource {
        link_kind: LinkKind::Cheese,
        title: source_title(&root, CATEGORY),
        category: CATEGORY.to_owned(),
        page: 1,
        pagination: None,
        target,
        redirects: Vec::new(),
        root,
        metas: vec![course_meta(data)],
    }
}

/// 角标：有 `label` 时用它，否则按 `status` 对照（2.x `episode/cheese.py:103-111`）。
fn badge(ep: &Value) -> String {
    if ep.get("label").is_some() {
        return s(ep, "label");
    }
    match u(ep, "status") {
        1 => "全集试看",
        2 => "付费",
        3 => "部分试看",
        _ => "",
    }
    .to_owned()
}

/// 接口没有单独的试看字段，由角标文字（`label` 或 `status` 的对照）得出。
fn flags(badge: &str) -> ItemFlags {
    if badge.contains("试看") {
        ItemFlags::TRIAL
    } else {
        ItemFlags::empty()
    }
}

/// 建树（2.x `episode/cheese.py:28-82`）。
fn sections(data: &Value) -> ParsedGroup {
    let course = s(data, "title");
    let mut root = ParsedGroup::new(NodeKind::Root, course.clone());
    let mut counter = Counter::default();
    for section in arr(data, "sections") {
        let eps = arr(section, "episodes");
        // 2.x `episode/cheese.py:39`：没有课时的章节不出现
        if eps.is_empty() {
            continue;
        }
        let sec_title = s(section, "title");
        let mut sec = ParsedGroup::new(NodeKind::Section, sec_title.clone());
        for ep in eps {
            let order = counter.bump();
            let ep_id = u(ep, "id");
            sec.children.push(ParsedNode::Item(Box::new(ParsedItem {
                order,
                title: s(ep, "title"),
                aid: u(ep, "aid"),
                cid: u(ep, "cid"),
                ep_id,
                duration: episode_duration(ep),
                pubtime: i(ep, "release_date"),
                cover: s(ep, "cover"),
                flags: flags(&badge(ep)),
                badge: badge(ep),
                episode_number: order,
                episode_plot: format!("{} · {}", s(ep, "play_way_subtitle"), s(ep, "subtitle")),
                // 有意差异 D14：2.x 拼成 `/cheese/play/{ep_id}`（`episode/cheese.py:69`），网页实际是 `/cheese/play/ep{ep_id}`
                url: format!("{}ep{ep_id}", endpoints::CHEESE_PAGE),
                titles: titles(&[("series_title", &course), ("section_title", &sec_title)]),
                content: ContentKind::Cheese,
                meta: Some(0),
                ..ParsedItem::default()
            })));
        }
        root.children.push(ParsedNode::Group(sec));
    }
    root
}

/// 课程级元数据快照（2.x `episode/cheese.py:84-101`）。
fn course_meta(data: &Value) -> Value {
    let up = data.get("up_info").cloned().unwrap_or(Value::Null);
    let mut m = Map::new();
    m.insert("poster".into(), raw_or(data, "cover", Value::Null));
    m.insert("description".into(), raw_or(data, "subtitle", Value::Null));
    m.insert("styles".into(), json!(["Bilibili 课堂"]));
    m.insert("premiered".into(), json!(premiered(data)));
    m.insert("season_id".into(), raw_or(data, "season_id", Value::Null));
    m.insert("uploader".into(), raw_or(&up, "uname", Value::Null));
    m.insert("uploader_uid".into(), raw_or(&up, "mid", Value::Null));
    m.insert("uploader_face".into(), raw_or(&up, "avatar", Value::Null));
    Value::Object(m)
}

/// 首播时间（2.x `episode/cheese.py:113-122`）：把整个 `data` 序列化后，用正则 `"release_date"\s*:\s*(\d+)`
/// 取**第一处**的值，依赖键的顺序。
///
/// 有意差异 D16：3.x 改为取第一个（有课时的）章节中第一个课时的 `release_date`；没有章节时取顶层
/// `episodes` 的第一个；都没有时为 0。值不是非负整数时按 0 处理（浮点数取整数部分）。
fn premiered(data: &Value) -> u64 {
    fn release(ep: &Value) -> Option<u64> {
        match ep.get("release_date")? {
            Value::Number(n) => n.as_u64().or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .and_then(|f| format!("{:.0}", f.trunc()).parse().ok())
            }),
            _ => None,
        }
    }
    arr(data, "sections")
        .iter()
        .find_map(|sec| arr(sec, "episodes").first())
        .or_else(|| arr(data, "episodes").first())
        .and_then(release)
        .unwrap_or(0)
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
    fn badge_rules() {
        assert_eq!(badge(&json!({"label": "x", "status": 2})), "x");
        assert_eq!(badge(&json!({"status": 1})), "全集试看");
        assert_eq!(badge(&json!({"status": 2})), "付费");
        assert_eq!(badge(&json!({"status": 3})), "部分试看");
        assert_eq!(badge(&json!({"status": 9})), "");
        assert_eq!(flags("全集试看"), ItemFlags::TRIAL);
        assert_eq!(flags("部分试看"), ItemFlags::TRIAL);
        assert!(flags("付费").is_empty());
    }

    #[test]
    fn premiered_takes_first_episode_of_first_section() {
        // D16：第一个有课时的章节的第一个课时；与键的顺序无关
        assert_eq!(
            premiered(&json!({"release_date": 1, "sections": [
                {"episodes": []},
                {"episodes": [{"release_date": 7.9}, {"release_date": 5}]},
            ]})),
            7
        );
        assert_eq!(
            premiered(&json!({"episodes": [{"release_date": 4}], "sections": []})),
            4
        );
        assert_eq!(
            premiered(&json!({"sections": [{"episodes": [{"release_date": -1}]}]})),
            0
        );
        assert_eq!(
            premiered(&json!({"sections": [{"episodes": [{"release_date": "3"}]}]})),
            0
        );
        assert_eq!(premiered(&json!({"none": 1})), 0);
    }

    #[test]
    fn empty_sections_skipped_and_counted_globally() {
        let ep = |id: u64| {
            json!({"id": id, "aid": 1, "cid": 2, "title": "t", "cover": "c", "duration": 9,
                                  "release_date": 100 + id, "status": 2, "play_way_subtitle": "视频课", "subtitle": "9秒"})
        };
        let data = json!({"title": "C", "cover": "p", "subtitle": "d", "season_id": 7,
            "up_info": {"uname": "u", "mid": 3, "avatar": "a"},
            "sections": [{"title": "空", "episodes": []}, {"title": "A", "episodes": [ep(10), ep(11)]}, {"title": "B", "episodes": [ep(12)]}]});
        let src = build(&data, None);
        assert_eq!(src.target, Some(TargetKey::EpId(10)));
        assert_eq!(src.root.children.len(), 2);
        let items = src.root.items();
        assert_eq!(
            items
                .iter()
                .map(|i| (i.order, i.episode_number))
                .collect::<Vec<_>>(),
            [(1, 1), (2, 2), (3, 3)]
        );
        assert_eq!(items[2].url, format!("{}ep12", endpoints::CHEESE_PAGE));
        assert_eq!(items[0].episode_plot, "视频课 · 9秒");
        assert_eq!(src.metas[0]["premiered"], 110);
        assert_eq!(src.metas[0]["uploader_uid"], 3);
        assert_eq!(build(&data, Some(11)).target, Some(TargetKey::EpId(11)));
        let empty = build(&json!({}), None);
        assert_eq!((empty.target, empty.title.as_str()), (None, ""));
    }

    #[tokio::test]
    async fn request_params_and_schema_error() {
        let (api, t) = scripted(vec![
            json!({"code": 0, "data": {"title": "C", "sections": []}}),
            json!({"code": 0, "data": {"title": "C", "sections": []}}),
            json!({"code": 0, "data": null}),
        ]);
        let Outcome::Source(src) = parse(&api, &CheeseRef::Episode(5)).await.unwrap() else {
            panic!("应当给出来源");
        };
        assert_eq!(src.target, Some(TargetKey::EpId(5)));
        assert!(parse(&api, &CheeseRef::Season(6)).await.is_ok());
        let e = parse(&api, &CheeseRef::Season(6)).await.unwrap_err();
        assert_eq!(e.code, bili23_domain::ErrorCode::ParseSchemaChanged);
        let seen = t.seen.lock().unwrap();
        assert_eq!(seen[0].query, [("ep_id".to_owned(), "5".to_owned())]);
        assert_eq!(seen[1].query, [("season_id".to_owned(), "6".to_owned())]);
    }
}
