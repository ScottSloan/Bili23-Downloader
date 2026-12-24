//! 下载任务的对外类型（ADR-006 §2 `task.*`；P3 执行清单 Q2）。
//!
//! 这里只放 DTO：状态、列表查询与分页。状态机本身（迁移规则、代际计数）在 `bili23-download` 中。

use serde::{Deserialize, Serialize};

use crate::content::{ContentKind, code_enum};
use std::path::PathBuf;

use crate::error::CoreError;
use crate::ids::{NodeId, TaskId};
use crate::library::{DedupAction, DedupPolicy};
use crate::select::StreamPreference;
use crate::stream::StreamSelection;

code_enum! {
    /// 任务状态（P3 清单 Q2）。
    ///
    /// 主路径：`queued` → `resolving` →（`awaiting_decision`）→ `downloading` → `post_processing`
    /// → `registering` → `completed` / `completed_with_warnings`；旁路：`paused`、`failed`、`cancelled`、`skipped`。
    TaskState {
        /// 排队中
        Queued => "queued",
        /// 取流、选流、渲染最终路径、查重（第 2 检查点）
        Resolving => "resolving",
        /// 等待用户回答查重或冲突问题（草案 03 §6.1）
        AwaitingDecision => "awaiting_decision",
        /// 下载中
        Downloading => "downloading",
        /// 已暂停
        Paused => "paused",
        /// 合并、附加内容、写元数据标签
        PostProcessing => "post_processing",
        /// 登记到媒体库
        Registering => "registering",
        /// 已完成
        Completed => "completed",
        /// 已完成，但有附加内容失败（#488：只降级）
        CompletedWithWarnings => "completed_with_warnings",
        /// 失败
        Failed => "failed",
        /// 已取消
        Cancelled => "cancelled",
        /// 查重命中后按策略跳过
        Skipped => "skipped",
    }
}

impl TaskState {
    /// 是否是终态（不会再自动迁移）。
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::CompletedWithWarnings
                | Self::Failed
                | Self::Cancelled
                | Self::Skipped
        )
    }

    /// 是否属于"已完成"列表（下载列表中的"已完成"页签）。
    pub const fn is_finished_ok(self) -> bool {
        matches!(self, Self::Completed | Self::CompletedWithWarnings)
    }
}

code_enum! {
    /// 任务列表的排序键。
    TaskSort {
        /// 创建顺序
        Created => "created",
        /// 完成时间（未完成的任务不出现在按完成时间排序的结果中）
        Completed => "completed",
        /// 标题
        Title => "title",
    }
}

/// `task.list` 的查询（ADR-006 §2；ledger 第 4、5 行：排序、筛选与分页都在库中完成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct TaskListQuery {
    /// 只列出这些状态；为空表示不限
    pub states: Vec<TaskState>,
    /// 标题包含的文字（不区分大小写，按字面匹配）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 排序键
    pub sort: TaskSort,
    /// 是否降序
    pub descending: bool,
    /// 上一页返回的游标；为空表示第一页
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// 每页条数（1～1000）
    pub limit: u32,
}

impl Default for TaskListQuery {
    fn default() -> Self {
        Self {
            states: Vec::new(),
            text: None,
            sort: TaskSort::Created,
            descending: true,
            after: None,
            limit: 100,
        }
    }
}

/// 列表中的一个任务。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskSummary {
    /// 任务 ID
    pub id: TaskId,
    /// 状态
    pub state: TaskState,
    /// 标题快照
    pub title: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 来源键的规范字符串
    pub source_key: String,
    /// 创建时间（Unix 毫秒）
    pub created_at_ms: i64,
    /// 完成时间（Unix 毫秒）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
    /// 总字节数（取流后才知道）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// 已下载字节数
    pub done_bytes: u64,
    /// 最终路径（取流后定下，不含扩展名的基名；P4 起提供）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_path: Option<String>,
    /// 最近一次进入当前状态时的附带信息（与 `TaskTransition::detail` 相同：失败的错误、警告、跳过的原因、
    /// 待回答的查重问题；P4 起提供）。取流之后的各状态（下载中、合并中、入库中、完成、完成有警告）带
    /// `selected`：实际选中的流（[`crate::stream::SelectedStreams`]）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<serde_json::Value>,
    /// 封面地址（建任务时条目的封面快照；没有封面时省略。P5 起提供）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// UP 主（建任务时的快照；番剧、课程等没有 UP 主时省略）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// 时长（秒；未知时省略）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    /// 条目的页面地址（建任务时的快照；用来重新解析、在浏览器中打开）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// `task.list` 的一页结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskPage {
    /// 本页条目
    pub items: Vec<TaskSummary>,
    /// 下一页的游标；为空表示没有更多
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// 一次状态迁移（`task.state_changed` 的载荷，可以批量携带多项；ADR-006 §4"不丢、不覆盖"）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskTransition {
    /// 任务
    pub id: TaskId,
    /// 原状态；新建的任务为 `None`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<TaskState>,
    /// 新状态
    pub to: TaskState,
    /// 附带信息：失败时为 `CoreError`，`completed_with_warnings` 时为警告列表，`awaiting_decision` 时为待回答的问题，
    /// 自动重试排队时为 `{"auto_retry_in_secs": n, "auto_retry_at_ms": t, "attempt": k}`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

/// 一个任务的进度（`task.progress` 的载荷，按 tick 合并后批量推送）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskProgress {
    /// 任务
    pub id: TaskId,
    /// 已下载字节数（全部文件之和）
    pub done: u64,
    /// 总字节数（全部文件之和；还没取到大小的文件不计入）
    pub total: u64,
    /// 最近一个 tick 的速度（字节每秒）
    pub speed_bps: u64,
}

/// 一批操作中被拒绝的任务（`task.pause/resume/cancel/retry/remove/resolve_conflicts` 的结果）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TaskRejection {
    /// 任务
    pub id: TaskId,
    /// 原因（`ARG_INVALID`，`context.state` 为任务当时的状态）
    pub error: CoreError,
}

/// 对一个查重问题的回答（`task.resolve_conflicts` 的输入，草案 03 §6.2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ConflictDecision {
    /// 任务
    pub id: TaskId,
    /// 回答：该情形允许的动作之一（`DedupCase::allowed_actions`，不能是 `ask`）；不允许的动作按跳过处理
    pub choice: DedupAction,
}

/// `task.create` 的选项（下载选项对话框 / CLI 参数）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct CreateOptions {
    /// 输出目录；不设置时用配置 `download.default_dir`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
    /// 选流偏好；不设置时用配置（全部"自动"）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preference: Option<StreamPreference>,
    /// 下载哪几路流；不设置时用配置
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streams: Option<StreamSelection>,
    /// `batch_index` 的起始号（D3；默认 1）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch_start: Option<u64>,
    /// 查重策略；不设置时用配置 `library.dedup`（草案 03 §6.2，P4-11）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup: Option<DedupPolicy>,
    /// 这一次临时改用的命名规则 ID，对所有条目生效；不设置时按命名上下文取配置 `naming.bindings`（P5-04）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub naming_rule: Option<String>,
    /// 非交互（CLI `--non-interactive`、非终端）：查重的"询问"按跳过处理（草案 03 §6.1）
    pub non_interactive: bool,
    /// 附加内容：只覆盖给出的项，其余沿用配置 `extras.*`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extras: Option<ExtrasOverride>,
    /// 是否合并音视频；不设置时用配置 `postprocess.merge`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<bool>,
    /// 同一来源键已有没有结束的任务、而这次的选项不同时：保留旧任务、不新建，列在结果的 `kept` 中
    /// （默认替换旧任务）。不是用户亲手操作的调用方（MCP）用它，避免丢掉已有进度
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_existing: bool,
}

/// `task.create` 对附加内容配置（`extras.*`）的覆盖：`None` 表示沿用配置。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ExtrasOverride {
    /// 弹幕格式（`xml` / `json` / `ass`，可以多选；空表示不下载）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danmaku_formats: Option<Vec<String>>,
    /// 字幕
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<bool>,
    /// 字幕文件格式（`srt` / `ass` / `lrc` / `txt` / `json`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_format: Option<String>,
    /// 只要这些语言的字幕（接口的语言代码）；空表示全部
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_languages: Option<Vec<String>>,
    /// 封面（另存为图片）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<bool>,
    /// 另存的封面格式（`jpg` / `png` / `webp` / `avif`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_format: Option<String>,
    /// NFO
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nfo: Option<bool>,
    /// JSON 元数据
    #[serde(skip_serializing_if = "Option::is_none")]
    pub json_metadata: Option<bool>,
    /// 章节（嵌入主文件）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapters: Option<bool>,
}

/// `task.create` 的结果（W21-c：同一批中来源键相同的节点只建第一个）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreateReport {
    /// 新任务，顺序与去重后的节点顺序相同
    pub tasks: Vec<TaskId>,
    /// 因为与同一批中前面的节点来源键相同而没有建任务的节点
    pub duplicates: Vec<NodeId>,
    /// `tasks` 中复用的已有任务：同一来源键已有没有结束的任务（排队、暂停、失败、等待决定），且这次的选项
    /// （输出目录、流偏好、流选择、附加内容、后处理、查重策略）与它相同时不新建，暂停的继续、失败的重试，沿用断点
    #[serde(default)]
    pub reused: Vec<TaskId>,
    /// 被替换掉的已有任务：同一来源键已有没有结束的任务、但这次的选项不同，旧任务的记录与临时文件已删除，
    /// 按这次的选项新建（新任务在 `tasks` 中）
    #[serde(default)]
    pub replaced: Vec<TaskId>,
    /// 原样保留的已有任务（`keep_existing`）：同一来源键已有没有结束的任务、但这次的选项不同，没有新建，
    /// 也不在 `tasks` 中
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<TaskId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_query_defaults() {
        assert!(TaskState::Completed.is_terminal());
        assert!(TaskState::Skipped.is_terminal());
        assert!(!TaskState::Paused.is_terminal());
        assert!(TaskState::CompletedWithWarnings.is_finished_ok());
        assert!(!TaskState::Failed.is_finished_ok());
        let q: TaskListQuery = serde_json::from_str("{}").unwrap();
        assert_eq!(q, TaskListQuery::default());
        assert_eq!(q.limit, 100);
        let v = serde_json::to_value(TaskListQuery {
            states: vec![TaskState::AwaitingDecision],
            ..TaskListQuery::default()
        })
        .unwrap();
        assert_eq!(v["states"][0], "awaiting_decision");
        assert_eq!(v["sort"], "created");
        assert!(v.get("after").is_none());
    }
}
