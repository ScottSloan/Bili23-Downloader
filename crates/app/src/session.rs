//! 解析会话的数据模型（草案 01 §2～§7）。
//!
//! 一个会话（标签页）包含多个来源（批量解析时每条链接一个来源），每个来源保存已加载各页的解析结果。
//! 快照由这些结果即时构造：
//! - 各页的根分组合并成一个，同一位置上 ID 相同的分组合并；
//! - `order` 在来源内全局连续（W7-4）：有每页条数时按 `(页码 - 1) × 每页条数 + 页内序号`，否则按已加载页累计；
//! - 条目节点的 ID 由 `(session_id, source_id, SourceKey)` 哈希得到，分组由 `(source_id, 种类, 标题路径)` 得到，
//!   刷新、翻页、展开之后保持不变；
//! - 目标定位是来源的状态，不随视图重建而丢失（#497 前半）。

use std::collections::{BTreeMap, HashMap, HashSet};

use bili23_api::parse::ParseOptions;
use bili23_api::parse::bangumi::MAIN_SECTION;
use bili23_domain::{
    Availability, ContentKind, CoreError, ExploreStatus, InteractiveState, ItemAccess, ItemView,
    LinkKind, NodeId, NodeKind, NodeView, OperationId, PageInfo, ParsedGroup, ParsedItem,
    ParsedNode, ParsedSource, SessionId, SourceId, SourceKey, SourceState, SourceSummary,
    TargetKey, TargetState,
};

use bili23_store::config::DefaultSelection;

use crate::ids;

/// 条目的 SourceKey（草案 01 §3.3）。投稿缺 aid 时由 BV 号在本地换算；换算不了才用 `bili:ugc:bv:{bvid}`。
pub fn source_key(it: &ParsedItem) -> Option<SourceKey> {
    match it.content {
        ContentKind::Ugc => {
            let aid = if it.aid > 0 {
                Some(it.aid)
            } else {
                bili23_api::bvid::bvid_to_aid(&it.bvid)
            };
            match aid {
                Some(aid) if it.cid > 0 && !it.unresolved => {
                    Some(SourceKey::UgcPart { aid, cid: it.cid })
                }
                Some(aid) => Some(SourceKey::UgcArchive { aid }),
                None if !it.bvid.is_empty() => Some(SourceKey::UgcBvid {
                    bvid: it.bvid.clone(),
                }),
                None => None,
            }
        }
        ContentKind::Pgc => (it.ep_id > 0).then_some(SourceKey::PgcEpisode { ep_id: it.ep_id }),
        ContentKind::Cheese => {
            (it.ep_id > 0).then_some(SourceKey::CheeseEpisode { ep_id: it.ep_id })
        }
        ContentKind::Lesson => {
            it.lesson
                .filter(|l| l.section_id > 0)
                .map(|l| SourceKey::LessonSection {
                    course_id: l.course_id,
                    section_id: l.section_id,
                })
        }
        ContentKind::Audio => (it.sid > 0).then_some(SourceKey::Audio { sid: it.sid }),
    }
}

/// 由角标推出可用性（原始角标只用于展示，草案 01 §3.2）。
pub fn availability(it: &ParsedItem) -> Availability {
    match it.badge.as_str() {
        "付费" | "付费抢先" => Availability::PaidOnly,
        "会员" | "会员专享" | "大会员" | "会员抢先" => Availability::VipOnly,
        "充电专属" => Availability::ChargeOnly,
        "已失效" | "失效" => Availability::Expired,
        _ => Availability::Available,
    }
}

/// 影响条目能否下载的账号状态。没有登录时为默认值。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Viewer {
    /// 已登录
    pub logged_in: bool,
    /// 有效的大会员
    pub vip: bool,
}

/// 角标推出的可用性对某个账号意味着什么。付费、充电、地区限制看不出账号有没有权限，由服务器取流时判定。
pub fn access(a: Availability, viewer: Viewer) -> ItemAccess {
    let granted = match a {
        Availability::Available | Availability::Unknown => true,
        Availability::Expired => return ItemAccess::Invalid,
        Availability::VipOnly => viewer.vip,
        Availability::NeedsLogin => viewer.logged_in,
        Availability::PaidOnly | Availability::ChargeOnly | Availability::RegionLocked => false,
    };
    if granted {
        ItemAccess::Allowed
    } else {
        ItemAccess::Restricted
    }
}

/// 一个来源。
#[derive(Debug, Clone)]
pub struct SourceEntry {
    /// ID
    pub id: SourceId,
    /// 用户输入
    pub input: String,
    /// 解析选项（不含页码）
    pub opts: ParseOptions,
    /// 链接类型
    pub link_kind: Option<LinkKind>,
    /// 链接本身是否带有 `p=`（不带时，分P稿件的目标指向整个稿件，草案 01 §5）
    pub link_has_page: bool,
    /// 状态
    pub state: SourceState,
    /// 失败原因
    pub error: Option<CoreError>,
    /// 已加载的各页
    pub pages: BTreeMap<u32, ParsedSource>,
    /// 已经展开的条目（未展开节点的 ID → 展开后的条目）
    pub resolved: HashMap<NodeId, Vec<ParsedItem>>,
    /// 展开的条目自己的稿件级元数据（简介、UP 主等；所在页的 `metas` 是列表的）
    pub resolved_metas: HashMap<NodeId, serde_json::Value>,
    /// 休眠前已加载的页码（休眠时 `pages` 被清空）
    pub dormant_pages: Vec<u32>,
    /// 互动视频：可以探查（`parse.explore_interactive`）
    pub interactive: Option<bili23_api::parse::video::Interactive>,
    /// 正在进行的剧情图探查
    pub exploring: Option<OperationId>,
    /// 剧情图已探查完
    pub explored: bool,
}

impl SourceEntry {
    /// 新建（尚未加载）。
    pub fn new(input: &str, opts: ParseOptions) -> Self {
        let recognized = bili23_api::url::recognize(input).ok();
        let link_has_page = matches!(
            recognized.as_ref().map(|r| &r.target),
            Some(bili23_domain::LinkTarget::Video { page: Some(_), .. })
        );
        Self {
            id: ids::source(),
            input: input.to_owned(),
            opts,
            link_kind: recognized.map(|r| r.kind()),
            link_has_page,
            state: SourceState::Pending,
            error: None,
            pages: BTreeMap::new(),
            resolved: HashMap::new(),
            resolved_metas: HashMap::new(),
            dormant_pages: Vec::new(),
            interactive: None,
            exploring: None,
            explored: false,
        }
    }

    fn first(&self) -> Option<&ParsedSource> {
        self.pages.values().next()
    }

    /// 节点的稿件级元数据：所在页列表里的，叠加展开后稿件自己的（分P取所属稿件的）。
    pub fn node_meta(&self, n: &NodeView) -> Option<serde_json::Value> {
        let listed = n.item.as_ref().and_then(|it| {
            self.pages
                .get(&it.page)
                .and_then(|p| it.item.meta.and_then(|i| p.metas.get(i).cloned()))
        });
        let own = self
            .resolved_metas
            .get(&n.node_id)
            .or_else(|| self.resolved_metas.get(&n.parent_id?));
        match (listed, own) {
            (Some(serde_json::Value::Object(mut list)), Some(serde_json::Value::Object(own))) => {
                list.extend(own.clone());
                Some(serde_json::Value::Object(list))
            }
            (listed, own) => own.cloned().or(listed),
        }
    }

    /// 分页信息（取最后加载的一页）。
    pub fn page_info(&self) -> Option<PageInfo> {
        self.pages.values().rev().find_map(|p| p.pagination)
    }

    /// 是否已加载全部页。不分页的来源加载一次即视为全部。
    pub fn exhausted(&self) -> bool {
        match self.page_info() {
            None => !self.pages.is_empty(),
            Some(pi) => match (pi.total, pi.page_size) {
                (Some(total), ps) if ps > 0 => {
                    let pages = total.div_ceil(u64::from(ps)).max(1);
                    self.pages.len() as u64 >= pages
                }
                _ => false,
            },
        }
    }

    /// 下一页的页码（已全部加载时为 `None`）：知道总页数时取第一个还没加载的页（界面可以跳页加载，
    /// 已加载的页不一定连续）；不知道时取已加载的最大页码之后的一页。
    pub fn next_page(&self) -> Option<u32> {
        if self.exhausted() {
            return None;
        }
        if let Some(total) = self.total_pages() {
            return (1..=total).find(|p| !self.pages.contains_key(p));
        }
        Some(self.pages.keys().next_back().map_or(1, |p| p + 1))
    }

    /// 总页数（接口提供总数时）。
    pub fn total_pages(&self) -> Option<u32> {
        let pi = self.page_info()?;
        let total = pi.total?;
        (pi.page_size > 0).then(|| {
            u32::try_from(total.div_ceil(u64::from(pi.page_size)).max(1)).unwrap_or(u32::MAX)
        })
    }
}

/// 快照中节点的中间形式。
struct TNode {
    id: NodeId,
    kind: NodeKind,
    title: String,
    children: Vec<TNode>,
    item: Option<ItemView>,
}

fn kind_name(k: NodeKind) -> &'static str {
    k.as_str()
}

/// 由来源的各页构造节点（深度优先）。`seen_elsewhere` 是会话内其他来源已出现的 SourceKey，
/// `viewer` 决定条目的 `access`。
#[allow(clippy::implicit_hasher)]
pub fn build_nodes(
    session: SessionId,
    src: &SourceEntry,
    seen_elsewhere: &HashSet<SourceKey>,
    viewer: Viewer,
) -> Vec<NodeView> {
    let Some(first) = src.first() else {
        return Vec::new();
    };
    let page_size = src.page_info().map(|p| p.page_size).filter(|p| *p > 0);
    let mut root = TNode {
        id: ids::group_node(
            src.id,
            kind_name(first.root.kind),
            std::slice::from_ref(&first.root.title),
        ),
        kind: first.root.kind,
        title: first.root.title.clone(),
        children: Vec::new(),
        item: None,
    };
    let mut key_counts: HashMap<String, u32> = HashMap::new();
    let mut cumulative = 0u64;
    for (&page, parsed) in &src.pages {
        let offset = page_size.map_or(cumulative, |ps| {
            u64::from(page.saturating_sub(1)) * u64::from(ps)
        });
        let path = vec![first.root.title.clone()];
        let mut ctx = Ctx {
            session,
            src,
            page,
            offset,
            seen_elsewhere,
            viewer,
            key_counts: &mut key_counts,
        };
        for child in &parsed.root.children {
            merge_child(&mut root.children, child, &path, &mut ctx);
        }
        cumulative += parsed.root.items().len() as u64;
    }
    let mut out = Vec::new();
    flatten(&root, None, 0, src.id, &mut out);
    out
}

struct Ctx<'a> {
    session: SessionId,
    src: &'a SourceEntry,
    page: u32,
    offset: u64,
    seen_elsewhere: &'a HashSet<SourceKey>,
    viewer: Viewer,
    key_counts: &'a mut HashMap<String, u32>,
}

fn item_view(it: &ParsedItem, ctx: &mut Ctx<'_>) -> (NodeId, ItemView) {
    let mut it = it.clone();
    it.order += ctx.offset;
    let key = source_key(&it);
    let base = key.as_ref().map_or_else(
        || format!("p{}#{}", ctx.page, it.order),
        ToString::to_string,
    );
    // 同一来源中重复的键（例如互动视频的环）加序号区分
    let n = ctx.key_counts.entry(base.clone()).or_insert(0);
    *n += 1;
    let item_key = if *n == 1 { base } else { format!("{base}#{n}") };
    let id = ids::item_node(ctx.session, ctx.src.id, &item_key);
    let duplicate = key.as_ref().is_some_and(|k| ctx.seen_elsewhere.contains(k));
    let availability = availability(&it);
    let view = ItemView {
        availability,
        access: access(availability, ctx.viewer),
        item: it,
        source_key: key,
        page: ctx.page,
        duplicate_in_session: duplicate,
        library_state: None,
        task_state: None,
    };
    (id, view)
}

fn merge_child(siblings: &mut Vec<TNode>, node: &ParsedNode, path: &[String], ctx: &mut Ctx<'_>) {
    match node {
        ParsedNode::Group(g) => {
            let mut p = path.to_vec();
            p.push(g.title.clone());
            let id = ids::group_node(ctx.src.id, kind_name(g.kind), &p);
            let idx = siblings.iter().position(|s| s.id == id).unwrap_or_else(|| {
                siblings.push(TNode {
                    id,
                    kind: g.kind,
                    title: g.title.clone(),
                    children: Vec::new(),
                    item: None,
                });
                siblings.len() - 1
            });
            for c in &g.children {
                merge_child(&mut siblings[idx].children, c, &p, ctx);
            }
        }
        ParsedNode::Item(it) => {
            let (id, view) = item_view(it, ctx);
            // 已展开的条目：原节点转为分组（多P）或就地替换（单P），ID 不变（草案 01 §3.4）
            if let Some(parts) = ctx.src.resolved.get(&id) {
                let listed = view.item.clone();
                if let [single] = parts.as_slice() {
                    let mut v = view;
                    v.item = ParsedItem {
                        order: v.item.order,
                        ..with_list_fields(single, &listed)
                    };
                    v.source_key = source_key(&v.item);
                    siblings.push(TNode {
                        id,
                        kind: NodeKind::Item,
                        title: v.item.title.clone(),
                        children: Vec::new(),
                        item: Some(v),
                    });
                } else {
                    let mut group = TNode {
                        id,
                        kind: NodeKind::MultiPart,
                        title: view.item.title.clone(),
                        children: Vec::new(),
                        item: None,
                    };
                    for part in parts {
                        let (pid, mut pv) = item_view(part, ctx);
                        pv.item = with_list_fields(&pv.item, &listed);
                        pv.item.order = view.item.order;
                        group.children.push(TNode {
                            id: pid,
                            kind: NodeKind::Item,
                            title: pv.item.title.clone(),
                            children: Vec::new(),
                            item: Some(pv),
                        });
                    }
                    siblings.push(group);
                }
                return;
            }
            siblings.push(TNode {
                id,
                kind: NodeKind::Item,
                title: view.item.title.clone(),
                children: Vec::new(),
                item: Some(view),
            });
        }
    }
}

/// 收藏时间与观看时间只有列表接口（收藏夹、稍后再看、历史记录）逐条给出，稿件详情里没有：
/// 展开时沿用外层条目的，只补 0 值，分P共用（2.x #582，ledger 第 33 行）。标记同样：合作稿件只有空间的列表给出。
fn with_list_fields(part: &ParsedItem, listed: &ParsedItem) -> ParsedItem {
    let or = |own: i64, outer: i64| if own == 0 { outer } else { own };
    ParsedItem {
        favtime: or(part.favtime, listed.favtime),
        viewtime: or(part.viewtime, listed.viewtime),
        flags: part.flags | listed.flags,
        ..part.clone()
    }
}

fn count_items(n: &TNode) -> u64 {
    if n.item.is_some() {
        1
    } else {
        n.children.iter().map(count_items).sum()
    }
}

fn flatten(
    n: &TNode,
    parent: Option<NodeId>,
    depth: u32,
    source: SourceId,
    out: &mut Vec<NodeView>,
) {
    out.push(NodeView {
        node_id: n.id,
        parent_id: parent,
        source_id: source,
        depth,
        kind: n.kind,
        title: n.title.clone(),
        item_count: if n.item.is_some() { 0 } else { count_items(n) },
        item: n.item.clone(),
    });
    for c in &n.children {
        flatten(c, Some(n.id), depth + 1, source, out);
    }
}

/// 目标定位（草案 01 §5）。
pub fn locate(src: &SourceEntry, nodes: &[NodeView]) -> TargetState {
    let Some(target) = src.first().and_then(|p| p.target.clone()) else {
        return TargetState::None;
    };
    let items = || {
        nodes
            .iter()
            .filter_map(|n| n.item.as_ref().map(|it| (n.node_id, it)))
    };
    let hit: Vec<(NodeId, &ItemView)> = items()
        .filter(|(_, it)| match &target {
            TargetKey::Cid(c) => it.item.cid == *c,
            TargetKey::EpId(e) => it.item.ep_id == *e,
            TargetKey::Bvid(b) => it.item.bvid == *b,
            TargetKey::SectionId(sid) => it.item.lesson.is_some_and(|l| l.section_id == *sid),
        })
        .collect();
    if hit.is_empty() {
        return if src.exhausted() {
            TargetState::Unresolvable
        } else {
            TargetState::Pending
        };
    }
    // 链接不带 p= 时，分P稿件的目标指向整个稿件（全部分P）；按 bvid 定位时同样包含全部分P
    let whole = matches!(target, TargetKey::Cid(_) | TargetKey::Bvid(_)) && !src.link_has_page;
    let node_ids = if whole {
        let bvids: HashSet<&str> = hit
            .iter()
            .map(|(_, it)| it.item.bvid.as_str())
            .filter(|b| !b.is_empty())
            .collect();
        items()
            .filter(|(_, it)| bvids.contains(it.item.bvid.as_str()))
            .map(|(id, _)| id)
            .collect()
    } else {
        hit.iter().map(|(id, _)| *id).collect()
    };
    TargetState::Located { node_ids }
}

/// 番剧的花絮、PV 等：不在"正片"章节里的条目。其他内容没有这个区分。
fn is_extra(n: &NodeView, by_id: &HashMap<NodeId, &NodeView>) -> bool {
    if n.item
        .as_ref()
        .is_none_or(|it| it.item.content != ContentKind::Pgc)
    {
        return false;
    }
    let mut at = n.parent_id;
    while let Some(p) = at.and_then(|id| by_id.get(&id)) {
        if p.title == MAIN_SECTION {
            return false;
        }
        at = p.parent_id;
    }
    true
}

/// 建议的默认勾选（草案 01 §6 第 1 条；策略来自 `parse.default_selection`）。
fn suggest(target: &TargetState, nodes: &[NodeView], mode: DefaultSelection) -> Vec<NodeId> {
    let items = || nodes.iter().filter(|n| n.item.is_some());
    match mode {
        DefaultSelection::None => Vec::new(),
        DefaultSelection::All => items().map(|n| n.node_id).collect(),
        DefaultSelection::Main => {
            let by_id: HashMap<NodeId, &NodeView> = nodes.iter().map(|n| (n.node_id, n)).collect();
            items()
                .filter(|n| !is_extra(n, &by_id))
                .map(|n| n.node_id)
                .collect()
        }
        DefaultSelection::Target => match target {
            TargetState::Located { node_ids } => node_ids.clone(),
            TargetState::None => items().map(|n| n.node_id).collect(),
            TargetState::Pending | TargetState::Unresolvable => Vec::new(),
        },
    }
}

/// 互动视频的探查情况。没有加载（休眠）时不知道根分组，为 `None`。
fn interactive_state(src: &SourceEntry, nodes: &[NodeView]) -> Option<InteractiveState> {
    let root = nodes
        .first()
        .filter(|n| n.kind == NodeKind::InteractiveGraph)?;
    let status = if src.exploring.is_some() {
        ExploreStatus::Exploring
    } else if src.explored {
        ExploreStatus::Complete
    } else if root.item_count > 0 {
        ExploreStatus::Partial
    } else {
        ExploreStatus::Unexplored
    };
    Some(InteractiveState {
        node_id: root.node_id,
        status,
        operation_id: src.exploring,
    })
}

/// 来源摘要。
pub fn summary(src: &SourceEntry, nodes: &[NodeView], mode: DefaultSelection) -> SourceSummary {
    let first = src.first();
    let target = locate(src, nodes);
    let suggested = suggest(&target, nodes, mode);
    let pi = src.page_info();
    let mut loaded_pages: Vec<u32> = src.pages.keys().copied().collect();
    if loaded_pages.is_empty() {
        loaded_pages.clone_from(&src.dormant_pages);
    }
    let link_kind = first.map(|p| p.link_kind).or(src.link_kind);
    SourceSummary {
        source_id: src.id,
        input: src.input.clone(),
        url: src.input.clone(),
        link_kind,
        search_keyword: link_kind
            .and_then(|k| bili23_api::parse::flat::search_keyword(k, &src.input)),
        title: first.map(|p| p.title.clone()).unwrap_or_default(),
        category: first.map(|p| p.category.clone()).unwrap_or_default(),
        uploader: first
            .and_then(|p| p.metas.first()?.get("uploader")?.as_str())
            .filter(|u| !u.is_empty())
            .map(str::to_owned),
        state: src.state,
        error: src.error.clone(),
        loaded_pages,
        page_size: pi.map(|p| p.page_size),
        total_items: pi.and_then(|p| p.total),
        exhausted: src.exhausted(),
        item_count: nodes.iter().filter(|n| n.item.is_some()).count() as u64,
        target,
        suggested,
        redirects: first.map(|p| p.redirects.clone()).unwrap_or_default(),
        interactive: interactive_state(src, nodes),
    }
}

/// 一个解析结果中的全部条目所在的分组（批量模式下用来判断"空分组"）。
pub fn is_empty_group(g: &ParsedGroup) -> bool {
    g.items().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_domain::{ItemFlags, LessonIds};

    fn item(order: u64, aid: u64, cid: u64) -> ParsedNode {
        ParsedNode::Item(Box::new(ParsedItem {
            order,
            aid,
            cid,
            bvid: format!("BV{aid}"),
            title: format!("t{order}"),
            ..ParsedItem::default()
        }))
    }

    fn page(n: u32, items: Vec<ParsedNode>, total: Option<u64>) -> ParsedSource {
        let mut root = ParsedGroup::new(NodeKind::Root, "R");
        root.children = items;
        ParsedSource {
            link_kind: LinkKind::Space,
            title: "R".into(),
            category: "PROFILE".into(),
            page: n,
            pagination: total.map(|t| PageInfo {
                page: n,
                page_size: 2,
                total: Some(t),
            }),
            target: None,
            redirects: vec![],
            root,
            metas: vec![],
        }
    }

    #[test]
    fn keys_and_availability() {
        let mut it = ParsedItem {
            aid: 1,
            cid: 2,
            ..ParsedItem::default()
        };
        assert_eq!(source_key(&it), Some(SourceKey::UgcPart { aid: 1, cid: 2 }));
        it.unresolved = true;
        assert_eq!(source_key(&it), Some(SourceKey::UgcArchive { aid: 1 }));
        let it = ParsedItem {
            bvid: "BV1GJ411x7h7".into(),
            ..ParsedItem::default()
        };
        assert_eq!(
            source_key(&it),
            Some(SourceKey::UgcArchive { aid: 80_433_022 })
        );
        let it = ParsedItem {
            bvid: "bad".into(),
            ..ParsedItem::default()
        };
        assert_eq!(
            source_key(&it),
            Some(SourceKey::UgcBvid { bvid: "bad".into() })
        );
        assert_eq!(source_key(&ParsedItem::default()), None);
        let pgc = ParsedItem {
            content: ContentKind::Pgc,
            ep_id: 5,
            ..ParsedItem::default()
        };
        assert_eq!(source_key(&pgc), Some(SourceKey::PgcEpisode { ep_id: 5 }));
        let ch = ParsedItem {
            content: ContentKind::Cheese,
            ep_id: 6,
            ..ParsedItem::default()
        };
        assert_eq!(source_key(&ch), Some(SourceKey::CheeseEpisode { ep_id: 6 }));
        let au = ParsedItem {
            content: ContentKind::Audio,
            sid: 7,
            ..ParsedItem::default()
        };
        assert_eq!(source_key(&au), Some(SourceKey::Audio { sid: 7 }));
        let le = ParsedItem {
            content: ContentKind::Lesson,
            lesson: Some(LessonIds {
                course_id: 1,
                lesson_id: 2,
                item_id: 3,
                section_id: 4,
            }),
            ..ParsedItem::default()
        };
        assert_eq!(
            source_key(&le),
            Some(SourceKey::LessonSection {
                course_id: 1,
                section_id: 4
            })
        );
        for (b, a) in [
            ("付费", Availability::PaidOnly),
            ("会员", Availability::VipOnly),
            ("充电专属", Availability::ChargeOnly),
            ("已失效", Availability::Expired),
            ("限免", Availability::Available),
        ] {
            assert_eq!(
                availability(&ParsedItem {
                    badge: b.into(),
                    ..ParsedItem::default()
                }),
                a
            );
        }
    }

    #[test]
    fn pages_merge_with_global_order_and_stable_ids() {
        let ses = ids::session();
        let mut src = SourceEntry::new("https://space.bilibili.com/1", ParseOptions::default());
        src.pages
            .insert(2, page(2, vec![item(1, 30, 3), item(2, 40, 4)], Some(5)));
        let nodes_p2 = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        // 跳页加载后（只有第 2 页），下一页是第一个还没加载的页
        assert_eq!(src.next_page(), Some(1));
        src.pages
            .insert(1, page(1, vec![item(1, 10, 1), item(2, 20, 2)], Some(5)));
        let nodes = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        let orders: Vec<u64> = nodes
            .iter()
            .filter_map(|n| n.item.as_ref().map(|i| i.item.order))
            .collect();
        assert_eq!(orders, [1, 2, 3, 4]);
        // 先加载第 2 页时生成的 ID 在加载第 1 页之后不变
        let id_of = |ns: &[NodeView], aid: u64| {
            ns.iter()
                .find(|n| n.item.as_ref().is_some_and(|i| i.item.aid == aid))
                .unwrap()
                .node_id
        };
        assert_eq!(id_of(&nodes_p2, 30), id_of(&nodes, 30));
        assert_eq!(nodes[0].item_count, 4);
        assert_eq!(nodes[1].parent_id, Some(nodes[0].node_id));
        assert!(!src.exhausted());
        assert_eq!(src.next_page(), Some(3));
        assert_eq!(src.total_pages(), Some(3));
        src.pages.insert(3, page(3, vec![item(1, 50, 5)], Some(5)));
        assert!(src.exhausted());
        assert_eq!(src.next_page(), None);
        let s = summary(
            &src,
            &build_nodes(ses, &src, &HashSet::new(), Viewer::default()),
            DefaultSelection::Target,
        );
        assert_eq!(
            (s.item_count, s.loaded_pages.len(), s.suggested.len()),
            (5, 3, 5)
        );
        assert_eq!(s.target, TargetState::None);
    }

    #[test]
    fn duplicates_and_resolution() {
        let ses = ids::session();
        let mut src = SourceEntry::new("https://space.bilibili.com/1", ParseOptions::default());
        let mut unresolved = ParsedItem {
            order: 1,
            aid: 10,
            bvid: "BVx".into(),
            title: "u".into(),
            unresolved: true,
            ..ParsedItem::default()
        };
        src.pages.insert(
            1,
            page(
                1,
                vec![
                    ParsedNode::Item(Box::new(unresolved.clone())),
                    item(2, 10, 1),
                ],
                None,
            ),
        );
        let mut elsewhere = HashSet::new();
        elsewhere.insert(SourceKey::UgcPart { aid: 10, cid: 1 });
        let nodes = build_nodes(ses, &src, &elsewhere, Viewer::default());
        let u_id = nodes[1].node_id;
        assert!(nodes[2].item.as_ref().unwrap().duplicate_in_session);
        // 展开为多P：原节点变成分组，ID 不变
        unresolved.unresolved = false;
        let parts = vec![
            ParsedItem {
                cid: 7,
                part_number: 1,
                ..unresolved.clone()
            },
            ParsedItem {
                cid: 8,
                part_number: 2,
                ..unresolved.clone()
            },
        ];
        src.resolved.insert(u_id, parts);
        let nodes = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        assert_eq!(nodes[1].node_id, u_id);
        assert_eq!(nodes[1].kind, NodeKind::MultiPart);
        assert_eq!(nodes[1].item_count, 2);
        // 展开为单P：就地替换
        src.resolved.insert(
            u_id,
            vec![ParsedItem {
                cid: 9,
                ..unresolved
            }],
        );
        let nodes = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        assert_eq!(nodes[1].node_id, u_id);
        assert_eq!(
            nodes[1].item.as_ref().unwrap().source_key,
            Some(SourceKey::UgcPart { aid: 10, cid: 9 })
        );
        assert!(
            build_nodes(
                ses,
                &SourceEntry::new("x", ParseOptions::default()),
                &HashSet::new(),
                Viewer::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn resolved_items_keep_list_times_and_flags() {
        let ses = ids::session();
        let mut src = SourceEntry::new("https://space.bilibili.com/1", ParseOptions::default());
        let listed = ParsedItem {
            order: 1,
            aid: 10,
            bvid: "BVx".into(),
            unresolved: true,
            favtime: 111,
            viewtime: 222,
            flags: ItemFlags::COOPERATION,
            ..ParsedItem::default()
        };
        src.pages
            .insert(1, page(1, vec![ParsedNode::Item(Box::new(listed))], None));
        let id = build_nodes(ses, &src, &HashSet::new(), Viewer::default())[1].node_id;
        let detail = |cid: u64| ParsedItem {
            aid: 10,
            cid,
            flags: ItemFlags::CHARGING,
            ..ParsedItem::default()
        };
        let times = |src: &SourceEntry| -> Vec<(i64, i64)> {
            build_nodes(ses, src, &HashSet::new(), Viewer::default())
                .iter()
                .filter_map(|n| n.item.as_ref().map(|i| (i.item.favtime, i.item.viewtime)))
                .collect()
        };
        // 单P：就地替换
        src.resolved.insert(id, vec![detail(7)]);
        assert_eq!(times(&src), [(111, 222)]);
        // 多P：各分P共用外层的时间；自己有值的不覆盖
        let own = ParsedItem {
            favtime: 5,
            ..detail(8)
        };
        src.resolved.insert(id, vec![detail(7), own]);
        assert_eq!(times(&src), [(111, 222), (5, 222)]);
        assert!(
            build_nodes(ses, &src, &HashSet::new(), Viewer::default())
                .iter()
                .filter_map(|n| n.item.as_ref())
                .all(|i| i.item.flags == ItemFlags::COOPERATION | ItemFlags::CHARGING)
        );
    }

    #[test]
    fn target_location_rules() {
        let ses = ids::session();
        let mut multi = ParsedGroup::new(NodeKind::MultiPart, "M");
        multi.children = vec![item(1, 10, 1), item(2, 10, 2)];
        let mut p = page(1, vec![ParsedNode::Group(multi), item(3, 20, 3)], None);
        p.target = Some(TargetKey::Cid(1));
        // 不带 p=：整个稿件
        let mut src = SourceEntry::new(
            "https://www.bilibili.com/video/BV1GJ411x7h7",
            ParseOptions::default(),
        );
        src.pages.insert(1, p.clone());
        let nodes = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        let TargetState::Located { node_ids } = locate(&src, &nodes) else {
            panic!()
        };
        assert_eq!(node_ids.len(), 2);
        // 带 p=：只有那一P
        let mut src2 = SourceEntry::new(
            "https://www.bilibili.com/video/BV1GJ411x7h7?p=1",
            ParseOptions::default(),
        );
        src2.pages.insert(1, p.clone());
        let nodes2 = build_nodes(ses, &src2, &HashSet::new(), Viewer::default());
        let TargetState::Located { node_ids } = locate(&src2, &nodes2) else {
            panic!()
        };
        assert_eq!(node_ids.len(), 1);
        // 找不到：已全部加载 → 不可定位；还有后续页 → 待定位
        let mut miss = p.clone();
        miss.target = Some(TargetKey::EpId(99));
        let mut src3 = SourceEntry::new("x", ParseOptions::default());
        src3.pages.insert(1, miss.clone());
        assert_eq!(
            locate(
                &src3,
                &build_nodes(ses, &src3, &HashSet::new(), Viewer::default())
            ),
            TargetState::Unresolvable
        );
        miss.pagination = Some(PageInfo {
            page: 1,
            page_size: 3,
            total: Some(9),
        });
        src3.pages.insert(1, miss);
        assert_eq!(
            locate(
                &src3,
                &build_nodes(ses, &src3, &HashSet::new(), Viewer::default())
            ),
            TargetState::Pending
        );
        let s = summary(
            &src3,
            &build_nodes(ses, &src3, &HashSet::new(), Viewer::default()),
            DefaultSelection::Target,
        );
        assert!(s.suggested.is_empty());
        assert!(!is_empty_group(&p.root));
    }

    /// 默认勾选策略（P5-20）：番剧的"正片"只在 `main` 时区分；`target` 与 2.x 之前的行为一致。
    #[test]
    fn default_selection_modes() {
        let ses = crate::ids::session();
        let ep = |id: u64| {
            ParsedNode::Item(Box::new(ParsedItem {
                content: ContentKind::Pgc,
                ep_id: id,
                ..ParsedItem::default()
            }))
        };
        let group = |title: &str, children: Vec<ParsedNode>| {
            ParsedNode::Group(ParsedGroup {
                kind: NodeKind::Section,
                title: title.into(),
                children,
            })
        };
        let mut p = page(1, Vec::new(), None);
        p.root.children = vec![
            group(MAIN_SECTION, vec![ep(1), ep(2)]),
            group("PV", vec![ep(3)]),
        ];
        let mut src = SourceEntry::new("x", ParseOptions::default());
        src.pages.insert(1, p);
        let nodes = build_nodes(ses, &src, &HashSet::new(), Viewer::default());
        let count = |target: &TargetState, mode| suggest(target, &nodes, mode).len();
        let none = TargetState::None;
        assert_eq!(count(&none, DefaultSelection::Target), 3);
        assert_eq!(count(&none, DefaultSelection::Main), 2);
        assert_eq!(count(&none, DefaultSelection::All), 3);
        assert_eq!(count(&none, DefaultSelection::None), 0);
        assert_eq!(count(&TargetState::Pending, DefaultSelection::Target), 0);
        assert_eq!(count(&TargetState::Pending, DefaultSelection::All), 3);
    }

    #[test]
    fn access_depends_on_account() {
        use Availability as A;
        let user = Viewer {
            logged_in: true,
            vip: false,
        };
        let vip = Viewer {
            logged_in: true,
            vip: true,
        };
        let of = |a| [Viewer::default(), user, vip].map(|v| access(a, v).as_str());
        assert_eq!(of(A::Available), ["allowed"; 3]);
        assert_eq!(of(A::Expired), ["invalid"; 3]);
        assert_eq!(of(A::NeedsLogin), ["restricted", "allowed", "allowed"]);
        assert_eq!(of(A::VipOnly), ["restricted", "restricted", "allowed"]);
        // 大会员不等于买过、充过电
        assert_eq!(of(A::PaidOnly), ["restricted"; 3]);
        assert_eq!(of(A::ChargeOnly), ["restricted"; 3]);
    }
}
