//! 解析结果（parser 的输出，P2 清单第 6 项）。
//!
//! 结构与 2.22 的解析树一一对应（必须等价，ADR-001），但把 2.x 的 19 个属性位拆成显式字段
//! （草案 01 §3）：分组的种类、条目的内容类型 / 形态 / 来源类型 / 状态。数值为 0、字符串为空时表示"没有"，与 2.x 一致。
//!
//! 这里还不含 `NodeId`、勾选建议、媒体库状态等会话层的信息：它们由 `bili23-app` 在此基础上补充（草案 01 §3.3、§6）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::content::{ContentKind, ItemFlags, NodeKind, Shape, SourceKind};
use crate::link::LinkKind;

/// 链接指向的目标条目（草案 01 §5）。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "by", content = "id", rename_all = "snake_case")]
pub enum TargetKey {
    /// 投稿：cid
    Cid(u64),
    /// 番剧 / 课堂：`ep_id`
    EpId(u64),
    /// 列表播放页：链接中的稿件（2.x `list.py:120-122`；列表条目没有 cid）
    Bvid(String),
    /// 会员购课程：小节（2.x `episode/lesson.py:140-150`）
    SectionId(u64),
}

/// 分页信息。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PageInfo {
    /// 当前页码，从 1 开始
    pub page: u32,
    /// 每页条数
    pub page_size: u32,
    /// 条目总数（接口提供时）
    pub total: Option<u64>,
}

/// 一条链接的解析结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ParsedSource {
    /// 链接类型（短链、活动页展开后的类型）
    pub link_kind: LinkKind,
    /// 来源标题
    pub title: String,
    /// 来源类别（沿用 2.x 的键，例如 `USER_UPLOADS`、`ANIME`、`PROFILE`）
    pub category: String,
    /// 当前页码（不分页的来源为 1）
    pub page: u32,
    /// 分页信息（不分页的来源为 `None`）
    pub pagination: Option<PageInfo>,
    /// 目标条目
    pub target: Option<TargetKey>,
    /// 解析过程中经过的跳转（稿件跳转到番剧等）
    pub redirects: Vec<String>,
    /// 来源的根分组
    pub root: ParsedGroup,
    /// 元数据快照（稿件级、季级、课程级），由条目按下标引用；**只属于这个来源**（#498）
    pub metas: Vec<Value>,
}

/// 分组节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ParsedGroup {
    /// 种类（不会是 `Item`）
    pub kind: NodeKind,
    /// 标题
    pub title: String,
    /// 子节点
    pub children: Vec<ParsedNode>,
}

/// 节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum ParsedNode {
    /// 分组
    Group(ParsedGroup),
    /// 条目
    Item(Box<ParsedItem>),
}

/// 条目级的 UP 主（歌单等每条作者不同的来源，R1）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Uploader {
    /// 名称
    pub name: String,
    /// uid（未知时为 0）
    pub uid: u64,
}

/// 会员购课程的定位信息（该类课程没有 aid / cid / `ep_id`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LessonIds {
    /// `courseId`
    pub course_id: u64,
    /// `lessonId`
    pub lesson_id: u64,
    /// `itemId`
    pub item_id: u64,
    /// `sectionId`
    pub section_id: u64,
}

/// 可下载的条目。
// 这几个布尔字段对应 2.x 互相独立的属性位（合集、待二次解析、按单个视频下载、收藏夹多P），保持一一对应便于比对
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ParsedItem {
    /// 来源内的全局序号，从 1 开始，跨页、跨章节都不重置（W7-4）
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
    /// 所属合集的 `season_id`（UP 主空间的条目，有意差异 D18；未知时为 0）
    #[serde(default)]
    pub collection_id: u64,
    /// 时长（秒）
    pub duration: u64,
    /// 发布时间
    pub pubtime: i64,
    /// 收藏 / 加入时间
    pub favtime: i64,
    /// 观看时间
    pub viewtime: i64,
    /// 封面地址
    pub cover: String,
    /// 角标原文（只用于展示）
    pub badge: String,
    /// 由接口字段得出的标记（预告、试看、合作、充电专属）；一个条目可以有多个，角标只有一个
    #[serde(default)]
    pub flags: ItemFlags,
    /// 集号（番剧、课堂的正片）
    pub episode_number: u64,
    /// 分P号
    pub part_number: u64,
    /// 剧情 / 副标题
    pub episode_plot: String,
    /// 条目地址
    pub url: String,
    /// 层级标题（`collection_title`、`section_title`、`season_title` 等，与命名变量对应）
    pub titles: BTreeMap<String, String>,
    /// 内容类型
    pub content: ContentKind,
    /// 形态（2.x 有的条目不标形态，例如合集中的稿件）
    pub shape: Option<Shape>,
    /// 来源类型（直接解析的稿件为 `None`）
    pub source: Option<SourceKind>,
    /// 属于合集
    pub in_collection: bool,
    /// 缺少 cid 等信息，需要二次解析（草案 01 §3.4）
    pub unresolved: bool,
    /// 按单个视频下载
    pub as_single_video: bool,
    /// 收藏夹中的多P稿件
    pub fav_multi_part: bool,
    /// 条目级 UP 主
    pub uploader: Option<Uploader>,
    /// 会员购课程的定位信息
    pub lesson: Option<LessonIds>,
    /// 稿件的分P总数（只有收藏夹条目可知，0 表示未知）
    pub page_count: u32,
    /// 引用的元数据快照（`ParsedSource::metas` 的下标）
    pub meta: Option<usize>,
}

// ContentKind 由 code_enum! 宏生成，不能在定义处 derive Default
#[allow(clippy::derivable_impls)]
impl Default for ContentKind {
    fn default() -> Self {
        Self::Ugc
    }
}

impl ParsedGroup {
    /// 新建分组。
    pub fn new(kind: NodeKind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            children: Vec::new(),
        }
    }

    /// 全部条目（深度优先，按出现顺序）。
    pub fn items(&self) -> Vec<&ParsedItem> {
        fn walk<'a>(g: &'a ParsedGroup, out: &mut Vec<&'a ParsedItem>) {
            for c in &g.children {
                match c {
                    ParsedNode::Group(g) => walk(g, out),
                    ParsedNode::Item(it) => out.push(it),
                }
            }
        }
        let mut out = Vec::new();
        walk(self, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_and_items() {
        let mut root = ParsedGroup::new(NodeKind::Collection, "C");
        let mut sec = ParsedGroup::new(NodeKind::Section, "S");
        sec.children.push(ParsedNode::Item(Box::new(ParsedItem {
            order: 1,
            ..ParsedItem::default()
        })));
        root.children.push(ParsedNode::Group(sec));
        root.children.push(ParsedNode::Item(Box::new(ParsedItem {
            order: 2,
            ..ParsedItem::default()
        })));
        assert_eq!(
            root.items().iter().map(|i| i.order).collect::<Vec<_>>(),
            [1, 2]
        );
        let src = ParsedSource {
            link_kind: LinkKind::Video,
            title: "t".into(),
            category: "USER_UPLOADS".into(),
            page: 1,
            pagination: None,
            target: Some(TargetKey::Cid(5)),
            redirects: vec![],
            root,
            metas: vec![],
        };
        let v = serde_json::to_value(&src).unwrap();
        assert_eq!(v["target"], serde_json::json!({"by": "cid", "id": 5}));
        assert_eq!(v["root"]["children"][0]["node"], "group");
        assert_eq!(serde_json::from_value::<ParsedSource>(v).unwrap(), src);
        assert_eq!(ContentKind::default(), ContentKind::Ugc);
    }
}
