//! 事件总线（ADR-006 §4；P2 清单 Q16）。
//!
//! - **seq 由流维护**：每个会话一条流（`scope.session_id`），会话以外的事件（登录、通知）共用一条全局流；
//!   seq 在流内单调递增。按种类过滤时 seq 允许有空洞，但不会重复、不会倒退。
//! - **先取快照，再接增量**：`parse.session_snapshot` 返回会话当前的 seq；`subscribe(filter, Some(seq))`
//!   先补发缓冲区中比它新的事件，再接实时事件。补发与实时之间不缺不重：发布与订阅在同一把锁下完成。
//! - 每条流保留最近 [`RING_CAPACITY`] 条事件；`from_seq` 已经掉出缓冲区，或者订阅者落后太多时，
//!   订阅者收到一条 `system.resync`，应重新取快照。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use bili23_domain::{EventEnvelope, EventKind, Scope, SessionId};
use serde_json::Value;
use tokio::sync::broadcast;

/// 每条流保留的事件数。
pub const RING_CAPACITY: usize = 1024;
/// 广播通道的容量（所有流共用）。订阅者落后超过它时收到 `system.resync`。
pub const CHANNEL_CAPACITY: usize = 8192;

/// 事件。
pub type Event = Arc<EventEnvelope<Value>>;

#[derive(Default)]
struct Stream {
    seq: u64,
    ring: VecDeque<Event>,
}

/// 订阅的过滤条件。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// 只要这个会话的事件（`None` 表示全部会话 + 全局事件）
    pub session_id: Option<SessionId>,
    /// 只要这些种类（空表示全部）
    pub kinds: Vec<EventKind>,
    /// 同时接收全局流（登录、通知）。只在 `session_id` 有值时有意义
    pub include_global: bool,
}

impl Filter {
    /// 某个会话的全部事件。
    pub fn session(id: SessionId) -> Self {
        Self {
            session_id: Some(id),
            ..Self::default()
        }
    }

    fn accepts(&self, e: &EventEnvelope<Value>) -> bool {
        let scope_ok = match self.session_id {
            None => true,
            Some(id) => {
                e.scope.session_id == Some(id)
                    || (self.include_global && e.scope.session_id.is_none())
            }
        };
        scope_ok
            && (self.kinds.is_empty()
                || self.kinds.contains(&e.kind)
                || e.kind == EventKind::Resync)
    }
}

type StreamKey = Option<SessionId>;

/// 事件总线。廉价克隆。
#[derive(Clone)]
pub struct EventHub {
    inner: Arc<Mutex<HashMap<StreamKey, Stream>>>,
    tx: broadcast::Sender<Event>,
    clock: Arc<dyn Fn() -> jiff::Timestamp + Send + Sync>,
}

impl std::fmt::Debug for EventHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventHub")
    }
}

impl Default for EventHub {
    fn default() -> Self {
        Self::new()
    }
}

impl EventHub {
    /// 新建。
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            tx,
            clock: Arc::new(jiff::Timestamp::now),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<StreamKey, Stream>> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 发布一条事件，返回它的 seq。
    pub fn publish(&self, scope: Scope, kind: EventKind, payload: Value) -> u64 {
        let mut streams = self.lock();
        let stream = streams.entry(scope.session_id).or_default();
        stream.seq += 1;
        let e = Arc::new(EventEnvelope::new(
            stream.seq,
            (self.clock)(),
            scope,
            kind,
            payload,
        ));
        if stream.ring.len() == RING_CAPACITY {
            stream.ring.pop_front();
        }
        stream.ring.push_back(e.clone());
        let seq = stream.seq;
        // 没有订阅者时 send 返回错误，这不是问题
        let _ = self.tx.send(e);
        seq
    }

    /// 某条流当前的 seq。
    pub fn seq(&self, session: Option<SessionId>) -> u64 {
        self.lock().get(&session).map_or(0, |s| s.seq)
    }

    /// 关闭会话时丢弃它的流。
    pub fn drop_stream(&self, session: SessionId) {
        self.lock().remove(&Some(session));
    }

    /// 订阅。`from_seq` 只在过滤到单个会话时生效：先补发该会话中 seq 大于它的事件。
    pub fn subscribe(&self, filter: Filter, from_seq: Option<u64>) -> Subscription {
        let streams = self.lock();
        let rx = self.tx.subscribe();
        let mut backlog = VecDeque::new();
        let mut last = HashMap::new();
        if let (Some(id), Some(from)) = (filter.session_id, from_seq) {
            let stream = streams.get(&Some(id));
            let oldest = stream.and_then(|s| s.ring.front()).map_or(1, |e| e.seq);
            let current = stream.map_or(0, |s| s.seq);
            if from + 1 < oldest && from < current {
                backlog.push_back(self.resync_at(Some(id), current));
            } else if let Some(s) = stream {
                backlog.extend(
                    s.ring
                        .iter()
                        .filter(|e| e.seq > from && filter.accepts(e))
                        .cloned(),
                );
            }
            last.insert(Some(id), current.max(from));
        } else {
            for (k, s) in streams.iter() {
                last.insert(*k, s.seq);
            }
        }
        Subscription {
            rx,
            backlog,
            filter,
            last,
            hub: self.clone(),
        }
    }

    fn resync(&self, session: Option<SessionId>) -> Event {
        let seq = self.lock().get(&session).map_or(0, |s| s.seq);
        self.resync_at(session, seq)
    }

    /// 不加锁地构造 `system.resync`（调用方可能已经持有锁）。
    fn resync_at(&self, session: Option<SessionId>, seq: u64) -> Event {
        let scope = Scope {
            session_id: session,
            ..Scope::default()
        };
        Arc::new(EventEnvelope::new(
            seq,
            (self.clock)(),
            scope,
            EventKind::Resync,
            Value::Null,
        ))
    }
}

/// 一个订阅。
pub struct Subscription {
    rx: broadcast::Receiver<Event>,
    backlog: VecDeque<Event>,
    filter: Filter,
    /// 每条流已经交付（或补发）到的 seq，用来去掉补发与实时之间的重复
    last: HashMap<StreamKey, u64>,
    hub: EventHub,
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subscription")
            .field("filter", &self.filter)
            .finish_non_exhaustive()
    }
}

impl Subscription {
    /// 下一条事件；总线关闭时返回 `None`。
    pub async fn recv(&mut self) -> Option<Event> {
        if let Some(e) = self.backlog.pop_front() {
            return Some(e);
        }
        loop {
            match self.rx.recv().await {
                Ok(e) => {
                    if !self.filter.accepts(&e) {
                        continue;
                    }
                    let last = self.last.entry(e.scope.session_id).or_insert(0);
                    if e.seq <= *last {
                        continue;
                    }
                    *last = e.seq;
                    return Some(e);
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    return Some(self.hub.resync(self.filter.session_id));
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// 不等待，取出已经到达的事件（测试与 CLI 批量输出用）。
    pub fn drain(&mut self) -> Vec<Event> {
        let mut out: Vec<Event> = self.backlog.drain(..).collect();
        loop {
            match self.rx.try_recv() {
                Ok(e) => {
                    if !self.filter.accepts(&e) {
                        continue;
                    }
                    let last = self.last.entry(e.scope.session_id).or_insert(0);
                    if e.seq > *last {
                        *last = e.seq;
                        out.push(e);
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(_)) => {
                    out.push(self.hub.resync(self.filter.session_id));
                }
                Err(_) => return out,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids;

    fn scope(s: SessionId) -> Scope {
        Scope {
            session_id: Some(s),
            ..Scope::default()
        }
    }

    #[tokio::test]
    async fn per_session_seq_and_isolation() {
        let hub = EventHub::new();
        let (a, b) = (ids::session(), ids::session());
        let mut sa = hub.subscribe(Filter::session(a), None);
        let mut all = hub.subscribe(Filter::default(), None);
        assert_eq!(
            hub.publish(scope(a), EventKind::SourceAdded, Value::Null),
            1
        );
        assert_eq!(
            hub.publish(scope(b), EventKind::SourceAdded, Value::Null),
            1
        );
        assert_eq!(
            hub.publish(scope(a), EventKind::NodesAppended, Value::Null),
            2
        );
        assert_eq!(
            hub.publish(Scope::default(), EventKind::Notice, Value::Null),
            1
        );
        let got: Vec<u64> = sa.drain().iter().map(|e| e.seq).collect();
        assert_eq!(got, [1, 2]);
        assert_eq!(all.drain().len(), 4);
        assert_eq!(hub.seq(Some(a)), 2);
        assert_eq!(hub.seq(None), 1);
        let e = sa.recv();
        hub.publish(scope(a), EventKind::NodesUpdated, Value::Null);
        assert_eq!(e.await.unwrap().seq, 3);
    }

    #[tokio::test]
    async fn snapshot_then_increments_without_gap_or_dup() {
        let hub = EventHub::new();
        let s = ids::session();
        for _ in 0..5 {
            hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        }
        let snap_seq = hub.seq(Some(s));
        hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        // 订阅晚于快照：补发 6，再接实时 7
        let mut sub = hub.subscribe(Filter::session(s), Some(snap_seq));
        hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        let got: Vec<u64> = sub.drain().iter().map(|e| e.seq).collect();
        assert_eq!(got, [6, 7]);
        // 按种类过滤
        let mut only = hub.subscribe(
            Filter {
                session_id: Some(s),
                kinds: vec![EventKind::SourceAdded],
                include_global: true,
            },
            Some(0),
        );
        hub.publish(scope(s), EventKind::SourceAdded, Value::Null);
        hub.publish(Scope::default(), EventKind::Notice, Value::Null);
        let got: Vec<EventKind> = only.drain().iter().map(|e| e.kind).collect();
        assert_eq!(got, [EventKind::SourceAdded]);
    }

    #[tokio::test]
    async fn resync_when_from_seq_fell_out() {
        let hub = EventHub::new();
        let s = ids::session();
        for _ in 0..(RING_CAPACITY + 10) {
            hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        }
        let mut sub = hub.subscribe(Filter::session(s), Some(3));
        let first = sub.recv().await.unwrap();
        assert_eq!(first.kind, EventKind::Resync);
        // 仍在缓冲区内：正常补发
        let mut ok = hub.subscribe(Filter::session(s), Some((RING_CAPACITY) as u64));
        assert_eq!(ok.drain().len(), 10);
        hub.drop_stream(s);
        assert_eq!(hub.seq(Some(s)), 0);
        assert!(format!("{hub:?} {ok:?}").contains("EventHub"));
    }

    #[tokio::test]
    async fn lagging_subscriber_gets_resync() {
        let hub = EventHub::new();
        let s = ids::session();
        let mut sub = hub.subscribe(Filter::session(s), None);
        for _ in 0..(CHANNEL_CAPACITY + 5) {
            hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        }
        assert_eq!(sub.recv().await.unwrap().kind, EventKind::Resync);
        let mut sub2 = hub.subscribe(Filter::session(s), None);
        for _ in 0..(CHANNEL_CAPACITY + 5) {
            hub.publish(scope(s), EventKind::NodesAppended, Value::Null);
        }
        assert!(sub2.drain().iter().any(|e| e.kind == EventKind::Resync));
    }
}
