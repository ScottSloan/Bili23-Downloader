//! 命名变量的取值（草案 02 §4；P3 清单第 8、10 项）：把解析会话中的一个条目（连同它所在的分组、来源、元数据快照）
//! 整理成命名引擎需要的变量表，并按草案 02 §4.3 分派命名上下文。
//!
//! 取值来源（优先级从高到低）：
//! 1. 条目本身的字段（标题、ID、时间、集号、分P号、UP 主）；
//! 2. 条目的层级标题 `titles`（parser 已按变量名填好：`collection_title`、`section_title`、`season_title`……）；
//! 3. 元数据快照中与变量同名的键（`season_id`、`season_number`、`favorites_*`、`space_owner*`、`uploader*`……，
//!    快照按来源隔离，#498）；
//! 4. 树上的位置：`index_in_group`、`section_index`、`index_in_section`、`section_count`；
//! 5. 来源标题 `source_title`；
//! 6. 建任务时才有的：`create_time` / `create_ts`、`batch_index`（由调用方传入）。
//!
//! `video_quality`、`video_codec`、`audio_quality` 的求值时机是 `on_stream_selected`，在任务的取流阶段补上（草案 02 §7.2）。
//! 取不到的变量一律不放进表里（即 `None`），不用 0 或空串冒充（草案 02 §2.2）。

use std::collections::{BTreeMap, HashMap, HashSet};

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, NamingContext, NodeId, NodeKind, NodeView, SessionId, Shape,
    SourceKind,
};
use bili23_naming::{DispatchReason, ItemTraits, Value};
use serde_json::Value as Json;

use crate::App;
use crate::session::{Viewer, build_nodes};

/// 一个条目的命名输入。
#[derive(Debug, Clone, PartialEq)]
pub struct NamingInput {
    /// 命名上下文
    pub context: NamingContext,
    /// 分派原因（预览与任务详情中显示"此条目使用了规则 X，原因：番剧"）
    pub reason: DispatchReason,
    /// 变量表（取不到的变量不在表中）
    pub vars: BTreeMap<String, Value>,
    /// 条目的元数据快照（生成 NFO、JSON 元数据时使用）
    pub meta: Option<Json>,
}

fn int(v: u64) -> Option<Value> {
    (v > 0).then(|| Value::Int(i64::try_from(v).unwrap_or(i64::MAX)))
}

fn time(ts: i64) -> Option<Value> {
    (ts > 0)
        .then(|| jiff::Timestamp::from_second(ts).ok())
        .flatten()
        .map(Value::Time)
}

fn put(vars: &mut BTreeMap<String, Value>, name: &str, v: Option<Value>) {
    if let Some(v) = v {
        vars.insert(name.to_owned(), v);
    }
}

/// 元数据快照中的一个键转成变量值：数字 → Int，非空字符串 → Text（形如整数的字符串转成 Int，例如 `space_owner_id`，D21）。
fn from_json(v: &Json) -> Option<Value> {
    match v {
        Json::Number(n) => n.as_i64().filter(|i| *i > 0).map(Value::Int),
        Json::String(s) => match s.trim().parse::<i64>() {
            Ok(i) if i > 0 => Some(Value::Int(i)),
            Ok(_) => None,
            Err(_) => Value::text(s.clone()),
        },
        _ => None,
    }
}

/// 元数据快照中可以直接作为变量的键。
const META_VARS: &[&str] = &[
    "season_id",
    "season_number",
    "favorites_name",
    "favorites_id",
    "favorites_owner",
    "favorites_owner_id",
    "space_owner",
    "space_owner_id",
];

/// 由一个节点及其所在来源的全部节点计算变量表（纯函数，便于测试）。
#[allow(clippy::too_many_lines)] // 一张变量表，逐项对照草案 02 §4
pub fn naming_input(
    nodes: &[NodeView],
    node: NodeId,
    source_title: &str,
    meta: Option<&Json>,
) -> Option<NamingInput> {
    let n = nodes.iter().find(|n| n.node_id == node)?;
    let view = n.item.as_ref()?;
    let it = &view.item;
    let by_id: HashMap<NodeId, &NodeView> = nodes.iter().map(|n| (n.node_id, n)).collect();
    let mut vars = BTreeMap::new();

    // 1. 条目本身
    put(&mut vars, "leaf_title", Value::text(it.title.clone()));
    // 番剧、课堂、会员购课程的 `episode_title` 就是条目标题（R1 E21：由 naming 按内容类型从标题派生，2.x `manager.py:159-160`）。
    // P3 漏了这一项，番剧的默认规则 `{season_title}/{episode_title}` 会把每一集都命名为番剧名（P4 验收中发现）
    if matches!(
        it.content,
        ContentKind::Pgc | ContentKind::Cheese | ContentKind::Lesson
    ) {
        put(&mut vars, "episode_title", Value::text(it.title.clone()));
    }
    put(&mut vars, "order", int(it.order));
    put(&mut vars, "aid", int(it.aid));
    put(&mut vars, "bvid", Value::text(it.bvid.clone()));
    put(&mut vars, "cid", int(it.cid));
    put(&mut vars, "ep_id", int(it.ep_id));
    put(&mut vars, "episode_number", int(it.episode_number));
    // 单P稿件的 `p` 为 None（草案 02 §4.2）：parser 给单P稿件的分P号是 0，分P从 1 开始
    put(&mut vars, "p", int(it.part_number));
    put(&mut vars, "pub_time", time(it.pubtime));
    put(
        &mut vars,
        "pub_ts",
        (it.pubtime > 0).then_some(Value::Int(it.pubtime)),
    );
    put(&mut vars, "fav_time", time(it.favtime));
    put(
        &mut vars,
        "fav_ts",
        (it.favtime > 0).then_some(Value::Int(it.favtime)),
    );
    put(&mut vars, "last_watched_time", time(it.viewtime));
    put(
        &mut vars,
        "last_watched_ts",
        (it.viewtime > 0).then_some(Value::Int(it.viewtime)),
    );
    put(&mut vars, "content_kind", Value::text(it.content.as_str()));
    if let Some(up) = &it.uploader {
        put(&mut vars, "uploader", Value::text(up.name.clone()));
        put(&mut vars, "uploader_uid", int(up.uid));
    }
    if let Some(l) = &it.lesson {
        put(&mut vars, "course_id", int(l.course_id));
        put(&mut vars, "lesson_id", int(l.lesson_id));
        put(&mut vars, "item_id", int(l.item_id));
        put(&mut vars, "lesson_section_id", int(l.section_id));
    }

    // 2. 层级标题
    for (k, v) in &it.titles {
        put(&mut vars, k, Value::text(v.clone()));
    }

    // 3. 元数据快照
    if let Some(m) = meta {
        for k in META_VARS {
            if !vars.contains_key(*k) {
                put(&mut vars, k, m.get(*k).and_then(from_json));
            }
        }
        if !vars.contains_key("uploader") {
            put(&mut vars, "uploader", m.get("uploader").and_then(from_json));
        }
        if !vars.contains_key("uploader_uid") {
            put(
                &mut vars,
                "uploader_uid",
                m.get("uploader_uid").and_then(from_json),
            );
        }
    }

    // 4. 树上的位置
    let parent = n.parent_id.and_then(|p| by_id.get(&p).copied());
    let siblings: Vec<&NodeView> = nodes
        .iter()
        .filter(|x| x.parent_id == n.parent_id && x.kind == NodeKind::Item)
        .collect();
    if let Some(pos) = siblings.iter().position(|x| x.node_id == n.node_id) {
        put(&mut vars, "index_in_group", int(pos as u64 + 1));
        if parent.is_some_and(|p| p.kind == NodeKind::Section) {
            put(&mut vars, "index_in_section", int(pos as u64 + 1));
        }
    }
    // 最近的分节祖先
    let mut cur = parent;
    while let Some(p) = cur {
        if p.kind == NodeKind::Section {
            let secs: Vec<&NodeView> = nodes
                .iter()
                .filter(|x| x.parent_id == p.parent_id && x.kind == NodeKind::Section)
                .collect();
            if let Some(pos) = secs.iter().position(|x| x.node_id == p.node_id) {
                put(&mut vars, "section_index", int(pos as u64 + 1));
            }
            put(&mut vars, "section_count", int(secs.len() as u64));
            // 合集只有一个分节时也提供分节标题（#319）
            if !vars.contains_key("section_title") {
                put(&mut vars, "section_title", Value::text(p.title.clone()));
            }
            break;
        }
        cur = p.parent_id.and_then(|q| by_id.get(&q).copied());
    }

    // 5. 来源标题
    put(
        &mut vars,
        "source_title",
        Value::text(source_title.to_owned()),
    );

    // 分派
    let traits = ItemTraits {
        content_kind: it.content,
        source_kind: it.source.unwrap_or(SourceKind::Direct),
        shape: it.shape.unwrap_or(Shape::Single),
        in_collection: it.in_collection,
    };
    let (context, reason) = bili23_naming::dispatch(&traits);
    // `number` 是别名，由规则选项决定指向哪个变量（草案 02 §4.2），这里不单独给值
    Some(NamingInput {
        context,
        reason,
        vars,
        meta: meta.cloned(),
    })
}

/// 建任务时补上的变量。
pub fn add_create_vars(vars: &mut BTreeMap<String, Value>, created_at_s: i64, batch_index: u64) {
    put(vars, "create_time", time(created_at_s));
    put(
        vars,
        "create_ts",
        (created_at_s > 0).then_some(Value::Int(created_at_s)),
    );
    put(vars, "batch_index", int(batch_index));
}

impl App {
    /// 一个节点的命名输入（`task.create` 与命名预览使用）。
    ///
    /// # Errors
    ///
    /// 会话不存在（`ARG_INVALID`）；节点不存在或不是条目（`ARG_INVALID`）。
    pub fn naming_input(&self, session: SessionId, node: NodeId) -> Result<NamingInput, CoreError> {
        let s = self.session(session)?;
        let sources = s
            .sources
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for e in sources.iter() {
            let nodes = build_nodes(session, e, &HashSet::new(), Viewer::default());
            let Some(n) = nodes.iter().find(|n| n.node_id == node) else {
                continue;
            };
            let meta = n.item.as_ref().and_then(|it| {
                e.pages
                    .get(&it.page)
                    .and_then(|p| it.item.meta.and_then(|i| p.metas.get(i).cloned()))
            });
            let title = e
                .pages
                .values()
                .next()
                .map(|p| p.title.clone())
                .unwrap_or_default();
            return naming_input(&nodes, node, &title, meta.as_ref()).ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "node is not an item")
                    .with("node_id", node.to_string())
            });
        }
        Err(CoreError::new(ErrorCode::ArgInvalid, "no such node").with("node_id", node.to_string()))
    }
}
