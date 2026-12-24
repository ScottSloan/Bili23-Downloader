//! 解析会话的对外 DTO（草案 01 §2、§3、§10；ADR-006 `parse.*` 与 `selection.*`）。
//!
//! 会话、来源、节点都带稳定的 ID：条目节点的 `NodeId` 由 `(session_id, source_id, source_key)` 哈希得到，
//! 分组节点由 `(source_id, 分组种类, 标题路径)` 得到（草案 01 §3.3），刷新、翻页、展开之后都保持不变。

use serde::{Deserialize, Serialize};

use crate::content::{Availability, ItemAccess, NodeKind, code_enum};
use crate::error::CoreError;
use crate::ids::{NodeId, OperationId, SessionId, SourceId, TaskId};
use crate::library::ItemStatus;
use crate::link::LinkKind;
use crate::parse::ParsedItem;
use crate::source_key::SourceKey;
use crate::task::TaskState;

code_enum! {
    /// 来源的加载状态（草案 01 §4.3）。
    SourceState {
        /// 等待中（批量解析时排队）
        Pending => "pending",
        /// 加载中
        Loading => "loading",
        /// 已加载（可以继续翻页、刷新）
        Loaded => "loaded",
        /// 失败（见 `error`）
        Failed => "failed",
        /// 因风控暂停（P2 清单 Q5），等待用户手动重试
        Paused => "paused",
    }
}

code_enum! {
    /// 批量解析时来源的展开策略（草案 01 §4.1）。
    ExpandPolicy {
        /// 按接口返回的结构（单链接默认）：例如列出整个合集
        Natural => "natural",
        /// 只保留目标稿件（批量默认），分P稿件保留全部分P（2.22 `21829991`）
        TargetOnly => "target_only",
    }
}

code_enum! {
    /// 快照的投影（草案 01 §7）。
    Projection {
        /// 全部节点（分组 + 条目，深度优先），前端据 `parent_id` / `depth` 还原树
        Tree => "tree",
        /// 只有条目（按 `order`），封面卡片网格用
        Items => "items",
    }
}

code_enum! {
    /// 互动视频剧情图的探查状态（草案 01 §8）。
    ExploreStatus {
        /// 还没有探查
        Unexplored => "unexplored",
        /// 正在探查
        Exploring => "exploring",
        /// 只探查了一部分（取消、出错或到达节点上限）
        Partial => "partial",
        /// 已探查完
        Complete => "complete",
    }
}

/// 互动视频来源的探查情况。刷新界面、恢复会话之后也能看出来源需要探查。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InteractiveState {
    /// 剧情图根分组的节点 ID，探查时传入
    pub node_id: NodeId,
    /// 状态
    pub status: ExploreStatus,
    /// 正在进行的探查，可以取消
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<OperationId>,
}

/// 目标定位的状态（草案 01 §5）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TargetState {
    /// 链接没有指向具体条目
    #[default]
    None,
    /// 还没加载到（在后续页）
    Pending,
    /// 已定位；分P稿件包含它的全部分P
    Located {
        /// 目标节点
        node_ids: Vec<NodeId>,
    },
    /// 确定找不到
    Unresolvable,
}

/// 来源的摘要。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SourceSummary {
    /// 来源 ID
    pub source_id: SourceId,
    /// 用户输入的原始链接
    pub input: String,
    /// 展开短链、活动页后的链接
    pub url: String,
    /// 链接类型（识别失败时为 `None`）
    pub link_kind: Option<LinkKind>,
    /// 正在按哪个关键词搜索这个来源的全部内容（空串为没有搜索）；接口不支持搜索的来源为 `None`。
    /// 换关键词用 `parse.search_url`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_keyword: Option<String>,
    /// 标题
    pub title: String,
    /// 来源类别（2.x 的键，例如 `USER_UPLOADS`）
    pub category: String,
    /// 来源的 UP 主（投稿、番剧等由来源的元数据给出；条目自己带有 UP 主时以条目的为准）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// 状态
    pub state: SourceState,
    /// 失败的原因
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreError>,
    /// 已加载的页码
    pub loaded_pages: Vec<u32>,
    /// 每页条数（分页的来源）
    pub page_size: Option<u32>,
    /// 条目总数（接口提供时）
    pub total_items: Option<u64>,
    /// 是否已加载全部页
    pub exhausted: bool,
    /// 已加载的条目数
    pub item_count: u64,
    /// 目标定位
    pub target: TargetState,
    /// 建议勾选的条目（草案 01 §6：目标定位结果 + 默认策略），由前端在加载完成时应用
    pub suggested: Vec<NodeId>,
    /// 解析中经过的跳转
    pub redirects: Vec<String>,
    /// 互动视频的探查情况；其他来源省略
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive: Option<InteractiveState>,
}

/// 条目节点的内容。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ItemView {
    /// 解析得到的字段
    #[serde(flatten)]
    pub item: ParsedItem,
    /// 业务身份（与媒体库共用）
    pub source_key: Option<SourceKey>,
    /// 可用性（由角标推出，原始角标见 `badge`）
    pub availability: Availability,
    /// 当前账号能不能下载（登录状态变化时以 `parse.nodes_updated` 通知）
    pub access: ItemAccess,
    /// 所在页码
    pub page: u32,
    /// 同一会话中另一个来源也有这个条目（建任务时去重，草案 01 §3.3）
    pub duplicate_in_session: bool,
    /// 库内状态；不在库中、或宿主没有启用条目状态时省略（P5 新增）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_state: Option<ItemLibraryState>,
    /// 没有结束的任务；没有、或宿主没有启用条目状态时省略（P5 新增）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_state: Option<ItemTaskState>,
}

/// 条目的库内状态（草案 03 §6.3）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ItemLibraryState {
    /// 汇总状态。还没有展开的稿件由它的分P得出：分P总数已知且都已下载为 `complete`，否则为 `partial`
    pub status: ItemStatus,
    /// 已有文件的画质代码
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_quality: Option<String>,
    /// 还没有展开的稿件：已完整下载的分P数
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts_complete: Option<u32>,
}

/// 条目对应的没有结束的任务。还没有展开的稿件有多个分P任务时，取进行中的那个。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ItemTaskState {
    /// 任务 ID
    pub task_id: TaskId,
    /// 状态
    pub state: TaskState,
}

/// 快照中的一个节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NodeView {
    /// 节点 ID
    pub node_id: NodeId,
    /// 父节点（来源的根分组没有父节点）
    pub parent_id: Option<NodeId>,
    /// 所属来源
    pub source_id: SourceId,
    /// 深度（根分组为 0）
    pub depth: u32,
    /// 种类
    pub kind: NodeKind,
    /// 标题
    pub title: String,
    /// 分组下的条目数（条目节点为 0）
    pub item_count: u64,
    /// 条目内容（分组节点为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemView>,
}

/// 会话的摘要（`parse.list_sessions`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SessionSummary {
    /// 会话 ID
    pub session_id: SessionId,
    /// 标题
    pub title: String,
    /// 来源数
    pub source_count: usize,
    /// 条目数
    pub item_count: u64,
    /// 是否休眠
    pub dormant: bool,
    /// 当前的事件序号
    pub seq: u64,
}

/// 会话快照（`parse.session_snapshot`；ADR-006"先取快照，再接增量"）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SessionSnapshot {
    /// 会话 ID
    pub session_id: SessionId,
    /// 标题
    pub title: String,
    /// 取快照时的事件序号；订阅时传入它，之后只会收到比它新的事件
    pub seq: u64,
    /// 是否休眠
    pub dormant: bool,
    /// 各来源
    pub sources: Vec<SourceSummary>,
    /// 节点（按投影与区间）
    pub nodes: Vec<NodeView>,
    /// 投影后的节点总数（用于虚拟列表）
    pub total_nodes: usize,
    /// 本次返回的区间起点
    pub range_start: usize,
}

/// 选择表达式展开的结果（`selection.resolve`，草案 01 §6）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SelectionResult {
    /// 选中的条目节点（按快照中的顺序）
    pub node_ids: Vec<NodeId>,
    /// 表达式要求"全部"，但这些来源还有未加载的页：建任务前要先加载完（#489）
    pub needs_loading: Vec<SourceId>,
    /// 选中但尚未展开的条目：建任务前要先二次解析（草案 01 §3.4）
    pub unresolved: Vec<NodeId>,
    /// 用到了媒体库相关的子句，但媒体库还不可用（P3 之前 `not-in-library` 不过滤任何条目）
    pub library_unavailable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_shapes() {
        assert_eq!(
            serde_json::to_value(TargetState::Pending).unwrap(),
            serde_json::json!({"state": "pending"})
        );
        let located = TargetState::Located {
            node_ids: vec![NodeId::from_u128(1)],
        };
        let v = serde_json::to_value(&located).unwrap();
        assert_eq!(v["state"], "located");
        assert_eq!(serde_json::from_value::<TargetState>(v).unwrap(), located);
        assert_eq!(SourceState::Paused.as_str(), "paused");
        assert_eq!(
            ExpandPolicy::from_code("target_only"),
            Some(ExpandPolicy::TargetOnly)
        );
        assert_eq!(Projection::Items.as_str(), "items");
        assert_eq!(TargetState::default(), TargetState::None);
    }
}
