//! `task.*`：建任务、列表（分页在库中完成）、批量操作、回答查重问题。状态与进度经 `task.*` 事件推送。

use std::collections::BTreeMap;

use bili23_domain::{
    ConflictDecision, CreateOptions, CreateReport, NodeId, SessionId, TaskId, TaskListQuery,
    TaskPage, TaskRejection, TaskState, TaskSummary,
};
use tauri::State;

use super::CmdResult;
use crate::state::Core;

/// `task.run`：放开派发并清除风控暂停（412 之后用户点“继续”）。
#[tauri::command(rename_all = "snake_case")]
pub async fn task_run(core: State<'_, Core>) -> CmdResult<()> {
    core.app()?.task_run().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_create(
    core: State<'_, Core>,
    session_id: SessionId,
    node_ids: Vec<NodeId>,
    options: CreateOptions,
) -> CmdResult<CreateReport> {
    core.app()?.task_create(session_id, node_ids, options).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_list(core: State<'_, Core>, query: TaskListQuery) -> CmdResult<TaskPage> {
    core.app()?.task_list(query).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_get(core: State<'_, Core>, id: TaskId) -> CmdResult<Option<TaskSummary>> {
    core.app()?.task_get(id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_counts(core: State<'_, Core>) -> CmdResult<BTreeMap<TaskState, u64>> {
    core.app()?.task_counts().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_pause(core: State<'_, Core>, ids: Vec<TaskId>) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_pause(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_resume(core: State<'_, Core>, ids: Vec<TaskId>) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_resume(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_cancel(core: State<'_, Core>, ids: Vec<TaskId>) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_cancel(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_retry(core: State<'_, Core>, ids: Vec<TaskId>) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_retry(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_keep_streams(
    core: State<'_, Core>,
    ids: Vec<TaskId>,
) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_keep_streams(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_remove(core: State<'_, Core>, ids: Vec<TaskId>) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_remove(ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_resolve_conflicts(
    core: State<'_, Core>,
    decisions: Vec<ConflictDecision>,
) -> CmdResult<Vec<TaskRejection>> {
    core.app()?.task_resolve_conflicts(decisions).await
}

/// 没有配置输出目录时 core 使用的默认目录（系统“下载”目录），下载选项对话框显示用。
#[tauri::command(rename_all = "snake_case")]
pub fn task_default_output_dir(core: State<'_, Core>) -> CmdResult<Option<String>> {
    Ok(core
        .app()?
        .default_output_dir()
        .map(|p| p.display().to_string()))
}
