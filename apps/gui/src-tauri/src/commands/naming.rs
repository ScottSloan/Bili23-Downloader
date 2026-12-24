//! `naming.*`：变量目录、规则库、绑定、预览与 2.x 规则转换（草案 02 §10）。校验与渲染都在 core。

use bili23_app::naming::{ImportResult, RuleOptions, Template};
use bili23_app::naming_rules::{
    NamingPreview, NodeNaming, RuleBook, RuleDraft, RuleView, VariableView,
};
use bili23_domain::{NamingContext, NodeId, SessionId};
use tauri::State;

use super::CmdResult;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_variables(core: State<'_, Core>) -> CmdResult<Vec<VariableView>> {
    Ok(core.app()?.naming_variables().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_rules(core: State<'_, Core>) -> CmdResult<RuleBook> {
    core.app()?.naming_rules().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_rule_save(core: State<'_, Core>, draft: RuleDraft) -> CmdResult<RuleView> {
    core.app()?.naming_rule_save(draft).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_rule_delete(core: State<'_, Core>, rule_id: String) -> CmdResult<RuleBook> {
    core.app()?.naming_rule_delete(&rule_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_bind(
    core: State<'_, Core>,
    context: NamingContext,
    rule_id: Option<String>,
) -> CmdResult<RuleBook> {
    core.app()?.naming_bind(context, rule_id.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_parse_text(core: State<'_, Core>, text: String) -> CmdResult<Template> {
    core.app()?.naming_parse_text(&text).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_import_v2(core: State<'_, Core>, text: String) -> CmdResult<ImportResult> {
    Ok(core.app()?.naming_import_v2(&text).await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_preview(
    core: State<'_, Core>,
    template: Template,
    options: RuleOptions,
    contexts: Vec<NamingContext>,
) -> CmdResult<NamingPreview> {
    Ok(core
        .app()?
        .naming_preview(&template, options, &contexts)
        .await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn naming_preview_nodes(
    core: State<'_, Core>,
    session_id: SessionId,
    node_ids: Vec<NodeId>,
    rule_id: Option<String>,
) -> CmdResult<Vec<NodeNaming>> {
    core.app()?
        .naming_preview_nodes(session_id, &node_ids, rule_id.as_deref())
        .await
}
