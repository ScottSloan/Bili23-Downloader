//! 事件封套与事件种类（ADR-006 §4、R2 §3）。
//!
//! P1 只定义封套、作用域、种类与分类；各事件的 payload 在 P2（解析）、P3（任务）按"只增不改"补充，
//! 在此之前 payload 是任意可序列化的值。

use serde::{Deserialize, Serialize};

use crate::content::code_enum;
use crate::ids::{LoginId, OperationId, SessionId, TaskId};

/// 事件封套的 schema 版本。破坏性修改时递增（ADR-006 §8）。
pub const EVENT_SCHEMA_VERSION: u32 = 1;

code_enum! {
    /// 事件种类。字符串是点分 snake 形式（CLI `--jsonl`、JSON-RPC 通知使用这一形式），
    /// Rust 变体是对应的 PascalCase（ADR-006 §4）。
    EventKind {
        /// 会话中新增了一条来源
        SourceAdded => "parse.source_added",
        /// 来源状态变化（加载中、已加载、失败……）
        SourceStateChanged => "parse.source_state_changed",
        /// 来源追加了节点
        NodesAppended => "parse.nodes_appended",
        /// 节点字段更新（例如库内状态、会话内重复标记）
        NodesUpdated => "parse.nodes_updated",
        /// 分页状态变化
        PaginationChanged => "parse.pagination_changed",
        /// 长操作的进度
        OperationProgress => "operation.progress",
        /// 长操作结束
        OperationFinished => "operation.finished",
        /// 批量创建了任务
        TasksCreated => "task.created",
        /// 任务状态迁移
        TaskStateChanged => "task.state_changed",
        /// 任务进度（按 tick 批量）
        TaskProgress => "task.progress",
        /// 任务被取消或移除
        TasksRemoved => "task.removed",
        /// 各状态的任务数
        TaskCountsChanged => "task.counts_changed",
        /// 队列已清空（"全部下载完成"由 core 判定）
        TaskQueueDrained => "task.queue_drained",
        /// 登录状态变化
        AuthStateChanged => "auth.state_changed",
        /// 二维码登录状态变化
        LoginQrStateChanged => "login.qr_state_changed",
        /// 通知（只携带 code + context）
        Notice => "notice",
        /// 通知已从收件箱移除：用户关闭，或原因已经消除（负载 `{"notice_ids": […]}`）。P5 新增
        NoticeDismissed => "notice.dismissed",
        /// 有新版本可用
        UpdateAvailable => "system.update_available",
        /// 配置变化
        ConfigChanged => "config.changed",
        /// 目标条目已定位（草案 01 §5）。P2 新增
        TargetLocated => "parse.target_located",
        /// 目标条目还没加载到（在后续页）。P2 新增
        TargetPending => "parse.target_pending",
        /// 确定找不到目标条目。P2 新增
        TargetUnresolvable => "parse.target_unresolvable",
        /// 会话转为休眠（释放了节点明细）。P2 新增
        SessionDormant => "parse.session_dormant",
        /// 会话已关闭。P2 新增
        SessionClosed => "parse.session_closed",
        /// 订阅落后太多、缓冲区中已没有需要补发的事件，订阅者应重新取快照（P2 清单 Q16）。P2 新增
        Resync => "system.resync",
        /// 媒体库条目或其变体发生变化（草案 03 §10）。P3 新增
        LibraryItemChanged => "library.item_changed",
        /// 文件状态变化。P3 新增
        FileStateChanged => "library.file_state_changed",
        /// 根目录变为可达或不可达。P3 新增
        RootReachabilityChanged => "library.root_reachability_changed",
    }
}

code_enum! {
    /// 事件的四个类别（ADR-006 §4，决定合并与丢弃的规则）。
    EventClass {
        /// 状态迁移类：不丢、不覆盖，允许批量
        State => "state",
        /// 进度类：按 tick 合并为最新值，中间值可丢，最后一个值必须送达
        Progress => "progress",
        /// 聚合值类：可以合并，最后一个值必须送达，并且有对应的快照字段
        Aggregate => "aggregate",
        /// 通知类：不合并，可按 `group_key` 聚合；sticky 通知进入收件箱
        Notification => "notification",
    }
}

impl EventKind {
    /// 所属类别。
    pub const fn class(self) -> EventClass {
        match self {
            Self::OperationProgress | Self::TaskProgress => EventClass::Progress,
            Self::TaskCountsChanged | Self::ConfigChanged | Self::PaginationChanged => {
                EventClass::Aggregate
            }
            Self::Notice | Self::UpdateAvailable | Self::TaskQueueDrained => {
                EventClass::Notification
            }
            Self::SourceAdded
            | Self::SourceStateChanged
            | Self::NodesAppended
            | Self::NodesUpdated
            | Self::OperationFinished
            | Self::TasksCreated
            | Self::TaskStateChanged
            | Self::TasksRemoved
            | Self::AuthStateChanged
            | Self::LoginQrStateChanged
            | Self::NoticeDismissed
            | Self::TargetLocated
            | Self::TargetPending
            | Self::TargetUnresolvable
            | Self::SessionDormant
            | Self::SessionClosed
            | Self::Resync
            | Self::LibraryItemChanged
            | Self::FileStateChanged
            | Self::RootReachabilityChanged => EventClass::State,
        }
    }
}

/// 事件的作用域；订阅时可以按它过滤（例如 GUI 的一个标签页只订阅自己的 `session_id`）。
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct Scope {
    /// 解析会话
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    /// 任务
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// 长操作
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<OperationId>,
    /// 登录尝试
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_id: Option<LoginId>,
}

/// 统一的事件封套：`{ schema_version, seq, ts, scope, kind, payload }`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EventEnvelope<P = serde_json::Value> {
    /// 封套 schema 版本
    pub schema_version: u32,
    /// 流内单调递增的序号：每个解析会话一条流，会话以外的事件共用全局流（ADR-006"P2 落地的细节"）
    pub seq: u64,
    /// 事件时间（UTC）
    #[schemars(with = "String")]
    pub ts: jiff::Timestamp,
    /// 作用域
    pub scope: Scope,
    /// 种类
    pub kind: EventKind,
    /// 负载
    pub payload: P,
}

impl<P> EventEnvelope<P> {
    /// 以当前 schema 版本构造封套。
    pub const fn new(
        seq: u64,
        ts: jiff::Timestamp,
        scope: Scope,
        kind: EventKind,
        payload: P,
    ) -> Self {
        Self {
            schema_version: EVENT_SCHEMA_VERSION,
            seq,
            ts,
            scope,
            kind,
            payload,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_strings_are_dotted_snake() {
        for k in EventKind::ALL {
            let s = k.as_str();
            assert!(
                s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'.'),
                "{s}"
            );
            let _ = k.class();
        }
        assert_eq!(EventKind::TaskStateChanged.as_str(), "task.state_changed");
        assert_eq!(EventKind::TaskProgress.class(), EventClass::Progress);
        assert_eq!(EventKind::TaskCountsChanged.class(), EventClass::Aggregate);
        assert_eq!(EventKind::Notice.class(), EventClass::Notification);
        assert_eq!(EventKind::TasksCreated.class(), EventClass::State);
        assert_eq!(EventClass::from_code("state"), Some(EventClass::State));
    }

    #[test]
    fn envelope_serde() {
        let ts = jiff::Timestamp::from_second(1_772_841_600).unwrap();
        let scope = Scope {
            session_id: Some(SessionId::from_u128(1)),
            ..Scope::default()
        };
        let e = EventEnvelope::new(
            7,
            ts,
            scope,
            EventKind::SourceAdded,
            serde_json::json!({"x": 1}),
        );
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["schema_version"], EVENT_SCHEMA_VERSION);
        assert_eq!(v["kind"], "parse.source_added");
        assert_eq!(v["ts"], "2026-03-07T00:00:00Z");
        assert!(v["scope"].get("task_id").is_none());
        assert_eq!(
            v["scope"]["session_id"],
            "ses_00000000000000000000000000000001"
        );
        assert_eq!(serde_json::from_value::<EventEnvelope>(v).unwrap(), e);
    }
}
