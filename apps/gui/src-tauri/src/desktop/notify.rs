//! 系统通知（默认关闭，窗口在前台时不发）：队列跑空时一条，任务失败时一条。
//!
//! 由宿主订阅 core 事件来发，不经过前端：窗口隐藏在托盘时页面可能被系统降频。短时间内的多个失败合成一条；
//! 失败后马上跑空时只发"已完成"那一条，里面写明失败的个数。

use std::collections::HashSet;
use std::time::Duration;

use bili23_app::{App, Event, Filter};
use bili23_domain::{EventKind, TaskId, TaskState, TaskTransition};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::time::Instant;

use super::{Desktop, in_foreground};

/// 等这么久，把接连的失败合成一条。
const FAILURE_WINDOW: Duration = Duration::from_secs(3);

/// 上次跑空以来的统计。
#[derive(Debug, Default)]
struct Tally {
    done: usize,
    failed: usize,
    /// 还没有通知过的失败
    unreported: usize,
    /// 正在等自动重试的任务：此时队列也会"跑空"，但下载还没有结束
    retrying: HashSet<TaskId>,
}

impl Tally {
    fn add(&mut self, t: &TaskTransition) {
        self.retrying.remove(&t.id);
        match t.to {
            TaskState::Completed | TaskState::CompletedWithWarnings => self.done += 1,
            TaskState::Failed => {
                if t.detail
                    .as_ref()
                    .is_some_and(|d| d.get("auto_retry_in_secs").is_some())
                {
                    self.retrying.insert(t.id);
                } else {
                    self.failed += 1;
                    self.unreported += 1;
                }
            }
            _ => {}
        }
    }

    /// 队列跑空：返回通知的标题与内容，并重新开始统计。暂停、取消、跳过之后的跑空不通知。
    fn drained(&mut self) -> Option<(String, String)> {
        if !self.retrying.is_empty() {
            return None;
        }
        let t = std::mem::take(self);
        match (t.done, t.failed) {
            (0, 0) => None,
            // 失败已经单独通知过了
            (0, _) if t.unreported == 0 => None,
            (0, n) => Some(failure(n)),
            (d, 0) => Some(("下载已完成".into(), format!("完成了 {d} 个任务"))),
            (d, n) => Some((
                "下载已结束".into(),
                format!("完成了 {d} 个任务，{n} 个失败"),
            )),
        }
    }

    /// 合并窗口到期：还没有通知过的失败。
    fn take_failures(&mut self) -> Option<(String, String)> {
        match std::mem::take(&mut self.unreported) {
            0 => None,
            n => Some(failure(n)),
        }
    }
}

fn failure(n: usize) -> (String, String) {
    (
        "下载失败".into(),
        format!("{n} 个任务下载失败，可以在下载页查看原因并重试"),
    )
}

/// 在后台监听任务事件，直到总线关闭（`App::shutdown`）。
pub fn watch(core: &App, handle: AppHandle) {
    let mut sub = core.subscribe(
        Filter {
            kinds: vec![
                EventKind::TaskStateChanged,
                EventKind::TasksRemoved,
                EventKind::TaskQueueDrained,
            ],
            ..Filter::default()
        },
        None,
    );
    tauri::async_runtime::spawn(async move {
        let mut tally = Tally::default();
        let mut deadline: Option<Instant> = None;
        loop {
            let due = deadline.unwrap_or_else(|| Instant::now() + FAILURE_WINDOW);
            let message = tokio::select! {
                event = sub.recv() => match event {
                    None => break,
                    Some(e) => on_event(&mut tally, &e),
                },
                () = tokio::time::sleep_until(due), if deadline.is_some() => tally.take_failures(),
            };
            deadline = match tally.unreported {
                0 => None,
                _ => deadline.or_else(|| Some(Instant::now() + FAILURE_WINDOW)),
            };
            if let Some((title, body)) = message {
                send(&handle, &title, &body);
            }
        }
    });
}

fn on_event(tally: &mut Tally, event: &Event) -> Option<(String, String)> {
    let list = |key: &str| event.payload.get(key).cloned().unwrap_or_default();
    match event.kind {
        EventKind::TaskQueueDrained => return tally.drained(),
        EventKind::TasksRemoved => {
            for id in serde_json::from_value::<Vec<TaskId>>(list("ids")).unwrap_or_default() {
                tally.retrying.remove(&id);
            }
        }
        _ => {
            for t in
                serde_json::from_value::<Vec<TaskTransition>>(list("items")).unwrap_or_default()
            {
                tally.add(&t);
            }
        }
    }
    None
}

fn send(handle: &AppHandle, title: &str, body: &str) {
    if !handle.state::<Desktop>().prefs().notify || in_foreground(handle) {
        return;
    }
    if let Err(e) = handle
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
    {
        tracing::warn!(error = %e, "cannot show a system notification");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn to(id: TaskId, state: TaskState) -> TaskTransition {
        TaskTransition {
            id,
            from: Some(TaskState::Downloading),
            to: state,
            detail: None,
        }
    }

    fn body(m: Option<(String, String)>) -> String {
        m.map(|(t, b)| format!("{t}：{b}")).unwrap_or_default()
    }

    #[test]
    fn drained_reports_what_happened() {
        let id = || TaskId::from_u128(1);
        let mut t = Tally::default();
        // 全部暂停、取消也会跑空
        t.add(&to(id(), TaskState::Paused));
        assert_eq!(t.drained(), None);
        t.add(&to(id(), TaskState::Completed));
        t.add(&to(id(), TaskState::CompletedWithWarnings));
        assert_eq!(body(t.drained()), "下载已完成：完成了 2 个任务");
        assert_eq!(t.drained(), None);
        t.add(&to(id(), TaskState::Completed));
        t.add(&to(id(), TaskState::Failed));
        assert_eq!(body(t.drained()), "下载已结束：完成了 1 个任务，1 个失败");
        assert_eq!(t.take_failures(), None);
    }

    #[test]
    fn failures_are_reported_once() {
        let mut t = Tally::default();
        t.add(&to(TaskId::from_u128(1), TaskState::Failed));
        t.add(&to(TaskId::from_u128(1), TaskState::Failed));
        assert!(body(t.take_failures()).contains("2 个任务下载失败"));
        assert_eq!(t.take_failures(), None);
        assert_eq!(t.drained(), None, "失败已经通知过");
    }

    #[test]
    fn automatic_retries_are_not_failures() {
        let id = TaskId::from_u128(9);
        let mut t = Tally::default();
        t.add(&to(TaskId::from_u128(1), TaskState::Completed));
        t.add(&TaskTransition {
            detail: Some(json!({"auto_retry_in_secs": 5.0, "attempt": 1})),
            ..to(id, TaskState::Failed)
        });
        assert_eq!(t.take_failures(), None);
        assert_eq!(t.drained(), None, "还在等重试");
        t.add(&to(id, TaskState::Queued));
        t.add(&to(id, TaskState::Completed));
        assert_eq!(body(t.drained()), "下载已完成：完成了 2 个任务");
    }
}
