//! `media.*`：下载选项对话框的画质、音质、编码由 core 按账号实际可播放的档位给出（ADR-000）。

use bili23_domain::{NodeId, SessionId, StreamOptions, StreamPreference};
use tauri::State;

use super::CmdResult;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub async fn media_stream_options(
    core: State<'_, Core>,
    session_id: SessionId,
    node_ids: Vec<NodeId>,
    force: bool,
) -> CmdResult<Vec<StreamOptions>> {
    core.app()?
        .stream_options(session_id, node_ids, force)
        .await
}

/// 配置中的默认选流偏好（对话框的初始值）。
#[tauri::command(rename_all = "snake_case")]
pub fn media_stream_preference(core: State<'_, Core>) -> CmdResult<StreamPreference> {
    Ok(core.app()?.stream_preference())
}
