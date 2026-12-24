//! `config.*`：设置页由 `config.schema` 驱动，读写都经 core 校验（ADR-008：最终校验以 core 为准）。

use bili23_domain::{ConfigChange, ConfigImport, CoreError, ErrorCode};
use serde_json::Value;
use tauri::{AppHandle, State};

use super::CmdResult;
use crate::desktop;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub async fn config_get(core: State<'_, Core>, key: Option<String>) -> CmdResult<Value> {
    core.app()?.config_get(key.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_set(
    app: AppHandle,
    core: State<'_, Core>,
    key: String,
    value: Value,
) -> CmdResult<ConfigChange> {
    let change = core.app()?.config_set(&key, value).await?;
    if key == "ui.language" {
        desktop::language_changed(&app);
    }
    Ok(change)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_reset(
    app: AppHandle,
    core: State<'_, Core>,
    key: Option<String>,
) -> CmdResult<ConfigChange> {
    let change = core.app()?.config_reset(key.as_deref()).await?;
    desktop::language_changed(&app);
    Ok(change)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn config_schema(core: State<'_, Core>) -> CmdResult<Value> {
    Ok(core.app()?.config_schema().await)
}

/// 导出配置（TOML，不含凭据）到 `path`；保存到哪里由前端经文件对话框决定。
#[tauri::command(rename_all = "snake_case")]
pub async fn config_export(core: State<'_, Core>, path: std::path::PathBuf) -> CmdResult<()> {
    let text = core.app()?.config_export().await;
    std::fs::write(&path, text).map_err(|e| {
        CoreError::new(ErrorCode::IoOther, e.to_string())
            .with("path", path.to_string_lossy().into_owned())
    })
}

/// 导入配置：`text` 是前端经文件选择框读到的 TOML 文本。
#[tauri::command(rename_all = "snake_case")]
pub async fn config_import(
    app: AppHandle,
    core: State<'_, Core>,
    text: String,
) -> CmdResult<ConfigImport> {
    let imported = core.app()?.config_import(&text).await?;
    desktop::language_changed(&app);
    Ok(imported)
}

/// 凭据库里有没有代理密码。
#[tauri::command(rename_all = "snake_case")]
pub async fn proxy_password_saved(core: State<'_, Core>) -> CmdResult<bool> {
    core.app()?.proxy_password_saved().await
}

/// 设置代理密码（存进系统凭据库）；`None` 表示清除。
#[tauri::command(rename_all = "snake_case")]
pub async fn proxy_password_set(core: State<'_, Core>, password: Option<String>) -> CmdResult<()> {
    core.app()?.set_proxy_password(password).await
}
