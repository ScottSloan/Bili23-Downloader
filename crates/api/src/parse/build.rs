//! 各 parser 共用的小工具：取字段、计数、标题、错误（与 2.x `episode/base.py` 的公共逻辑对应）。

use std::collections::BTreeMap;

use bili23_domain::{CoreError, ErrorCode, ParsedGroup, ParsedItem};
use serde_json::Value;

/// 字符串字段；缺失或不是字符串时为空串。
pub fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 无符号整数字段；缺失时为 0。数字写成字符串时也接受（部分接口如此）。
pub fn u(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| {
                // 少数接口把整数写成 2.0 这样的浮点数；负数、非整数按 0 处理
                n.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0)
                    .and_then(|f| format!("{f:.0}").parse().ok())
            })
            .unwrap_or(0),
        Some(Value::String(t)) => t.parse().unwrap_or(0),
        _ => 0,
    }
}

/// 有符号整数字段；缺失时为 0。
pub fn i(v: &Value, k: &str) -> i64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(t)) => t.parse().unwrap_or(0),
        _ => 0,
    }
}

/// 布尔字段（`true` / 非 0 数字）。
pub fn b(v: &Value, k: &str) -> bool {
    match v.get(k) {
        Some(Value::Bool(x)) => *x,
        Some(Value::Number(n)) => n.as_i64().is_some_and(|x| x != 0),
        _ => false,
    }
}

/// 数组字段；缺失时为空。
pub fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// 条目时长（2.x `episode/base.py` 的 `get_episode_duration`）：依次看 `duration`、`arc.duration`、`length`（`h:m:s` 文本）。
pub fn episode_duration(v: &Value) -> u64 {
    if v.get("duration").is_some() {
        return u(v, "duration");
    }
    if let Some(arc) = v.get("arc") {
        return u(arc, "duration");
    }
    if let Some(len) = v.get("length").and_then(Value::as_str) {
        let parts: Vec<u64> = len
            .split(':')
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect();
        return match parts.as_slice() {
            [h, m, s] => h * 3600 + m * 60 + s,
            [m, s] => m * 60 + s,
            [s] => *s,
            _ => 0,
        };
    }
    0
}

/// 层级标题表。
pub fn titles(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// 来源内的全局序号（2.x 的 `episode_count`）。
#[derive(Debug, Default)]
pub struct Counter(u64);

impl Counter {
    /// 下一个序号。
    pub fn bump(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }

    /// 已分配的数量。
    pub const fn count(&self) -> u64 {
        self.0
    }
}

/// 类别的显示名（2.x `Translator.EPISODE_TYPE` 的英文原文）。只用于复刻 2.x 的来源标题回退规则，界面文案归前端。
pub fn category_label(key: &str) -> &'static str {
    match key {
        "USER_UPLOADS" => "User Uploads",
        "INTERACTIVE_VIDEO" => "Interactive Video",
        "ANIME" => "Anime",
        "MOVIE" => "Movies",
        "DOCUMENTARY" => "Documentaries",
        "CHN_ANIME" => "Chinese Animation",
        "TV" => "TV Dramas",
        "VARIETY" => "Variety Shows",
        "COURSE" => "Courses",
        "MALL_COURSE" => "Mall Courses",
        "WEEKLY" => "Weekly Picks",
        "COLLECTION_LIST" => "Collection",
        "FAVORITES" => "Favorites",
        "PROFILE" => "Profile",
        "WATCH_LATER" => "Watch Later",
        "HISTORY" => "History",
        "AUDIO" => "Music",
        _ => "",
    }
}

/// 来源标题（2.x `episode/base.py` 的 `update_episode_list`）：根分组的标题；为空时，
/// 第一个子节点是投稿或音频则取它的标题，是历史记录或稍后再看则取类别名。
pub fn source_title(root: &ParsedGroup, category: &str) -> String {
    if !root.title.is_empty() {
        return root.title.clone();
    }
    let first: Option<&ParsedItem> = root.children.first().and_then(|c| match c {
        bili23_domain::ParsedNode::Item(it) => Some(it.as_ref()),
        bili23_domain::ParsedNode::Group(_) => None,
    });
    let mut title = String::new();
    if let Some(it) = first {
        use bili23_domain::{ContentKind, SourceKind};
        if matches!(it.content, ContentKind::Ugc | ContentKind::Audio) {
            title.clone_from(&it.title);
        }
        if matches!(
            it.source,
            Some(SourceKind::History | SourceKind::WatchLater)
        ) {
            category_label(category).clone_into(&mut title);
        }
    }
    title
}

/// 接口返回的结构与预期不符。
pub fn schema(endpoint: &str, what: &str) -> CoreError {
    CoreError::new(ErrorCode::ParseSchemaChanged, format!("{endpoint}: {what}"))
        .with("endpoint", endpoint)
}

/// 链接本身无效（缺少必要的 ID 等）。
pub fn invalid_link(url: &str, why: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalidUrl, format!("invalid link: {why}")).with("url", url)
}

/// 原样取字段值（复刻 Python 的 `dict.get(k, default)`：键存在时即使值是 `null` 也原样返回）。
/// 用于元数据快照：2.x 把接口的原值直接写进 `episode_data`，类型（整数 / 浮点 / 字符串）要保持一致。
pub fn raw_or(v: &Value, k: &str, default: Value) -> Value {
    v.get(k).cloned().unwrap_or(default)
}

/// Python 的真值判断：缺失、`null`、`false`、0、空串、空数组、空对象为假。
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(x)) => *x,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(t)) => !t.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_domain::{ContentKind, NodeKind, ParsedNode, SourceKind};
    use serde_json::json;

    #[test]
    fn field_helpers() {
        let v = json!({"a": "x", "n": 5, "f": 2.0, "t": "7", "neg": -3, "yes": true, "one": 1, "list": [1]});
        assert_eq!(s(&v, "a"), "x");
        assert_eq!(s(&v, "missing"), "");
        assert_eq!(
            (u(&v, "n"), u(&v, "f"), u(&v, "t"), u(&v, "a"), u(&v, "x")),
            (5, 2, 7, 0, 0)
        );
        assert_eq!((i(&v, "neg"), i(&v, "t"), i(&v, "a")), (-3, 7, 0));
        assert!(b(&v, "yes") && b(&v, "one") && !b(&v, "n2") && !b(&v, "a"));
        assert_eq!(arr(&v, "list").len(), 1);
        assert!(arr(&v, "a").is_empty());
        assert_eq!(episode_duration(&json!({"duration": 3})), 3);
        assert_eq!(episode_duration(&json!({"arc": {"duration": 4}})), 4);
        assert_eq!(episode_duration(&json!({"length": "1:02:03"})), 3723);
        assert_eq!(episode_duration(&json!({"length": "02:03"})), 123);
        assert_eq!(episode_duration(&json!({"length": "9"})), 9);
        assert_eq!(episode_duration(&json!({"length": "1:2:3:4"})), 0);
        assert_eq!(episode_duration(&json!({})), 0);
        let mut c = Counter::default();
        assert_eq!((c.bump(), c.bump(), c.count()), (1, 2, 2));
        assert_eq!(titles(&[("a", "b")])["a"], "b");
        assert_eq!(schema("P01", "x").code, ErrorCode::ParseSchemaChanged);
        assert_eq!(invalid_link("u", "x").code, ErrorCode::ArgInvalidUrl);
        assert_eq!(category_label("nope"), "");
    }

    #[test]
    fn source_title_rules() {
        let mut g = ParsedGroup::new(NodeKind::Root, "");
        assert_eq!(source_title(&g, "USER_UPLOADS"), "");
        g.children.push(ParsedNode::Item(Box::new(ParsedItem {
            title: "v".into(),
            ..ParsedItem::default()
        })));
        assert_eq!(source_title(&g, "USER_UPLOADS"), "v");
        g.children[0] = ParsedNode::Item(Box::new(ParsedItem {
            title: "h".into(),
            source: Some(SourceKind::History),
            ..ParsedItem::default()
        }));
        assert_eq!(source_title(&g, "HISTORY"), "History");
        g.children[0] = ParsedNode::Item(Box::new(ParsedItem {
            title: "p".into(),
            content: ContentKind::Pgc,
            ..ParsedItem::default()
        }));
        assert_eq!(source_title(&g, "ANIME"), "");
        g.title = "T".into();
        assert_eq!(source_title(&g, "ANIME"), "T");
    }
}
