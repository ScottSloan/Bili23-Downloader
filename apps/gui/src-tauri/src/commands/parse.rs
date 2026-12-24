//! `parse.*` 与 `selection.*`（草案 01）：多解析会话，GUI 每个标签页一个会话。
//!
//! 长操作（添加来源、翻页、刷新、展开）立即返回 `OperationId`，进度与结果经事件推送
//! （`parse.source_added`、`parse.nodes_appended`、`parse.operation_finished` 等），前端先取快照再接增量。

use bili23_domain::{
    CoreError, ErrorCode, ExpandPolicy, LinkKind, NodeId, NodeView, OperationId, Projection,
    SelectionResult, SessionId, SessionSnapshot, SessionSummary, SourceId,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use super::CmdResult;
use crate::state::Core;

/// 快照的区间（半开区间 `[start, end)`），虚拟列表按需取数用。
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
pub struct NodeRange {
    pub start: usize,
    pub end: usize,
}

/// `parse.add_sources` 的结果。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AddSourcesResult {
    pub operation_id: OperationId,
    pub source_ids: Vec<SourceId>,
}

/// `parse.node_detail` 的结果。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct NodeDetail {
    pub node: NodeView,
    /// 条目引用的元数据快照（没有时为 `null`）
    pub meta: Option<Value>,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_open_session(
    core: State<'_, Core>,
    title: Option<String>,
    policy: ExpandPolicy,
) -> CmdResult<SessionId> {
    Ok(core.app()?.open_session(title, policy).await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_close_session(core: State<'_, Core>, session_id: SessionId) -> CmdResult<()> {
    core.app()?.close_session(session_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_list_sessions(core: State<'_, Core>) -> CmdResult<Vec<SessionSummary>> {
    Ok(core.app()?.list_sessions().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_cancel_operation(
    core: State<'_, Core>,
    operation_id: OperationId,
) -> CmdResult<bool> {
    Ok(core.app()?.cancel_operation(operation_id).await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_add_sources(
    core: State<'_, Core>,
    session_id: SessionId,
    inputs: Vec<String>,
) -> CmdResult<AddSourcesResult> {
    let (operation_id, source_ids) = core.app()?.add_sources(session_id, inputs).await?;
    Ok(AddSourcesResult {
        operation_id,
        source_ids,
    })
}

/// 在来源的全部内容中搜索：返回带关键词的链接，由前端在新标签页中解析。关键词为空时是完整列表的链接。
/// 只用于 `search_keyword` 有值的来源。
#[tauri::command(rename_all = "snake_case")]
pub fn parse_search_url(link_kind: LinkKind, url: String, keyword: String) -> CmdResult<String> {
    bili23_app::links::search_url(link_kind, &url, &keyword).ok_or_else(|| {
        CoreError::new(ErrorCode::ArgInvalid, "source does not support search").with("field", "url")
    })
}

/// 从一段文字中找出链接与编号（全局搜索用；不发请求）。
#[tauri::command(rename_all = "snake_case")]
pub fn parse_find_links(text: String) -> Vec<String> {
    bili23_app::links::find_links(&text)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_load_page(
    core: State<'_, Core>,
    session_id: SessionId,
    source_id: SourceId,
    page: u32,
) -> CmdResult<OperationId> {
    core.app()?.load_page(session_id, source_id, page).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_load_more(
    core: State<'_, Core>,
    session_id: SessionId,
    source_id: SourceId,
) -> CmdResult<OperationId> {
    core.app()?.load_more(session_id, source_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_load_range(
    core: State<'_, Core>,
    session_id: SessionId,
    source_id: SourceId,
    from: u32,
    to: u32,
) -> CmdResult<OperationId> {
    core.app()?
        .load_range(session_id, source_id, from, to)
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_load_all(
    core: State<'_, Core>,
    session_id: SessionId,
    source_id: SourceId,
    cap: u32,
) -> CmdResult<OperationId> {
    core.app()?.load_all(session_id, source_id, cap).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_refresh(
    core: State<'_, Core>,
    session_id: SessionId,
    source_id: Option<SourceId>,
) -> CmdResult<OperationId> {
    core.app()?.refresh(session_id, source_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_make_dormant(core: State<'_, Core>, session_id: SessionId) -> CmdResult<()> {
    core.app()?.make_dormant(session_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_session_snapshot(
    core: State<'_, Core>,
    session_id: SessionId,
    projection: Projection,
    range: Option<NodeRange>,
) -> CmdResult<SessionSnapshot> {
    core.app()?
        .session_snapshot(session_id, projection, range.map(|r| r.start..r.end))
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_node_detail(
    core: State<'_, Core>,
    session_id: SessionId,
    node_id: NodeId,
) -> CmdResult<NodeDetail> {
    let (node, meta) = core.app()?.node_detail(session_id, node_id).await?;
    Ok(NodeDetail { node, meta })
}

/// 条目的标签（投稿才有），查看详细信息时才取。
#[tauri::command(rename_all = "snake_case")]
pub async fn parse_node_tags(
    core: State<'_, Core>,
    session_id: SessionId,
    node_id: NodeId,
) -> CmdResult<Vec<String>> {
    core.app()?.node_tags(session_id, node_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_resolve_nodes(
    core: State<'_, Core>,
    session_id: SessionId,
    node_ids: Vec<NodeId>,
) -> CmdResult<OperationId> {
    core.app()?.resolve_nodes(session_id, node_ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_source_ids(
    core: State<'_, Core>,
    session_id: SessionId,
) -> CmdResult<Vec<SourceId>> {
    core.app()?.source_ids(session_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn parse_explore_interactive(
    core: State<'_, Core>,
    session_id: SessionId,
    node_id: NodeId,
    budget: Option<usize>,
) -> CmdResult<OperationId> {
    core.app()?
        .explore_interactive(session_id, node_id, budget)
        .await
}

/// `selection.prepare`：展开表达式，并按需加载“全部”涉及的未加载页、二次解析未展开的条目（至多 `load_cap` 页）。
#[tauri::command(rename_all = "snake_case")]
pub async fn selection_prepare(
    core: State<'_, Core>,
    session_id: SessionId,
    expr: String,
    load_cap: u32,
) -> CmdResult<SelectionResult> {
    core.app()?
        .prepare_selection(session_id, &expr, load_cap)
        .await
}

/// `selection.resolve`：只按已加载的节点展开表达式，不发请求。
#[tauri::command(rename_all = "snake_case")]
pub async fn selection_resolve(
    core: State<'_, Core>,
    session_id: SessionId,
    expr: String,
) -> CmdResult<SelectionResult> {
    core.app()?.resolve_selection(session_id, &expr).await
}
