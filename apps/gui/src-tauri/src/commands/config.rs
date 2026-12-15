//! `config.*`：设置页由 `config.schema` 驱动，读写都经 core 校验（ADR-008：最终校验以 core 为准）。

use bili23_domain::ConfigChange;
use serde_json::Value;
use tauri::State;

use super::CmdResult;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub async fn config_get(core: State<'_, Core>, key: Option<String>) -> CmdResult<Value> {
    core.app()?.config_get(key.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_set(
    core: State<'_, Core>,
    key: String,
    value: Value,
) -> CmdResult<ConfigChange> {
    core.app()?.config_set(&key, value).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_reset(core: State<'_, Core>, key: Option<String>) -> CmdResult<ConfigChange> {
    core.app()?.config_reset(key.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_schema(core: State<'_, Core>) -> CmdResult<Value> {
    Ok(core.app()?.config_schema().await)
}

/// 导出配置（TOML 文本，不含凭据）；保存到哪里由前端经文件对话框决定。
#[tauri::command(rename_all = "snake_case")]
pub async fn config_export(core: State<'_, Core>) -> CmdResult<String> {
    Ok(core.app()?.config_export().await)
}
