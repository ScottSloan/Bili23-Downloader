//! 解析条目的库内状态与任务状态（草案 01 §3.2、草案 03 §6.3；P5-18）。
//!
//! 由长期运行的宿主（GUI）用 [`App::track_item_states`] 启用：启用后会话快照的条目带 `library_state` 与
//! `task_state`；媒体库、任务或登录状态变化时重新计算，与前端上次取到的不同的节点以 `parse.nodes_updated` 通知。
//! CLI 不启用，快照不带这两个字段，也不为此打开任务库。
//!
//! 还没有展开的稿件（键为 `bili:ugc:{aid}`）按它的分P汇总：媒体库与任务登记的都是分P。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bili23_domain::{
    CoreError, EventKind, ItemAccess, ItemLibraryState, ItemStatus, ItemTaskState, ItemView,
    LookupEntry, NodeId, NodeView, SourceId, SourceKey, TaskId, TaskState,
};
use serde_json::json;

use crate::App;
use crate::events::Filter;
use crate::parse_ops::Session;

/// 收到变化后等这么久再计算，把成批的变化合并成一次。
const DEBOUNCE: Duration = Duration::from_millis(300);

/// 一个条目随时会变的状态：库内状态、任务状态、当前账号能不能下载。
pub(crate) type ItemStates = (Option<ItemLibraryState>, Option<ItemTaskState>, ItemAccess);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 没有结束的任务，按来源键与按稿件两种方式查。
#[derive(Default)]
struct Tasks {
    by_key: HashMap<String, (TaskId, TaskState)>,
    by_archive: HashMap<u64, (TaskId, TaskState)>,
}

/// 稿件的几个分P各有任务时显示哪一个：进行中的优先，失败的最后。
fn rank(s: TaskState) -> u8 {
    match s {
        TaskState::Resolving
        | TaskState::Downloading
        | TaskState::PostProcessing
        | TaskState::Registering => 0,
        TaskState::Failed => 2,
        _ => 1,
    }
}

impl Tasks {
    fn new(by_key: HashMap<String, (TaskId, TaskState)>) -> Self {
        let mut by_archive: HashMap<u64, (TaskId, TaskState)> = HashMap::new();
        for (key, &(id, state)) in &by_key {
            let Ok(SourceKey::UgcPart { aid, .. }) = key.parse() else {
                continue;
            };
            let best = by_archive.entry(aid).or_insert((id, state));
            if (rank(state), id) < (rank(best.1), best.0) {
                *best = (id, state);
            }
        }
        Self { by_key, by_archive }
    }

    fn of(&self, key: &SourceKey) -> Option<ItemTaskState> {
        let hit = match key {
            SourceKey::UgcArchive { aid } => self.by_archive.get(aid),
            k => self.by_key.get(&k.to_string()),
        };
        hit.map(|&(task_id, state)| ItemTaskState { task_id, state })
    }
}

/// 条目的库内状态。`page_count` 是稿件的分P总数（0 表示未知）。
pub(crate) fn library_state(e: &LookupEntry, page_count: u32) -> Option<ItemLibraryState> {
    let parts = e.parts_complete.filter(|n| *n > 0);
    let status = match (e.status, parts) {
        (Some(s), _) => s,
        (None, Some(n)) if page_count > 0 && n >= page_count => ItemStatus::Complete,
        (None, Some(_)) => ItemStatus::Partial,
        (None, None) => return None,
    };
    let best = e
        .variants
        .iter()
        .find(|v| v.status == ItemStatus::Complete)
        .or_else(|| e.variants.first());
    Some(ItemLibraryState {
        status,
        video_quality: best.and_then(|v| v.profile.video_quality.clone()),
        parts_complete: parts,
    })
}

impl App {
    /// 启用条目状态（见模块说明）。重复调用无效果。
    pub fn track_item_states(&self) {
        if self.inner.item_states.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut sub = self.subscribe(
            Filter {
                kinds: vec![
                    EventKind::TasksCreated,
                    EventKind::TaskStateChanged,
                    EventKind::TasksRemoved,
                    EventKind::LibraryItemChanged,
                    EventKind::FileStateChanged,
                    EventKind::RootReachabilityChanged,
                    EventKind::AuthStateChanged,
                    EventKind::Resync,
                ],
                include_global: true,
                ..Filter::default()
            },
            None,
        );
        let weak = std::sync::Arc::downgrade(&self.inner);
        let stop = self.inner.shutdown.clone();
        self.spawn(async move {
            loop {
                tokio::select! {
                    () = stop.cancelled() => return,
                    e = sub.recv() => if e.is_none() { return },
                }
                tokio::select! {
                    () = stop.cancelled() => return,
                    () = tokio::time::sleep(DEBOUNCE) => {}
                }
                sub.drain();
                let Some(inner) = weak.upgrade() else { return };
                App { inner }.refresh_item_states().await;
            }
        });
    }

    /// 给快照的条目填上状态，并记下这次给出的值。没有启用时什么也不做；查不了库时不带状态，不影响解析结果。
    pub(crate) async fn fill_item_states(&self, s: &Session, nodes: &mut [NodeView]) {
        if !self.inner.item_states.load(Ordering::SeqCst) || nodes.iter().all(|n| n.item.is_none())
        {
            return;
        }
        match self.unfinished_tasks().await {
            Ok(tasks) => {
                if let Err(e) = self.apply_states(nodes, &tasks).await {
                    tracing::warn!(code = %e.code, dev_message = %e.dev_message, "library lookup failed");
                    return;
                }
            }
            Err(e) => {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "task lookup failed");
                return;
            }
        }
        lock(&s.item_states).extend(states_of(nodes));
    }

    async fn unfinished_tasks(&self) -> Result<Tasks, CoreError> {
        Ok(Tasks::new(self.unfinished_by_source().await?))
    }

    async fn apply_states(&self, nodes: &mut [NodeView], tasks: &Tasks) -> Result<(), CoreError> {
        let keys: HashSet<String> = nodes
            .iter()
            .filter_map(|n| n.item.as_ref()?.source_key.as_ref())
            .map(ToString::to_string)
            .collect();
        let found: HashMap<String, LookupEntry> = self
            .inner
            .library
            .lookup(keys.into_iter().collect())
            .await?
            .into_iter()
            .map(|e| (e.source_key.clone(), e))
            .collect();
        for it in nodes.iter_mut().filter_map(|n| n.item.as_mut()) {
            let ItemView {
                source_key: Some(key),
                item,
                ..
            } = &*it
            else {
                continue;
            };
            let library = found
                .get(&key.to_string())
                .and_then(|e| library_state(e, item.page_count));
            let task = tasks.of(key);
            it.library_state = library;
            it.task_state = task;
        }
        Ok(())
    }

    /// 重新计算各会话条目的状态，与上次给出的不同的发 `parse.nodes_updated`。没有取过快照的会话不用通知。
    async fn refresh_item_states(&self) {
        let sessions: Vec<std::sync::Arc<Session>> = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|s| !lock(&s.item_states).is_empty())
            .cloned()
            .collect();
        if sessions.is_empty() {
            return;
        }
        let tasks = match self.unfinished_tasks().await {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "task lookup failed");
                return;
            }
        };
        for s in sessions {
            let mut nodes = self.all_nodes(&s);
            if let Err(e) = self.apply_states(&mut nodes, &tasks).await {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "library lookup failed");
                return;
            }
            let mut changed: BTreeMap<SourceId, Vec<NodeView>> = BTreeMap::new();
            {
                let mut last = lock(&s.item_states);
                let now: HashMap<NodeId, ItemStates> = states_of(&nodes).collect();
                for n in nodes {
                    // 没有给过前端的节点（还没有取快照）不用通知
                    if last
                        .get(&n.node_id)
                        .is_some_and(|old| now.get(&n.node_id) != Some(old))
                    {
                        changed.entry(n.source_id).or_default().push(n);
                    }
                }
                last.retain(|id, _| now.contains_key(id));
                for (id, st) in now {
                    if let Some(slot) = last.get_mut(&id) {
                        *slot = st;
                    }
                }
            }
            // 计算期间会话可能已经关闭。不用 `App::session`：它会刷新最近访问时间，下载期间会话就不会休眠了
            let open = self
                .inner
                .sessions
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(&s.id);
            if !open {
                continue;
            }
            for (source, nodes) in changed {
                let ids: Vec<NodeId> = nodes.iter().map(|n| n.node_id).collect();
                self.publish(
                    s.id,
                    None,
                    EventKind::NodesUpdated,
                    json!({"source_id": source, "node_ids": ids, "nodes": nodes}),
                );
            }
        }
    }
}

fn states_of(nodes: &[NodeView]) -> impl Iterator<Item = (NodeId, ItemStates)> {
    nodes.iter().filter_map(|n| {
        let it = n.item.as_ref()?;
        Some((
            n.node_id,
            (it.library_state.clone(), it.task_state, it.access),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(status: Option<ItemStatus>, parts: Option<u32>) -> LookupEntry {
        LookupEntry {
            source_key: "bili:ugc:1".into(),
            item_id: None,
            status,
            variants: vec![],
            parts_complete: parts,
        }
    }

    #[test]
    fn archive_status_from_parts() {
        let st = |parts, pages| library_state(&entry(None, parts), pages).map(|s| s.status);
        assert_eq!(st(None, 3), None);
        assert_eq!(st(Some(0), 3), None);
        assert_eq!(st(Some(1), 3), Some(ItemStatus::Partial));
        assert_eq!(st(Some(3), 3), Some(ItemStatus::Complete));
        assert_eq!(st(Some(1), 0), Some(ItemStatus::Partial), "总数未知");
        let direct = library_state(&entry(Some(ItemStatus::Missing), None), 0).unwrap();
        assert_eq!(direct.status, ItemStatus::Missing);
    }

    #[test]
    fn archive_task_prefers_running_part() {
        let id = TaskId::from_u128;
        let t = Tasks::new(HashMap::from([
            ("bili:ugc:1:10".to_owned(), (id(1), TaskState::Failed)),
            ("bili:ugc:1:11".to_owned(), (id(2), TaskState::Queued)),
            ("bili:ugc:1:12".to_owned(), (id(3), TaskState::Downloading)),
            ("bili:pgc:ep:5".to_owned(), (id(4), TaskState::Paused)),
        ]));
        let of = |k: &str| t.of(&k.parse().unwrap()).map(|s| (s.task_id, s.state));
        assert_eq!(of("bili:ugc:1"), Some((id(3), TaskState::Downloading)));
        assert_eq!(of("bili:ugc:1:11"), Some((id(2), TaskState::Queued)));
        assert_eq!(of("bili:pgc:ep:5"), Some((id(4), TaskState::Paused)));
        assert_eq!(of("bili:ugc:2"), None);
        assert_eq!(of("bili:ugc:11"), None);
    }
}
