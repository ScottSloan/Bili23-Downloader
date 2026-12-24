//! `notice.*`：通知收件箱（ADR-006 §2、§4）。新通知经 `notice` 事件送达，移除经 `notice.dismissed`。

use bili23_domain::{Notice, NoticeId};
use tauri::State;

use super::CmdResult;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub fn notice_pending(core: State<'_, Core>) -> CmdResult<Vec<Notice>> {
    Ok(core.app()?.notices_pending())
}

#[tauri::command(rename_all = "snake_case")]
pub fn notice_dismiss(core: State<'_, Core>, notice_ids: Vec<NoticeId>) -> CmdResult<()> {
    core.app()?.notices_dismiss(&notice_ids);
    Ok(())
}
