//! 规范化树 `NormTree v1`（P2 清单 Q8）：2.x 与 3.x 的解析结果都转换成它再比对。
//!
//! 2.x 的解析树用 19 个属性位表达节点的性质（2.x `util/parse/episode/tree.py:65-92`），分组节点的类型写在 `number`
//! 字段里（界面文案，例如"合集""章节""分P"或类别名），条目通过 `episode_id` 引用全局的 `episode_data`。
//! 规范化树把这些拆成显式字段：
//!
//! - 分组：`kind`（`root` / `collection` / `section` / `multi_part` / `interactive`）+ 标题；
//! - 条目：ID、展示字段、层级标题、内容类型、形态、来源标记、元数据快照。
//!
//! 2.x 中没有对应概念的字段（`episode_id`、未解码的 `attribute`）不进入规范化树。3.x 一侧的转换在各 crate 的测试中实现。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 规范化树的版本。
pub const NORM_VERSION: u32 = 1;

/// 一条链接的解析结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormTree {
    /// 版本
    pub version: u32,
    /// 链接类型（13 类之一，例如 `video`、`bangumi`）
    pub link_kind: String,
    /// 解析失败时为 `Some("failed")`；成功时为 `None`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 来源标题
    pub title: String,
    /// 来源类别（2.x 的 `ParserCategory` 键，例如 `USER_UPLOADS`、`ANIME`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 页码
    pub page: u64,
    /// 目标（`["cid", 123]` / `["ep_id", 456]`），没有时为 `None`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<(String, u64)>,
    /// 添加来源时经过的跳转
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirects: Vec<String>,
    /// 来源的根分组
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<NormNode>,
}

/// 节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum NormNode {
    /// 分组
    Group {
        /// 种类
        kind: String,
        /// 标题
        title: String,
        /// 子节点
        children: Vec<NormNode>,
    },
    /// 条目
    Item(Box<NormItem>),
}

/// 条目。数值字段为 0、字符串为空时表示"没有"（与 2.x 一致）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NormItem {
    /// 来源内的全局序号，从 1 开始
    pub order: u64,
    /// 标题
    pub title: String,
    /// aid
    pub aid: u64,
    /// bvid
    pub bvid: String,
    /// cid
    pub cid: u64,
    /// 番剧 / 课堂的 `ep_id`
    pub ep_id: u64,
    /// 音频 sid
    pub sid: u64,
    /// 时长（秒）
    pub duration: u64,
    /// 发布时间
    pub pubtime: i64,
    /// 收藏时间
    pub favtime: i64,
    /// 观看时间
    pub viewtime: i64,
    /// 封面
    pub cover: String,
    /// 角标原文
    pub badge: String,
    /// 集号
    pub episode_number: u64,
    /// 分P号
    pub part_number: u64,
    /// 剧情 / 副标题
    pub episode_plot: String,
    /// 条目地址
    pub url: String,
    /// 层级标题（`collection_title`、`section_title` 等）
    pub titles: BTreeMap<String, String>,
    /// 内容类型：`video` / `bangumi` / `cheese` / `audio` / `lesson`
    pub content: String,
    /// 形态：`normal` / `part` / `interactive`，没有时为空
    pub shape: String,
    /// 来源与状态标记（排序后的集合）
    pub flags: Vec<String>,
    /// 条目级 UP 主（歌单等）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader: Option<Value>,
    /// 元数据快照
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
}

/// 2.x 的属性位（`tree.py:65-92`）。
mod bit {
    pub const VIDEO: u64 = 1 << 0;
    pub const BANGUMI: u64 = 1 << 1;
    pub const CHEESE: u64 = 1 << 2;
    pub const WEEKLY: u64 = 1 << 3;
    pub const COLLECTION_LIST: u64 = 1 << 4;
    pub const SPACE: u64 = 1 << 5;
    pub const FAVLIST: u64 = 1 << 6;
    pub const NEED_PARSE: u64 = 1 << 7;
    pub const NORMAL: u64 = 1 << 8;
    pub const PART: u64 = 1 << 9;
    pub const COLLECTION: u64 = 1 << 10;
    pub const INTERACTIVE: u64 = 1 << 11;
    pub const AS_SINGLE: u64 = 1 << 12;
    pub const WATCH_LATER: u64 = 1 << 13;
    pub const HISTORY: u64 = 1 << 14;
    pub const TREE_NODE: u64 = 1 << 15;
    pub const AUDIO: u64 = 1 << 16;
    pub const FAV_MULTI: u64 = 1 << 17;
    pub const LESSON: u64 = 1 << 18;
    pub const KNOWN: u64 = (1 << 19) - 1;
}

/// 2.x 属性位中的来源与状态标记，与规范化树中 `flags` 的名称一一对应。
const FLAG_BITS: [(u64, &str); 10] = [
    (bit::WEEKLY, "weekly"),
    (bit::COLLECTION_LIST, "collection_list"),
    (bit::SPACE, "space"),
    (bit::FAVLIST, "favlist"),
    (bit::NEED_PARSE, "unresolved"),
    (bit::COLLECTION, "in_collection"),
    (bit::AS_SINGLE, "as_single_video"),
    (bit::WATCH_LATER, "watch_later"),
    (bit::HISTORY, "history"),
    (bit::FAV_MULTI, "fav_multi_part"),
];

fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 分组标签（2.x 写在 `number` 中的界面文案）→ 分组种类。类别名（"User Uploads""Anime"等）都是来源根。
fn group_kind(label: &str) -> &'static str {
    match label {
        "合集" => "collection",
        "章节" => "section",
        "分P" => "multi_part",
        // 互动视频来源的根就是剧情图：2.x 用类别名（INTERACTIVE_VIDEO 的界面文案）作为根的 number
        "互动视频" | "Interactive Video" => "interactive",
        _ => "root",
    }
}

fn content_of(attr: u64) -> Result<&'static str, String> {
    let kinds = [
        (bit::VIDEO, "video"),
        (bit::BANGUMI, "bangumi"),
        (bit::CHEESE, "cheese"),
        (bit::AUDIO, "audio"),
        (bit::LESSON, "lesson"),
    ];
    let hit: Vec<&str> = kinds
        .iter()
        .filter(|(b, _)| attr & b != 0)
        .map(|(_, n)| *n)
        .collect();
    match hit.as_slice() {
        [one] => Ok(one),
        _ => Err(format!("属性位 {attr} 的内容类型不唯一：{hit:?}")),
    }
}

fn shape_of(attr: u64) -> &'static str {
    if attr & bit::INTERACTIVE != 0 {
        "interactive"
    } else if attr & bit::PART != 0 {
        "part"
    } else if attr & bit::NORMAL != 0 {
        "normal"
    } else {
        ""
    }
}

fn v2_node(n: &Value, meta: &Value) -> Result<NormNode, String> {
    let attr = u(n, "attribute");
    if attr & !bit::KNOWN != 0 {
        return Err(format!("未知的属性位：{attr}"));
    }
    let children = n
        .get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if attr & bit::TREE_NODE != 0 {
        let label = n
            .get("number")
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
            .unwrap_or_default();
        return Ok(NormNode::Group {
            kind: group_kind(&label).to_owned(),
            title: s(n, "title"),
            children: children
                .iter()
                .map(|c| v2_node(c, meta))
                .collect::<Result<_, _>>()?,
        });
    }
    if !children.is_empty() {
        return Err(format!("条目节点 {} 下有子节点", s(n, "title")));
    }
    let titles = n
        .get("related_titles")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect()
        })
        .unwrap_or_default();
    let mut flags: Vec<String> = FLAG_BITS
        .iter()
        .filter(|(b, _)| attr & b != 0)
        .map(|(_, f)| (*f).to_owned())
        .collect();
    flags.sort();
    let eid = s(n, "episode_id");
    Ok(NormNode::Item(Box::new(NormItem {
        order: u(n, "number"),
        title: s(n, "title"),
        aid: u(n, "aid"),
        bvid: s(n, "bvid"),
        cid: u(n, "cid"),
        ep_id: u(n, "ep_id"),
        sid: u(n, "sid"),
        duration: u(n, "duration"),
        pubtime: i(n, "pubtime"),
        favtime: i(n, "favtime"),
        viewtime: i(n, "viewtime"),
        cover: s(n, "cover"),
        badge: s(n, "badge"),
        episode_number: u(n, "episode_number"),
        part_number: u(n, "part_number"),
        episode_plot: s(n, "episode_plot"),
        url: s(n, "url"),
        titles,
        content: content_of(attr)?.to_owned(),
        shape: shape_of(attr).to_owned(),
        flags,
        uploader: n.get("uploader_info").cloned(),
        meta: (!eid.is_empty()).then(|| meta.get(&eid).cloned()).flatten(),
    })))
}

/// 2.x 黄金样例（`fixtures/golden/parse/*.json` 的 `output`）→ 规范化树。
///
/// # Errors
///
/// 遇到未知的属性位、内容类型不唯一、条目下有子节点等无法归类的情况时返回错误（不静默归类，P2 清单第 5 项）。
pub fn from_v2(output: &Value) -> Result<NormTree, String> {
    let errors = output
        .get("errors")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let target = output
        .get("current")
        .and_then(Value::as_array)
        .and_then(|a| match a.as_slice() {
            [Value::String(k), Value::Number(n)] => n.as_u64().map(|n| (k.clone(), n)),
            _ => None,
        });
    let meta = output.get("episode_data").cloned().unwrap_or(Value::Null);
    let root = match output.get("tree") {
        Some(t) if !t.is_null() => {
            // 2.x 的树有一个不可见的根（attribute 为 0），来源的根分组是它唯一的子节点
            let kids = t
                .get("children")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            match kids.as_slice() {
                [only] => Some(v2_node(only, &meta)?),
                [] => None,
                _ => return Err(format!("不可见的根下有 {} 个子节点", kids.len())),
            }
        }
        _ => None,
    };
    Ok(NormTree {
        version: NORM_VERSION,
        link_kind: s(output, "parser_type"),
        error: (errors > 0).then(|| "failed".to_owned()),
        title: s(output, "title"),
        category: output
            .get("category")
            .and_then(Value::as_str)
            .map(str::to_owned),
        page: u(output, "pn"),
        target,
        redirects: output
            .get("redirects")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        root,
    })
}

/// 3.x 的解析结果 → 规范化树。
#[allow(clippy::too_many_lines)] // 逐字段映射，拆开反而不易与 NormItem 对照
pub fn from_v3(src: &bili23_domain::ParsedSource) -> NormTree {
    use bili23_domain::{
        ContentKind, NodeKind, ParsedGroup, ParsedNode, Shape, SourceKind, TargetKey,
    };
    fn group_name(k: NodeKind) -> &'static str {
        match k {
            NodeKind::Root | NodeKind::Item => "root",
            NodeKind::Collection => "collection",
            NodeKind::Section => "section",
            NodeKind::MultiPart => "multi_part",
            NodeKind::InteractiveGraph => "interactive",
        }
    }
    fn node(g: &ParsedGroup, metas: &[Value]) -> NormNode {
        NormNode::Group {
            kind: group_name(g.kind).to_owned(),
            title: g.title.clone(),
            children: g
                .children
                .iter()
                .map(|c| match c {
                    ParsedNode::Group(g) => node(g, metas),
                    ParsedNode::Item(it) => NormNode::Item(Box::new(item(it, metas))),
                })
                .collect(),
        }
    }
    fn item(it: &bili23_domain::ParsedItem, metas: &[Value]) -> NormItem {
        let mut flags: Vec<String> = Vec::new();
        let source = match it.source {
            Some(SourceKind::Space) => Some("space"),
            Some(SourceKind::Favlist) => Some("favlist"),
            Some(SourceKind::WatchLater) => Some("watch_later"),
            Some(SourceKind::History) => Some("history"),
            Some(SourceKind::Popular) => Some("weekly"),
            Some(SourceKind::CollectionList) => Some("collection_list"),
            Some(SourceKind::Direct | SourceKind::AudioMenu) | None => None,
        };
        flags.extend(source.map(str::to_owned));
        for (on, name) in [
            (it.in_collection, "in_collection"),
            (it.unresolved, "unresolved"),
            (it.as_single_video, "as_single_video"),
            (it.fav_multi_part, "fav_multi_part"),
        ] {
            if on {
                flags.push(name.to_owned());
            }
        }
        flags.sort();
        NormItem {
            order: it.order,
            title: it.title.clone(),
            aid: it.aid,
            bvid: it.bvid.clone(),
            cid: it.cid,
            ep_id: it.ep_id,
            sid: it.sid,
            duration: it.duration,
            pubtime: it.pubtime,
            favtime: it.favtime,
            viewtime: it.viewtime,
            cover: it.cover.clone(),
            badge: it.badge.clone(),
            episode_number: it.episode_number,
            part_number: it.part_number,
            episode_plot: it.episode_plot.clone(),
            url: it.url.clone(),
            titles: it.titles.clone(),
            content: match it.content {
                ContentKind::Ugc => "video",
                ContentKind::Pgc => "bangumi",
                ContentKind::Cheese => "cheese",
                ContentKind::Audio => "audio",
                ContentKind::Lesson => "lesson",
            }
            .to_owned(),
            shape: match it.shape {
                Some(Shape::Single) => "normal",
                Some(Shape::Part) => "part",
                Some(Shape::InteractiveNode) => "interactive",
                None => "",
            }
            .to_owned(),
            flags,
            uploader: it
                .uploader
                .as_ref()
                .map(|u| serde_json::json!({"uploader": u.name, "uploader_uid": u.uid})),
            // `collection` 是 3.x 为媒体库新增的键，2.x 没有
            meta: it.meta.and_then(|i| metas.get(i).cloned()).map(|mut m| {
                if let Some(o) = m.as_object_mut() {
                    o.remove("collection");
                }
                m
            }),
        }
    }
    NormTree {
        version: NORM_VERSION,
        link_kind: src.link_kind.as_str().to_owned(),
        error: None,
        title: src.title.clone(),
        category: Some(src.category.clone()),
        page: u64::from(src.page),
        // 2.x 的 `("bvid", "BV…")` 不是数字，`from_v2` 同样记为没有目标
        target: src.target.as_ref().and_then(|t| match t {
            TargetKey::Cid(n) => Some(("cid".to_owned(), *n)),
            TargetKey::EpId(n) => Some(("ep_id".to_owned(), *n)),
            TargetKey::SectionId(n) => Some(("section_id".to_owned(), *n)),
            TargetKey::Bvid(_) => None,
        }),
        redirects: src.redirects.clone(),
        root: Some(node(&src.root, &src.metas)),
    }
}

/// 3.x 解析失败时的规范化树（只比"失败"这一点，2.x 的错误类别与 3.x 的错误码不做逐字比对）。
pub fn failed(link_kind: &str) -> NormTree {
    NormTree {
        version: NORM_VERSION,
        link_kind: link_kind.to_owned(),
        error: Some("failed".to_owned()),
        title: String::new(),
        category: None,
        page: 1,
        target: None,
        redirects: Vec::new(),
        root: None,
    }
}

/// 一处差异。
#[derive(Debug, Clone, PartialEq)]
pub struct NormDiff {
    /// 路径，例如 `root.children[3].title`
    pub path: String,
    /// 2.x 一侧
    pub left: Value,
    /// 3.x 一侧
    pub right: Value,
}

impl std::fmt::Display for NormDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: 2.x = {}，3.x = {}",
            self.path, self.left, self.right
        )
    }
}

fn diff_value(path: &str, left: &Value, right: &Value, out: &mut Vec<NormDiff>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match (left, right) {
        (Value::Object(lm), Value::Object(rm)) => {
            let keys: std::collections::BTreeSet<&String> = lm.keys().chain(rm.keys()).collect();
            for k in keys {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                diff_value(
                    &p,
                    lm.get(k).unwrap_or(&Value::Null),
                    rm.get(k).unwrap_or(&Value::Null),
                    out,
                    limit,
                );
            }
        }
        (Value::Array(la), Value::Array(ra)) => {
            if la.len() != ra.len() {
                out.push(NormDiff {
                    path: format!("{path}.len"),
                    left: Value::from(la.len()),
                    right: Value::from(ra.len()),
                });
            }
            for (idx, (lv, rv)) in la.iter().zip(ra).enumerate() {
                diff_value(&format!("{path}[{idx}]"), lv, rv, out, limit);
            }
        }
        _ if left != right => out.push(NormDiff {
            path: path.to_owned(),
            left: left.clone(),
            right: right.clone(),
        }),
        _ => {}
    }
}

/// 结构化比对，最多返回 `limit` 处差异。
pub fn diff(v2: &NormTree, v3: &NormTree, limit: usize) -> Vec<NormDiff> {
    let a = serde_json::to_value(v2).unwrap_or(Value::Null);
    let b = serde_json::to_value(v3).unwrap_or(Value::Null);
    let mut out = Vec::new();
    diff_value("", &a, &b, &mut out, limit);
    out
}

/// 遍历全部条目（深度优先，按出现顺序）。
pub fn items(tree: &NormTree) -> Vec<&NormItem> {
    fn walk<'a>(n: &'a NormNode, out: &mut Vec<&'a NormItem>) {
        match n {
            NormNode::Group { children, .. } => children.iter().for_each(|c| walk(c, out)),
            NormNode::Item(it) => out.push(it),
        }
    }
    let mut out = Vec::new();
    if let Some(r) = &tree.root {
        walk(r, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(attr: u64, extra: Value) -> Value {
        let mut v = json!({"attribute": attr, "title": "t", "number": 1, "children": [], "episode_id": "E1",
            "related_titles": {"section_title": "正片"}});
        if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
            m.extend(e);
        }
        v
    }

    #[test]
    fn converts_groups_items_and_flags() {
        let out = json!({
            "parser_type": "video", "title": "T", "category": "USER_UPLOADS", "pn": 1, "errors": [],
            "redirects": ["https://www.bilibili.com/x"], "current": ["cid", 5],
            "episode_data": {"E1": {"description": "d"}},
            "tree": {"attribute": 0, "children": [
                {"attribute": 32768, "number": "合集", "title": "C", "children": [
                    {"attribute": 32768, "number": "章节", "title": "S", "children": [item(1025, json!({"cid": 5}))]},
                    item(193, json!({"episode_id": ""}))
                ]}
            ]}
        });
        let t = from_v2(&out).unwrap();
        assert_eq!(t.target, Some(("cid".into(), 5)));
        assert_eq!(t.redirects.len(), 1);
        let NormNode::Group { kind, children, .. } = t.root.as_ref().unwrap() else {
            panic!()
        };
        assert_eq!(kind, "collection");
        assert!(matches!(&children[0], NormNode::Group { kind, .. } if kind == "section"));
        let all = items(&t);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].content, "video");
        assert_eq!(all[0].shape, "");
        assert_eq!(all[0].flags, ["in_collection"]);
        assert_eq!(all[0].meta, Some(json!({"description": "d"})));
        assert_eq!(all[1].flags, ["favlist", "unresolved"]);
        assert_eq!(all[1].meta, None);
        assert!(diff(&t, &t, 10).is_empty());
        let mut t2 = t.clone();
        t2.title = "X".into();
        let d = diff(&t, &t2, 10);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].path, "title");
        assert!(d[0].to_string().contains("2.x = \"T\""));
    }

    #[test]
    fn rejects_unknown_shapes() {
        let bad_bit = json!({"tree": {"attribute": 0, "children": [item(1 << 20, json!({}))]}});
        assert!(from_v2(&bad_bit).is_err());
        let two_contents = json!({"tree": {"attribute": 0, "children": [item(3, json!({}))]}});
        assert!(from_v2(&two_contents).is_err());
        let item_with_child = json!({"tree": {"attribute": 0, "children": [item(1, json!({"children": [item(1, json!({}))]}))]}});
        assert!(from_v2(&item_with_child).is_err());
        let two_roots =
            json!({"tree": {"attribute": 0, "children": [item(1, json!({})), item(1, json!({}))]}});
        assert!(from_v2(&two_roots).is_err());
        let failed =
            from_v2(&json!({"parser_type": "lesson", "errors": [{"kind": "None"}], "tree": null}))
                .unwrap();
        assert_eq!(failed.error.as_deref(), Some("failed"));
        assert!(failed.root.is_none() && items(&failed).is_empty());
        let empty = from_v2(&json!({"tree": {"attribute": 0, "children": []}})).unwrap();
        assert!(empty.root.is_none());
    }

    #[test]
    fn diff_arrays_and_limit() {
        let mut a = from_v2(&json!({"tree": {"attribute": 0, "children": [
            {"attribute": 32768, "number": "Anime", "title": "R", "children": [item(2, json!({})), item(2, json!({}))]}]}}))
        .unwrap();
        let b = a.clone();
        if let Some(NormNode::Group { children, .. }) = &mut a.root {
            children.pop();
        }
        let d = diff(&a, &b, 10);
        assert_eq!(d[0].path, "root.children.len");
        assert_eq!(diff(&a, &b, 0).len(), 0);
        assert_eq!(group_kind("分P"), "multi_part");
        assert_eq!(group_kind("互动视频"), "interactive");
        assert_eq!(group_kind("Interactive Video"), "interactive");
        assert_eq!(shape_of(bit::PART | bit::VIDEO), "part");
        assert_eq!(shape_of(bit::INTERACTIVE), "interactive");
    }
}
