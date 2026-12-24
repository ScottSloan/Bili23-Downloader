//! 空闲时在后台展开还没有展开的条目（草案 01 §3.4 第 3 条；配置 `parse.background_resolve`，默认关闭，W7-6）。
//!
//! 由长期运行的宿主（GUI）定时调用 [`App::background_resolve_step`]，每次最多展开一个条目，所以速率由调用间隔决定；
//! 请求仍受全局节流约束。有风控提示时、会话正在进行其他操作时不做。

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bili23_domain::NodeId;

use crate::App;
use crate::parse_ops::Session;

/// 只展开最近用过的会话：放着不管的标签页不在后台发请求。
const RECENT: Duration = Duration::from_secs(600);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    /// 展开一个条目，返回有没有做事。
    pub async fn background_resolve_step(&self) -> bool {
        if !self.config().parse.background_resolve || self.risk_paused() {
            return false;
        }
        let Some((session, node)) = self.next_background_node() else {
            return false;
        };
        let op = self.resolve_in(session.clone(), vec![node]);
        self.wait_operation(op).await;
        if self.unresolved_nodes(&session).contains(&node) {
            tracing::debug!(node_id = %node, "background resolve failed; will not retry");
            lock(&session.background_failed).insert(node);
        }
        true
    }

    /// 最近用过的会话中，第一个还没有展开的条目。
    fn next_background_node(&self) -> Option<(Arc<Session>, NodeId)> {
        let busy: Vec<_> = lock(&self.inner.ops)
            .values()
            .filter_map(|o| o.session)
            .collect();
        let mut sessions: Vec<(Duration, Arc<Session>)> = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|s| !s.private && !s.dormant.load(Ordering::SeqCst) && !busy.contains(&s.id))
            .map(|s| (lock(&s.last_access).elapsed(), s.clone()))
            .filter(|(idle, _)| *idle < RECENT)
            .collect();
        sessions.sort_by_key(|(idle, _)| *idle);
        sessions.into_iter().find_map(|(_, s)| {
            let node = {
                let failed = lock(&s.background_failed);
                self.unresolved_nodes(&s)
                    .into_iter()
                    .find(|n| !failed.contains(n))
            };
            node.map(|n| (s, n))
        })
    }

    fn unresolved_nodes(&self, s: &Session) -> Vec<NodeId> {
        self.all_nodes(s)
            .into_iter()
            .filter(|n| n.item.as_ref().is_some_and(|i| i.item.unresolved))
            .map(|n| n.node_id)
            .collect()
    }
}
