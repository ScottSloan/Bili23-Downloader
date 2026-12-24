//! 通知（ADR-006 §4；R2 §2.1）：没有状态载体、但需要告诉用户的事。
//!
//! 能用状态表达的（任务失败、登录过期）不发通知；命令自己的失败用返回的 `CoreError` 表达。core 只给代码与参数，
//! 文案由前端生成。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::content::code_enum;
use crate::{ErrorCode, NoticeId, Scope};

code_enum! {
    /// 通知的级别。
    NoticeSeverity {
        /// 告知
        Info => "info",
        /// 需要注意，功能受影响但还能用
        Warning => "warning",
        /// 有问题，某项功能不能用
        Error => "error",
    }
}

/// 一条通知（`notice` 事件的负载，也是 `notice.pending` 的条目）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Notice {
    /// ID；同类通知合并时不变
    pub notice_id: NoticeId,
    /// 级别
    pub severity: NoticeSeverity,
    /// 代码
    pub code: ErrorCode,
    /// 结构化参数（脱敏规则与 `CoreError.context` 相同）
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub context: Map<String, Value>,
    /// 作用域
    #[serde(default)]
    pub scope: Scope,
    /// 同类通知的键：收件箱中已有同键的通知时合并成一条，累加 `count`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_key: Option<String>,
    /// 发生的次数
    pub count: u32,
    /// 最近一次发生的时间（UTC 毫秒）
    pub at_ms: i64,
    /// 保留在收件箱中，直到用户关闭或原因消除；为假时是瞬时提示，不进收件箱
    pub sticky: bool,
}
