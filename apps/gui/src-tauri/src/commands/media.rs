//! `media.*`：下载选项对话框的画质、音质、编码由 core 按账号实际可播放的档位给出（ADR-000）。

use bili23_domain::{NodeId, SessionId, StreamOptions, StreamPreference, SubtitleOption};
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

/// 条目有哪些字幕（下载选项里选择语言）。
#[tauri::command(rename_all = "snake_case")]
pub async fn media_subtitle_options(
    core: State<'_, Core>,
    session_id: SessionId,
    node_id: NodeId,
) -> CmdResult<Vec<SubtitleOption>> {
    core.app()?.subtitle_options(session_id, node_id).await
}

/// 封面另存为文件，格式由扩展名决定。
#[tauri::command(rename_all = "snake_case")]
pub async fn cover_save(
    core: State<'_, Core>,
    url: String,
    path: std::path::PathBuf,
) -> CmdResult<()> {
    core.app()?.save_cover(&url, &path).await
}
