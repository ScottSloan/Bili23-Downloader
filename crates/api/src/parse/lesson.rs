//! 会员购课程（P06；2.x `parse/parser/lesson.py`、`parse/episode/lesson.py`）。
//!
//! 链接 `mall.bilibili.com/lesson/play?courseId=…&lessonId=…&itemId=…`，三个 ID 齐全才能解析。
//! 该类课程没有 aid / cid / `ep_id`，条目靠 `courseId + lessonId + itemId + sectionId` 定位（[`LessonIds`]）。
//! 树：课程（根）→ 章节（章节名为空时省去这一层）→ 小节；尚未更新（没有时长）的小节不出现。

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, ItemFlags, LessonIds, LinkKind, NodeKind, ParsedGroup,
    ParsedItem, ParsedNode, ParsedSource, TargetKey,
};
use serde_json::{Value, json};

use super::Outcome;
use super::build::{Counter, arr, invalid_link, s, source_title, titles, truthy, u};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};

/// 类别（2.x `ParserType.LESSON` 的值）。
const CATEGORY: &str = "MALL_COURSE";

/// 链接中的三个 ID。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LessonLink {
    /// `courseId`
    pub course_id: u64,
    /// `lessonId`
    pub lesson_id: u64,
    /// `itemId`
    pub item_id: u64,
}

/// 解析会员购课程链接。
///
/// 2.x 在请求前检查登录状态（`parser/lesson.py:64-65`）；3.x 的 api 层不持有登录状态，未登录时由接口返回错误
/// （与 2.22 一样表现为解析失败）。
///
/// # Errors
///
/// 链接缺少 ID（`ARG_INVALID_URL`）、接口错误（未购买时接口返回业务错误码）、接口没有返回课程数据（`AUTH_PERMISSION`）。
pub async fn parse(
    api: &ApiClient,
    url: &str,
    course_id: Option<u64>,
    lesson_id: Option<u64>,
    item_id: Option<u64>,
) -> Result<Outcome, CoreError> {
    // 2.x `parser/lesson.py:74-87`：三个参数都必须是纯数字
    let (Some(course_id), Some(lesson_id), Some(item_id)) = (course_id, lesson_id, item_id) else {
        return Err(invalid_link(
            url,
            "courseId, lessonId and itemId are required",
        ));
    };
    let link = LessonLink {
        course_id,
        lesson_id,
        item_id,
    };
    // 2.x `parser/lesson.py:89-111`：POST JSON，键为 courseId / lessonId / itemId
    let v = api
        .json(&ApiRequest::new(&endpoints::LESSON_DETAIL).json(json!({
            "courseId": course_id,
            "lessonId": lesson_id,
            "itemId": item_id,
        })))
        .await?;
    let data = v.get("data").filter(|d| d.is_object()).ok_or_else(|| {
        // code 为 0 但没有数据体：多半是课程已下架或该账号无权访问（2.x `parser/lesson.py:99-101`）
        CoreError::new(ErrorCode::AuthPermission, "P06: no course data").with("endpoint", "P06")
    })?;
    Ok(Outcome::Source(Box::new(build(data, link))))
}

/// 由 P06 的 `data` 建树（2.x `LessonEpisodeParser.parse`）。`link` 中的 ID 覆盖 `data` 中的同名字段
/// （2.x `parser/lesson.py:104` 的 `update`）。
pub fn build(data: &Value, link: LessonLink) -> ParsedSource {
    let course = course_title(data);
    let mut root = ParsedGroup::new(NodeKind::Root, course.clone());
    let mut counter = Counter::default();
    // 2.x `episode/lesson.py:29-63`
    for chapter in arr(data, "chapterList") {
        let sections = arr(chapter, "sectionList");
        if sections.is_empty() {
            continue;
        }
        let chapter_title = s(chapter, "chapterName").trim().to_owned();
        let items: Vec<ParsedNode> = sections
            .iter()
            .filter_map(|sec| section_item(sec, &link, &course, &chapter_title, &mut counter))
            .map(|it| ParsedNode::Item(Box::new(it)))
            .collect();
        if chapter_title.is_empty() {
            // chapterMode 为 0 的课程只有一个章节名为空的章节：小节直接挂到课程下（2.x `episode/lesson.py:44-54`）
            root.children.extend(items);
        } else if !items.is_empty() {
            let mut g = ParsedGroup::new(NodeKind::Section, chapter_title);
            g.children = items;
            root.children.push(ParsedNode::Group(g));
        }
    }
    // 元数据（2.x `episode/lesson.py:108-120`）：接口不返回封面、简介与作者，`mid` 是当前登录用户自己，一律不取
    let meta = json!({
        "styles": ["Bilibili 课堂"],
        "season_id": link.lesson_id,
    });
    ParsedSource {
        link_kind: LinkKind::Lesson,
        title: source_title(&root, CATEGORY),
        category: CATEGORY.to_owned(),
        page: 1,
        pagination: None,
        target: target_section(data).map(TargetKey::SectionId),
        redirects: Vec::new(),
        root,
        metas: vec![meta],
    }
}

/// 目标小节（2.x `episode/lesson.py:140-150`）：链接本身不指向具体小节，优先取上次观看的位置
/// （`locationInfo.sectionId`），其次是第一个有时长的小节。
fn target_section(data: &Value) -> Option<u64> {
    let loc = data.get("locationInfo").map_or(0, |l| u(l, "sectionId"));
    if loc > 0 {
        return Some(loc);
    }
    arr(data, "chapterList")
        .iter()
        .flat_map(|c| arr(c, "sectionList"))
        .find(|sec| truthy(sec.get("videoTime")))
        .map(|sec| u(sec, "sectionId"))
        .filter(|id| *id > 0)
}

/// 课程名：`lessonName`，缺失时退回商品名 `itemsName`（2.x `episode/lesson.py:122-125`）。
fn course_title(data: &Value) -> String {
    ["lessonName", "itemsName"]
        .iter()
        .find(|k| truthy(data.get(**k)))
        .map(|k| s(data, k))
        .unwrap_or_default()
}

/// 角标（2.x `episode/lesson.py:134-138`）。
fn section_badge(sec: &Value) -> &'static str {
    if truthy(sec.get("hasWatchRight")) {
        ""
    } else if truthy(sec.get("couldPreview")) {
        "试看"
    } else {
        "付费"
    }
}

/// 没有观看权限、但可以试看。
fn section_flags(sec: &Value) -> ItemFlags {
    if !truthy(sec.get("hasWatchRight")) && truthy(sec.get("couldPreview")) {
        ItemFlags::TRIAL
    } else {
        ItemFlags::empty()
    }
}

/// 一个小节（2.x `episode/lesson.py:65-106`）。没有 `sectionId` 或尚未更新（没有时长）的小节返回 `None`，
/// 且不占用序号。
fn section_item(
    sec: &Value,
    link: &LessonLink,
    course: &str,
    chapter_title: &str,
    counter: &mut Counter,
) -> Option<ParsedItem> {
    let section_id = u(sec, "sectionId");
    if section_id == 0 || !truthy(sec.get("videoTime")) {
        return None;
    }
    let count = counter.bump();
    // 序号与集号取接口的 sectionIndex，缺失时才用计数（2.x `episode/lesson.py:90-91`）
    let number = if sec.get("sectionIndex").is_some() {
        u(sec, "sectionIndex")
    } else {
        count
    };
    let lesson_id = Some(u(sec, "lessonId"))
        .filter(|x| *x != 0)
        .unwrap_or(link.lesson_id);
    let section_title = if chapter_title.is_empty() {
        course
    } else {
        chapter_title
    };
    Some(ParsedItem {
        order: number,
        title: s(sec, "sectionName"),
        // 列表接口的 videoTime 单位是毫秒，向下取整（2.x `episode/lesson.py:85-87`）
        duration: u(sec, "videoTime") / 1000,
        badge: section_badge(sec).to_owned(),
        flags: section_flags(sec),
        episode_number: number,
        episode_plot: chapter_title.to_owned(),
        url: format!(
            "{}?courseId={}&lessonId={}&itemId={}",
            endpoints::LESSON_PAGE,
            link.course_id,
            link.lesson_id,
            link.item_id
        ),
        titles: titles(&[
            ("series_title", course),
            ("season_title", course),
            ("section_title", section_title),
        ]),
        content: ContentKind::Lesson,
        lesson: Some(LessonIds {
            course_id: link.course_id,
            lesson_id,
            item_id: link.item_id,
            section_id,
        }),
        meta: Some(0),
        ..ParsedItem::default()
    })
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

    const LINK: LessonLink = LessonLink {
        course_id: 1,
        lesson_id: 2,
        item_id: 3,
    };

    #[test]
    fn badges_and_title() {
        assert_eq!(section_badge(&json!({"hasWatchRight": true})), "");
        assert_eq!(section_badge(&json!({"couldPreview": 1})), "试看");
        assert_eq!(section_badge(&json!({})), "付费");
        assert_eq!(section_flags(&json!({"couldPreview": 1})), ItemFlags::TRIAL);
        assert!(section_flags(&json!({"hasWatchRight": true, "couldPreview": 1})).is_empty());
        assert_eq!(
            course_title(&json!({"lessonName": "", "itemsName": "I"})),
            "I"
        );
        assert_eq!(
            course_title(&json!({"lessonName": "L", "itemsName": "I"})),
            "L"
        );
        assert_eq!(course_title(&json!({})), "");
    }

    #[test]
    fn chapters_and_sections() {
        let data = json!({"lessonName": "课", "chapterList": [
            {"chapterName": " ", "sectionList": [
                {"sectionId": 10, "videoTime": 61_999, "sectionIndex": 5, "sectionName": "a", "hasWatchRight": true},
                {"sectionId": 11, "videoTime": 0, "sectionName": "未更新"},
                {"sectionId": 0, "videoTime": 1000}
            ]},
            {"chapterName": "第二章", "sectionList": [
                {"sectionId": 12, "videoTime": 2000, "sectionName": "b", "lessonId": 9}
            ]},
            {"chapterName": "全是未更新", "sectionList": [{"sectionId": 13}]},
            {"chapterName": "空", "sectionList": []}
        ]});
        let src = build(&data, LINK);
        assert_eq!(src.title, "课");
        assert_eq!(src.root.children.len(), 2);
        let items = src.root.items();
        assert_eq!(
            items
                .iter()
                .map(|i| (i.order, i.episode_number))
                .collect::<Vec<_>>(),
            [(5, 5), (2, 2)]
        );
        assert_eq!(items[0].duration, 61);
        assert_eq!(items[0].titles["section_title"], "课");
        assert_eq!(items[1].titles["section_title"], "第二章");
        assert_eq!(items[1].episode_plot, "第二章");
        assert_eq!(items[1].badge, "付费");
        assert_eq!(items[1].lesson.unwrap().lesson_id, 9);
        assert_eq!(items[0].lesson.unwrap().lesson_id, 2);
        assert_eq!(
            items[0].url,
            format!("{}?courseId=1&lessonId=2&itemId=3", endpoints::LESSON_PAGE)
        );
        assert_eq!(src.metas[0]["season_id"], 2);
        // 没有 locationInfo：第一个有时长的小节
        assert_eq!(src.target, Some(TargetKey::SectionId(10)));
        let mut with_loc = data.clone();
        with_loc["locationInfo"] = json!({"sectionId": 12});
        assert_eq!(target_section(&with_loc), Some(12));
        assert_eq!(target_section(&json!({})), None);
    }

    #[tokio::test]
    async fn requires_ids_and_course_data() {
        let (api, t) = scripted(vec![
            json!({"code": 0, "data": null}),
            json!({"code": 0, "data": {"lessonName": "L", "chapterList": []}}),
        ]);
        let e = parse(&api, "u", Some(1), None, Some(3)).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::ArgInvalidUrl);
        assert_eq!(t.count(), 0);
        let e = parse(&api, "u", Some(1), Some(2), Some(3))
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::AuthPermission);
        let Outcome::Source(src) = parse(&api, "u", Some(1), Some(2), Some(3)).await.unwrap()
        else {
            panic!("应当给出来源");
        };
        assert_eq!(
            (src.title.as_str(), src.category.as_str()),
            ("L", "MALL_COURSE")
        );
        let seen = t.seen.lock().unwrap();
        assert!(matches!(
            &seen[0].body,
            Some(crate::net::Body::Json(b)) if *b == json!({"courseId": 1, "lessonId": 2, "itemId": 3})
        ));
    }
}
