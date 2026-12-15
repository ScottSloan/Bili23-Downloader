//! 事件桥（ADR-006 §4）：订阅 core 的全部事件，原样转发给前端。
//!
//! core 的任务调度器每个 tick 至多发一条进度事件（`task.progress` 是批量的），解析与媒体库的事件也是批量的，
//! 所以这里不再节流。前端按 `kind` 与 `scope` 分发；落后太多时 core 会补发 `system.resync`，前端据此重新取快照。

use bili23_app::{App, Filter};
use tauri::{AppHandle, Emitter};

/// 前端监听的事件名。
pub const CORE_EVENT: &str = "core://event";

/// 在后台转发事件，直到总线关闭（`App::shutdown`）。
pub fn forward(app: &App, handle: AppHandle) {
    let mut sub = app.subscribe(Filter::default(), None);
    tauri::async_runtime::spawn(async move {
        while let Some(event) = sub.recv().await {
            if let Err(e) = handle.emit(CORE_EVENT, &*event) {
                tracing::warn!(error = %e, kind = %event.kind, "failed to emit core event");
            }
        }
        tracing::debug!("core event stream closed");
    });
}
