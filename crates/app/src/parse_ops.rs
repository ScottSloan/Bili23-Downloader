//! 解析会话的命令与查询（ADR-006 `parse.*`；草案 01 §4、§5、§9、§10）。
//!
//! 长操作（添加来源、翻页、连续加载、刷新、展开）立即返回 `OperationId`，之后通过事件报告进度和结果，
//! 可以用 [`App::cancel_operation`] 取消；[`App::wait_operation`] 等待结束（测试与 CLI 用）。
//!
//! 风控（P2 清单 Q5）：任何请求遇到 412 类错误时，`App` 进入"风控暂停"，所有会话的**自动**加载
//! （连续加载、目标自动定位）停止，来源状态变为 `paused`；用户手动发起的加载照常放行，成功后清除暂停。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_api::parse::{Outcome, ParseOptions};
use bili23_domain::{
    ContentKind, CoreError, ErrorCode, EventKind, ExpandPolicy, LinkKind, LinkTarget, NodeId,
    NodeView, OperationId, Projection, Scope, SessionId, SessionSnapshot, SessionSummary, SourceId,
    SourceKey, SourceState, TargetState, VideoRef,
};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::persist::{SavedSession, SavedSource};
use crate::session::{SourceEntry, Viewer, build_nodes, locate, summary};
use crate::{App, ids};

/// 一个解析会话（标签页）。
pub struct Session {
    /// ID
    pub id: SessionId,
    /// 标题
    pub title: Mutex<String>,
    /// 展开策略
    pub policy: ExpandPolicy,
    /// 来源
    pub sources: Mutex<Vec<SourceEntry>>,
    /// 取消会话中的全部长操作
    pub cancel: CancellationToken,
    /// 是否休眠
    pub dormant: AtomicBool,
    /// 最近一次访问
    pub last_access: Mutex<Instant>,
    /// `media.stream_options` 的会话内缓存
    pub(crate) streams: crate::media_ops::StreamCache,
    /// 快照中给出过的条目状态（[`crate::item_states`]），用来判断哪些节点有变化
    pub(crate) item_states: Mutex<HashMap<NodeId, crate::item_states::ItemStates>>,
    /// 后台展开失败过的条目，不再自动重试（[`crate::background`]）
    pub(crate) background_failed: Mutex<HashSet<NodeId>>,
    /// 不属于界面标签页的会话（[`App::open_private_session`]）
    pub(crate) private: bool,
    /// 不允许读取的链接类型
    pub(crate) denied: Vec<LinkKind>,
}

impl Session {
    /// 标题还是用户输入的链接时，换成解析到的标题；打开时指定的、恢复出来的标题不动。
    fn adopt_title(&self, input: &str, parsed: &str) {
        let mut title = lock(&self.title);
        if !parsed.is_empty() && *title == input {
            parsed.clone_into(&mut title);
        }
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 会话不允许读取这种链接（[`App::open_private_session`]）。
fn denied_link(kind: LinkKind) -> CoreError {
    CoreError::new(
        ErrorCode::ArgInvalid,
        "this kind of link is not allowed here",
    )
    .with("reason", "link_kind_denied")
    .with("link_kind", kind.as_str())
}

/// 正在进行的长操作。
pub(crate) struct OpHandle {
    /// 所属会话（媒体库的操作没有）
    pub(crate) session: Option<SessionId>,
    pub(crate) cancel: CancellationToken,
    pub(crate) done: watch::Receiver<bool>,
}

fn not_found(what: &str, id: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, format!("{what} not found")).with("id", id.to_string())
}

pub(crate) fn is_risk(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::Risk412
            | ErrorCode::Risk352
            | ErrorCode::Risk509
            | ErrorCode::RiskCaptchaRequired
    )
}

/// 来源加载的发起方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// 用户手动发起：风控暂停时照常放行，成功后清除暂停
    Manual,
    /// 自动发起（连续加载、目标定位）：风控暂停时不发请求
    Auto,
}

impl App {
    pub(crate) fn session(&self, id: SessionId) -> Result<Arc<Session>, CoreError> {
        let s = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&id)
            .cloned()
            .ok_or_else(|| not_found("session", id))?;
        *lock(&s.last_access) = Instant::now();
        Ok(s)
    }

    fn scope(session: SessionId, op: Option<OperationId>) -> Scope {
        Scope {
            session_id: Some(session),
            operation_id: op,
            ..Scope::default()
        }
    }

    pub(crate) fn publish(
        &self,
        session: SessionId,
        op: Option<OperationId>,
        kind: EventKind,
        payload: Value,
    ) {
        self.inner
            .events
            .publish(Self::scope(session, op), kind, payload);
    }

    /// 新建会话（`parse.open_session`）。
    pub async fn open_session(&self, title: Option<String>, policy: ExpandPolicy) -> SessionId {
        let id = self.insert_session(title.unwrap_or_default(), policy, false, Vec::new());
        lock(&self.inner.order).push(id);
        id
    }

    /// 新建不属于界面标签页的会话（MCP 用，ADR-010）：不出现在 [`App::list_sessions`] 中，不写入恢复文件，
    /// 不参与后台展开与休眠，由调用方负责关闭。
    ///
    /// `denied` 是不允许读取的链接类型（历史记录、稍后再看）：来源直接失败，不发请求；短链展开后才知道类型的，
    /// 丢弃解析结果。
    pub async fn open_private_session(
        &self,
        policy: ExpandPolicy,
        denied: Vec<LinkKind>,
    ) -> SessionId {
        self.insert_session(String::new(), policy, true, denied)
    }

    fn insert_session(
        &self,
        title: String,
        policy: ExpandPolicy,
        private: bool,
        denied: Vec<LinkKind>,
    ) -> SessionId {
        let s = Arc::new(Session {
            id: ids::session(),
            title: Mutex::new(title),
            policy,
            sources: Mutex::new(Vec::new()),
            cancel: self.inner.shutdown.child_token(),
            dormant: AtomicBool::new(false),
            last_access: Mutex::new(Instant::now()),
            streams: Mutex::default(),
            item_states: Mutex::default(),
            background_failed: Mutex::default(),
            private,
            denied,
        });
        let id = s.id;
        self.inner
            .sessions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id, s);
        id
    }

    /// 关闭会话（`parse.close_session`）：取消它的长操作，释放全部数据。不影响其他会话。
    ///
    /// # Errors
    ///
    /// 会话不存在（`ARG_INVALID`）。
    pub async fn close_session(&self, id: SessionId) -> Result<(), CoreError> {
        let s = self
            .inner
            .sessions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&id)
            .ok_or_else(|| not_found("session", id))?;
        s.cancel.cancel();
        lock(&self.inner.order).retain(|x| *x != id);
        self.publish(id, None, EventKind::SessionClosed, json!({}));
        self.inner.events.drop_stream(id);
        Ok(())
    }

    /// 全部会话的摘要（`parse.list_sessions`），按标签顺序。
    pub async fn list_sessions(&self) -> Vec<SessionSummary> {
        let order = lock(&self.inner.order).clone();
        let sessions = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        order
            .iter()
            .filter_map(|id| sessions.get(id))
            .map(|s| {
                let sources = lock(&s.sources);
                SessionSummary {
                    session_id: s.id,
                    title: lock(&s.title).clone(),
                    source_count: sources.len(),
                    item_count: sources
                        .iter()
                        .map(|e| {
                            e.pages
                                .values()
                                .map(|p| p.root.items().len() as u64)
                                .sum::<u64>()
                        })
                        .sum(),
                    dormant: s.dormant.load(Ordering::SeqCst),
                    seq: self.inner.events.seq(Some(s.id)),
                }
            })
            .collect()
    }

    pub(crate) fn begin_op(
        &self,
        session: &Session,
    ) -> (OperationId, CancellationToken, watch::Sender<bool>) {
        let op = ids::operation();
        let cancel = session.cancel.child_token();
        let (tx, rx) = watch::channel(false);
        lock(&self.inner.ops).insert(
            op,
            OpHandle {
                session: Some(session.id),
                cancel: cancel.clone(),
                done: rx,
            },
        );
        (op, cancel, tx)
    }

    pub(crate) fn finish_op(
        &self,
        session: SessionId,
        op: OperationId,
        done: &watch::Sender<bool>,
        result: &Result<(), CoreError>,
    ) {
        let payload = match result {
            Ok(()) => json!({"operation_id": op, "ok": true}),
            Err(e) => json!({"operation_id": op, "ok": false, "error": e}),
        };
        self.publish(session, Some(op), EventKind::OperationFinished, payload);
        lock(&self.inner.ops).remove(&op);
        let _ = done.send(true);
    }

    /// 取消长操作（`operation.cancel`）。已经结束的操作返回 `false`。
    pub async fn cancel_operation(&self, op: OperationId) -> bool {
        lock(&self.inner.ops).get(&op).is_some_and(|h| {
            h.cancel.cancel();
            true
        })
    }

    /// 等待长操作结束（测试与 CLI 用）。
    pub async fn wait_operation(&self, op: OperationId) {
        let rx = lock(&self.inner.ops).get(&op).map(|h| h.done.clone());
        if let Some(mut rx) = rx {
            let _ = rx.wait_for(|d| *d).await;
        }
    }

    /// 添加一个或多个来源（`parse.add_sources`，长操作）。批量添加时按会话的展开策略：`TargetOnly` 下，
    /// 投稿链接只保留目标稿件（分P稿件保留全部分P，2.22 `21829991`）。各来源的元数据快照互相隔离（#498）。
    ///
    /// 输入可以是带标题的分享文案或多行文字，一条输入可能得到多个来源（`url::split_inputs`）。
    ///
    /// # Errors
    ///
    /// 会话不存在（`ARG_INVALID`）。单条链接的失败体现在该来源的状态中，不影响其他来源。
    pub async fn add_sources(
        &self,
        session: SessionId,
        inputs: Vec<String>,
    ) -> Result<(OperationId, Vec<SourceId>), CoreError> {
        let s = self.session(session)?;
        let inputs: Vec<String> = inputs
            .iter()
            .flat_map(|x| bili23_api::url::split_inputs(x))
            .collect();
        let mut ids_out = Vec::new();
        {
            let mut sources = lock(&s.sources);
            for input in &inputs {
                let mut opts = ParseOptions::default();
                if s.policy == ExpandPolicy::TargetOnly {
                    opts.target_bvid = target_bvid(input);
                }
                let entry = SourceEntry::new(input, opts);
                ids_out.push(entry.id);
                sources.push(entry);
            }
        }
        if lock(&s.title).is_empty()
            && let Some(first) = inputs.first()
        {
            first.clone_into(&mut lock(&s.title));
        }
        let (op, cancel, done) = self.begin_op(&s);
        for (id, input) in ids_out.iter().zip(&inputs) {
            self.publish(
                session,
                Some(op),
                EventKind::SourceAdded,
                json!({"source_id": id, "input": input}),
            );
        }
        let app = self.clone();
        let list = ids_out.clone();
        self.spawn(async move {
            let interval = Duration::from_millis(app.config().parse.batch_interval_ms);
            let total = list.len();
            for (i, id) in list.iter().enumerate() {
                if cancel.is_cancelled() {
                    break;
                }
                if i > 0 {
                    tokio::select! { () = cancel.cancelled() => break, () = tokio::time::sleep(interval) => {} }
                }
                let _ = app.load_one(&s, *id, 1, Trigger::Manual, op, &cancel).await;
                app.auto_locate(&s, *id, op, &cancel).await;
                app.publish(
                    session,
                    Some(op),
                    EventKind::OperationProgress,
                    json!({"done": i + 1, "total": total, "unit": "link", "current": id, "stage": "parse"}),
                );
            }
            app.finish_op(session, op, &done, &Ok(()));
        });
        Ok((op, ids_out))
    }

    /// 加载指定页（`parse.load_page`，长操作），追加到树中，不替换已有内容。
    ///
    /// # Errors
    ///
    /// 会话或来源不存在（`ARG_INVALID`）。
    pub async fn load_page(
        &self,
        session: SessionId,
        source: SourceId,
        page: u32,
    ) -> Result<OperationId, CoreError> {
        self.load_pages(session, source, vec![page.max(1)], Trigger::Manual)
            .await
    }

    /// 加载下一页（`parse.load_more`）。已全部加载时操作立即结束。
    ///
    /// # Errors
    ///
    /// 会话或来源不存在。
    pub async fn load_more(
        &self,
        session: SessionId,
        source: SourceId,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        let next = lock(&s.sources)
            .iter()
            .find(|e| e.id == source)
            .ok_or_else(|| not_found("source", source))?
            .next_page();
        self.load_pages(session, source, next.into_iter().collect(), Trigger::Manual)
            .await
    }

    /// 连续加载一段页码（`parse.load_range`），已加载的页跳过；页与页之间按配置的间隔节流；风控暂停时停止。
    ///
    /// # Errors
    ///
    /// 会话或来源不存在。
    pub async fn load_range(
        &self,
        session: SessionId,
        source: SourceId,
        from: u32,
        to: u32,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        let pages = {
            let sources = lock(&s.sources);
            let e = sources
                .iter()
                .find(|e| e.id == source)
                .ok_or_else(|| not_found("source", source))?;
            // 超出总页数的页没有内容，不必请求
            let to = e.total_pages().map_or(to, |total| to.min(total));
            (from.max(1)..=to)
                .filter(|p| !e.pages.contains_key(p))
                .collect()
        };
        self.load_pages(session, source, pages, Trigger::Auto).await
    }

    /// 加载全部页（`parse.load_all`），最多 `cap` 页（#489 的前置条件；R5 §6.2 第 6 项要求有上限）。
    ///
    /// # Errors
    ///
    /// 会话或来源不存在。
    pub async fn load_all(
        &self,
        session: SessionId,
        source: SourceId,
        cap: u32,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        let (op, cancel, done) = self.begin_op(&s);
        let app = self.clone();
        self.spawn(async move {
            let interval = Duration::from_millis(app.config().parse.page_interval_ms);
            let mut loaded = 0;
            let mut result = Ok(());
            while loaded < cap && !cancel.is_cancelled() {
                let next = lock(&s.sources).iter().find(|e| e.id == source).and_then(SourceEntry::next_page);
                let Some(page) = next else { break };
                if loaded > 0 {
                    tokio::select! { () = cancel.cancelled() => break, () = tokio::time::sleep(interval) => {} }
                }
                if let Err(e) = app.load_one(&s, source, page, Trigger::Auto, op, &cancel).await {
                    result = Err(e);
                    break;
                }
                loaded += 1;
                app.publish(session, Some(op), EventKind::OperationProgress, json!({"done": loaded, "total": cap, "unit": "page", "current": source, "stage": "load"}));
            }
            app.finish_op(session, op, &done, &result);
        });
        Ok(op)
    }

    async fn load_pages(
        &self,
        session: SessionId,
        source: SourceId,
        pages: Vec<u32>,
        trigger: Trigger,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        if !lock(&s.sources).iter().any(|e| e.id == source) {
            return Err(not_found("source", source));
        }
        let (op, cancel, done) = self.begin_op(&s);
        let app = self.clone();
        self.spawn(async move {
            let interval = Duration::from_millis(app.config().parse.page_interval_ms);
            let total = pages.len();
            let mut result = Ok(());
            for (i, page) in pages.into_iter().enumerate() {
                if cancel.is_cancelled() {
                    break;
                }
                if i > 0 {
                    tokio::select! { () = cancel.cancelled() => break, () = tokio::time::sleep(interval) => {} }
                }
                if let Err(e) = app.load_one(&s, source, page, trigger, op, &cancel).await {
                    result = Err(e);
                    break;
                }
                app.publish(session, Some(op), EventKind::OperationProgress, json!({"done": i + 1, "total": total, "unit": "page", "current": source, "stage": "load"}));
            }
            app.finish_op(session, op, &done, &result);
        });
        Ok(op)
    }

    /// 重新拉取（`parse.refresh`）：重新加载已加载的各页，按稳定 ID 合并，前端的勾选状态不丢。
    ///
    /// # Errors
    ///
    /// 会话不存在。
    pub async fn refresh(
        &self,
        session: SessionId,
        source: Option<SourceId>,
    ) -> Result<OperationId, CoreError> {
        let s = self.session(session)?;
        let todo: Vec<(SourceId, Vec<u32>)> = lock(&s.sources)
            .iter()
            .filter(|e| source.is_none_or(|id| id == e.id))
            .map(|e| {
                let mut pages: Vec<u32> = e.pages.keys().copied().collect();
                if pages.is_empty() {
                    pages.clone_from(&e.dormant_pages);
                }
                if pages.is_empty() {
                    pages.push(1);
                }
                (e.id, pages)
            })
            .collect();
        // 刷新后条目可能变化，取流缓存一并作废
        lock(&s.streams).clear();
        let (op, cancel, done) = self.begin_op(&s);
        let app = self.clone();
        self.spawn(async move {
            for (id, pages) in todo {
                for p in pages {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let _ = app.load_one(&s, id, p, Trigger::Manual, op, &cancel).await;
                }
            }
            s.dormant.store(false, Ordering::SeqCst);
            app.finish_op(session, op, &done, &Ok(()));
        });
        Ok(op)
    }

    /// 让会话休眠：释放节点明细，只保留查询、已加载页码与摘要（W6）。再次访问时用 [`App::refresh`] 恢复。
    ///
    /// # Errors
    ///
    /// 会话不存在。
    pub async fn make_dormant(&self, session: SessionId) -> Result<(), CoreError> {
        let s = self.session(session)?;
        for e in lock(&s.sources).iter_mut() {
            e.dormant_pages = e.pages.keys().copied().collect();
            e.pages.clear();
        }
        lock(&s.streams).clear();
        s.dormant.store(true, Ordering::SeqCst);
        self.publish(session, None, EventKind::SessionDormant, json!({}));
        Ok(())
    }

    /// 让超过 `parse.dormant_after_minutes` 没有访问的会话休眠，返回休眠的会话数。
    pub async fn sweep_dormant(&self) -> usize {
        let limit = Duration::from_secs(u64::from(self.config().parse.dormant_after_minutes) * 60);
        let idle: Vec<SessionId> = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .filter(|s| {
                !s.private
                    && !s.dormant.load(Ordering::SeqCst)
                    && lock(&s.last_access).elapsed() >= limit
            })
            .map(|s| s.id)
            .collect();
        for id in &idle {
            let _ = self.make_dormant(*id).await;
        }
        idle.len()
    }

    /// 加载一页并发出事件。
    #[tracing::instrument(name = "parse", skip_all, fields(session_id = %s.id, source_id = %source))]
    #[allow(clippy::too_many_lines)] // 加载 → 合并 → 依次发出四类事件，拆开反而难以看清事件顺序
    async fn load_one(
        &self,
        s: &Arc<Session>,
        source: SourceId,
        page: u32,
        trigger: Trigger,
        op: OperationId,
        cancel: &CancellationToken,
    ) -> Result<(), CoreError> {
        let session = s.id;
        let opts = {
            let mut sources = lock(&s.sources);
            let e = sources
                .iter_mut()
                .find(|e| e.id == source)
                .ok_or_else(|| not_found("source", source))?;
            if trigger == Trigger::Auto && self.risk_paused() {
                e.state = SourceState::Paused;
                drop(sources);
                self.emit_state(s, source, op);
                return Err(CoreError::new(
                    ErrorCode::Risk412,
                    "automatic loading paused by risk control",
                ));
            }
            if let Some(kind) = e.link_kind.filter(|k| s.denied.contains(k)) {
                let err = denied_link(kind);
                e.state = SourceState::Failed;
                e.error = Some(err.clone());
                drop(sources);
                self.emit_state(s, source, op);
                return Err(err);
            }
            e.state = SourceState::Loading;
            ParseOptions {
                page,
                ..e.opts.clone()
            }
        };
        self.emit_state(s, source, op);
        let input = lock(&s.sources)
            .iter()
            .find(|e| e.id == source)
            .map(|e| e.input.clone())
            .unwrap_or_default();
        let before: HashSet<NodeId> = self.node_ids(s, source);
        let result = tokio::select! {
            () = cancel.cancelled() => Err(CoreError::new(ErrorCode::Internal, "cancelled").with("cancelled", true)),
            r = bili23_api::parse::parse(&self.inner.api, &input, &opts) => r,
        };
        let result = match result {
            Ok(Outcome::Source(p)) if s.denied.contains(&p.link_kind) => {
                Err(denied_link(p.link_kind))
            }
            r => r,
        };
        match &result {
            Ok(Outcome::Source(p)) => {
                tracing::info!(page, url_kind = ?p.link_kind, items = p.root.items().len(), "source loaded");
            }
            Ok(_) => tracing::info!(page, "source loaded"),
            Err(e) if e.context.contains_key("cancelled") => {}
            Err(e) => {
                tracing::warn!(page, code = %e.code, dev_message = %e.dev_message, "source failed");
            }
        }
        let mut hint = None;
        let outcome = {
            let mut sources = lock(&s.sources);
            let e = sources
                .iter_mut()
                .find(|e| e.id == source)
                .ok_or_else(|| not_found("source", source))?;
            match result {
                Ok(Outcome::Source(parsed)) => {
                    s.adopt_title(&e.input, &parsed.title);
                    e.pages.insert(page, *parsed);
                    e.state = SourceState::Loaded;
                    e.error = None;
                    Ok(())
                }
                Ok(Outcome::Interactive(info)) => {
                    e.state = SourceState::Loaded;
                    // 来源先只有剧情图这个根分组，节点由 `parse.explore_interactive` 增量探查后追加；
                    // 刷新时已探查到的节点保留（同一稿件）
                    let keep = e.pages.get(&page).is_some_and(|p| {
                        p.category == bili23_api::interactive::CATEGORY
                            && e.interactive.as_ref().is_some_and(|i| i.bvid == info.bvid)
                    });
                    if !keep {
                        e.pages.insert(
                            page,
                            bili23_api::interactive::placeholder(&info, Vec::new()),
                        );
                        e.explored = false;
                    }
                    s.adopt_title(&e.input, &info.title);
                    e.interactive = Some(info.clone());
                    hint = Some(
                        json!({"interactive_explorable": {"aid": info.aid, "bvid": info.bvid, "cid": info.cid, "title": info.title}}),
                    );
                    Ok(())
                }
                Ok(Outcome::Redirect(to)) => {
                    e.state = SourceState::Failed;
                    let err = CoreError::new(ErrorCode::ParseUnsupported, "unexpected redirect")
                        .with("to", to);
                    e.error = Some(err.clone());
                    Err(err)
                }
                // 取消翻页：已加载的内容还在，不算来源失败
                Err(err) if cancel.is_cancelled() && !e.pages.is_empty() => {
                    e.state = SourceState::Loaded;
                    e.error = None;
                    Err(err)
                }
                Err(err) => {
                    e.state = if is_risk(err.code) {
                        SourceState::Paused
                    } else {
                        SourceState::Failed
                    };
                    e.error = Some(err.clone());
                    Err(err)
                }
            }
        };
        if outcome.is_ok() && trigger == Trigger::Manual {
            self.clear_risk();
            self.apply_hold();
        }
        if outcome.is_ok() {
            let nodes = self.source_nodes(s, source);
            let new: Vec<&NodeView> = nodes
                .iter()
                .filter(|n| !before.contains(&n.node_id))
                .collect();
            self.publish(
                session,
                Some(op),
                EventKind::NodesAppended,
                json!({"source_id": source, "page": page, "nodes": new}),
            );
            let mode = self.config().parse.default_selection;
            let (sum, total_pages) = {
                let sources = lock(&s.sources);
                let e = sources.iter().find(|e| e.id == source);
                (
                    e.map(|e| summary(e, &nodes, mode)),
                    e.and_then(SourceEntry::total_pages),
                )
            };
            if let Some(sum) = &sum {
                self.publish(
                    session,
                    Some(op),
                    EventKind::PaginationChanged,
                    json!({"source_id": source, "loaded_pages": sum.loaded_pages, "total_pages": total_pages, "loaded_items": sum.item_count, "exhausted": sum.exhausted}),
                );
                let kind = match &sum.target {
                    TargetState::Located { .. } => Some(EventKind::TargetLocated),
                    TargetState::Pending => Some(EventKind::TargetPending),
                    TargetState::Unresolvable => Some(EventKind::TargetUnresolvable),
                    TargetState::None => None,
                };
                if let Some(kind) = kind {
                    self.publish(
                        session,
                        Some(op),
                        kind,
                        json!({"source_id": source, "target": sum.target}),
                    );
                }
            }
        }
        self.emit_state_with(s, source, op, hint);
        outcome
    }

    /// 目标在后续页时，自动连续加载直到命中，最多 `parse.auto_locate_max_pages` 页（W7-3）。
    async fn auto_locate(
        &self,
        s: &Arc<Session>,
        source: SourceId,
        op: OperationId,
        cancel: &CancellationToken,
    ) {
        let cfg = self.config().parse;
        let interval = Duration::from_millis(cfg.page_interval_ms);
        for _ in 1..cfg.auto_locate_max_pages {
            let (pending, next) = {
                let nodes = self.source_nodes(s, source);
                let sources = lock(&s.sources);
                let Some(e) = sources.iter().find(|e| e.id == source) else {
                    return;
                };
                (locate(e, &nodes) == TargetState::Pending, e.next_page())
            };
            let Some(page) = next.filter(|_| pending) else {
                return;
            };
            tokio::select! { () = cancel.cancelled() => return, () = tokio::time::sleep(interval) => {} }
            if self
                .load_one(s, source, page, Trigger::Auto, op, cancel)
                .await
                .is_err()
            {
                return;
            }
        }
        let still = {
            let nodes = self.source_nodes(s, source);
            let sources = lock(&s.sources);
            sources
                .iter()
                .find(|e| e.id == source)
                .map(|e| (locate(e, &nodes) == TargetState::Pending, e.total_pages()))
        };
        if let Some((true, total)) = still {
            self.emit_state_with(
                s,
                source,
                op,
                Some(json!({"pagination_suggested": {"total_pages": total}})),
            );
        }
    }

    fn emit_state(&self, s: &Arc<Session>, source: SourceId, op: OperationId) {
        self.emit_state_with(s, source, op, None);
    }

    pub(crate) fn emit_state_with(
        &self,
        s: &Arc<Session>,
        source: SourceId,
        op: OperationId,
        hint: Option<Value>,
    ) {
        let nodes = self.source_nodes(s, source);
        let mode = self.config().parse.default_selection;
        let sum = lock(&s.sources)
            .iter()
            .find(|e| e.id == source)
            .map(|e| summary(e, &nodes, mode));
        if let Some(sum) = sum {
            let hints: Vec<Value> = hint.into_iter().collect();
            self.publish(
                s.id,
                Some(op),
                EventKind::SourceStateChanged,
                json!({"source_id": source, "state": sum.state, "summary": sum, "hints": hints}),
            );
        }
    }

    fn other_keys(
        sources: &[SourceEntry],
        session: SessionId,
        except: SourceId,
    ) -> HashSet<SourceKey> {
        sources
            .iter()
            .filter(|e| e.id != except)
            .flat_map(|e| build_nodes(session, e, &HashSet::new(), Viewer::default()))
            .filter_map(|n| n.item.and_then(|i| i.source_key))
            .collect()
    }

    pub(crate) fn source_nodes(&self, s: &Session, source: SourceId) -> Vec<NodeView> {
        let sources = lock(&s.sources);
        let others = Self::other_keys(&sources, s.id, source);
        sources
            .iter()
            .find(|e| e.id == source)
            .map(|e| build_nodes(s.id, e, &others, self.viewer()))
            .unwrap_or_default()
    }

    /// 会话的全部节点。
    pub(crate) fn all_nodes(&self, s: &Session) -> Vec<NodeView> {
        let sources = lock(&s.sources);
        sources
            .iter()
            .flat_map(|e| {
                build_nodes(
                    s.id,
                    e,
                    &Self::other_keys(&sources, s.id, e.id),
                    self.viewer(),
                )
            })
            .collect()
    }

    pub(crate) fn node_ids(&self, s: &Session, source: SourceId) -> HashSet<NodeId> {
        self.source_nodes(s, source)
            .into_iter()
            .map(|n| n.node_id)
            .collect()
    }

    /// 会话快照（`parse.session_snapshot`）：附带取快照时的 `seq`，订阅时传入它即可无缝衔接增量（ADR-006）。
    /// `range` 按投影后的节点下标截取（虚拟列表）。
    ///
    /// # Errors
    ///
    /// 会话不存在。
    pub async fn session_snapshot(
        &self,
        session: SessionId,
        projection: Projection,
        range: Option<std::ops::Range<usize>>,
    ) -> Result<SessionSnapshot, CoreError> {
        let s = self.session(session)?;
        let mode = self.config().parse.default_selection;
        let (mut all, sums, seq) = {
            let sources = lock(&s.sources);
            // seq 在持有来源锁时读取：之后的变化都会在快照之后发出对应的事件
            let seq = self.inner.events.seq(Some(session));
            let mut all = Vec::new();
            let mut sums = Vec::new();
            for e in sources.iter() {
                let others = Self::other_keys(&sources, session, e.id);
                let nodes = build_nodes(session, e, &others, self.viewer());
                sums.push(summary(e, &nodes, mode));
                all.extend(nodes);
            }
            (all, sums, seq)
        };
        if projection == Projection::Items {
            all.retain(|n| n.item.is_some());
        }
        let total = all.len();
        let r = range.unwrap_or(0..total);
        let start = r.start.min(total);
        let end = r.end.min(total).max(start);
        let mut nodes = all[start..end].to_vec();
        self.fill_item_states(&s, &mut nodes).await;
        let title = lock(&s.title).clone();
        Ok(SessionSnapshot {
            session_id: session,
            title,
            seq,
            dormant: s.dormant.load(Ordering::SeqCst),
            sources: sums,
            nodes,
            total_nodes: total,
            range_start: start,
        })
    }

    /// 节点详情与它引用的元数据快照（`parse.node_detail`）。列表里展开过的条目，在列表的元数据之上补上稿件自己的。
    ///
    /// # Errors
    ///
    /// 会话或节点不存在。
    pub async fn node_detail(
        &self,
        session: SessionId,
        node: NodeId,
    ) -> Result<(NodeView, Option<Value>), CoreError> {
        let s = self.session(session)?;
        let sources = lock(&s.sources);
        for e in sources.iter() {
            let others = Self::other_keys(&sources, session, e.id);
            if let Some(n) = build_nodes(session, e, &others, self.viewer())
                .into_iter()
                .find(|n| n.node_id == node)
            {
                let meta = e.node_meta(&n);
                return Ok((n, meta));
            }
        }
        Err(not_found("node", node))
    }

    /// 条目的标签（`parse.node_tags`），只有投稿有；其他条目为空。每次调用发一个请求。
    ///
    /// # Errors
    ///
    /// 会话或节点不存在；网络、风控与接口错误。
    pub async fn node_tags(
        &self,
        session: SessionId,
        node: NodeId,
    ) -> Result<Vec<String>, CoreError> {
        let (view, _) = self.node_detail(session, node).await?;
        match view.item {
            Some(it) if it.item.content == ContentKind::Ugc && !it.item.bvid.is_empty() => {
                Ok(bili23_api::extras::tags(&self.inner.api, &it.item.bvid)
                    .await?
                    .names())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// 二次解析未展开的条目（`parse.resolve_nodes`，长操作）：按 BV 号请求稿件详情，展开后节点 ID 不变。
    ///
    /// # Errors
    ///
    /// 会话不存在。
    pub async fn resolve_nodes(
        &self,
        session: SessionId,
        node_ids: Vec<NodeId>,
    ) -> Result<OperationId, CoreError> {
        Ok(self.resolve_in(self.session(session)?, node_ids))
    }

    /// [`App::resolve_nodes`] 的实现。不更新会话的最近访问时间（后台展开也用它）。
    pub(crate) fn resolve_in(&self, s: Arc<Session>, node_ids: Vec<NodeId>) -> OperationId {
        let (op, cancel, done) = self.begin_op(&s);
        let app = self.clone();
        self.spawn(async move {
            let mut result = Ok(());
            for node in node_ids {
                if cancel.is_cancelled() {
                    break;
                }
                let found = {
                    let sources = lock(&s.sources);
                    sources.iter().find_map(|e| {
                        build_nodes(s.id, e, &HashSet::new(), Viewer::default())
                            .into_iter()
                            .find(|n| {
                                n.node_id == node
                                    && n.item.as_ref().is_some_and(|i| i.item.unresolved)
                            })
                            .map(|n| (e.id, n.item.map(|i| i.item.bvid).unwrap_or_default()))
                    })
                };
                let Some((source, bvid)) = found else {
                    continue;
                };
                let url = format!("{}{bvid}", bili23_api::endpoints::VIDEO_PAGE);
                // 只要这个稿件本身（它属于合集时不展开整个合集，草案 01 §3.4）
                let opts = ParseOptions {
                    target_bvid: Some(bvid.clone()),
                    ..ParseOptions::default()
                };
                match bili23_api::parse::parse(&app.inner.api, &url, &opts).await {
                    Ok(Outcome::Source(mut p)) => {
                        let parts: Vec<_> = p.root.items().into_iter().cloned().collect();
                        if let Some(e) = lock(&s.sources).iter_mut().find(|e| e.id == source) {
                            if !p.metas.is_empty() {
                                e.resolved_metas.insert(node, p.metas.swap_remove(0));
                            }
                            e.resolved.insert(node, parts);
                        }
                        lock(&s.streams).remove(&node);
                        let nodes = app.source_nodes(&s, source);
                        let changed: Vec<&NodeView> = nodes
                            .iter()
                            .filter(|n| n.node_id == node || n.parent_id == Some(node))
                            .collect();
                        app.publish(
                            s.id,
                            Some(op),
                            EventKind::NodesUpdated,
                            json!({"source_id": source, "node_ids": [node], "nodes": changed}),
                        );
                    }
                    Ok(_) => {}
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
            app.finish_op(s.id, op, &done, &result);
        });
        op
    }

    /// 当前会话（按标签顺序）的保存形式（W6）。
    pub(crate) fn saved_sessions(&self) -> Vec<SavedSession> {
        let order = lock(&self.inner.order).clone();
        let sessions = self
            .inner
            .sessions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        order
            .iter()
            .filter_map(|id| sessions.get(id))
            .map(|s| SavedSession {
                title: lock(&s.title).clone(),
                policy: s.policy,
                sources: lock(&s.sources)
                    .iter()
                    .map(|e| {
                        let mut pages: Vec<u32> = e.pages.keys().copied().collect();
                        if pages.is_empty() {
                            pages.clone_from(&e.dormant_pages);
                        }
                        SavedSource {
                            input: e.input.clone(),
                            pages,
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    /// 恢复上次保存的会话（只在打开了 `parse.restore_sessions` 时有内容）：重建会话并重新解析各来源已加载的页。
    /// 调用过它的宿主在退出时保存会话；没有调用过的（命令行、MCP）不动保存的内容。
    pub async fn restore_sessions(&self) -> Vec<SessionId> {
        self.inner
            .owns_sessions
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let mut out = Vec::new();
        for saved in crate::persist::load_sessions(self) {
            let id = self
                .open_session(Some(saved.title.clone()), saved.policy)
                .await;
            let inputs: Vec<String> = saved.sources.iter().map(|x| x.input.clone()).collect();
            if let Ok((op, sources)) = self.add_sources(id, inputs).await {
                self.wait_operation(op).await;
                for (src, sv) in sources.iter().zip(&saved.sources) {
                    for p in sv.pages.iter().filter(|p| **p > 1) {
                        if let Ok(op) = self.load_page(id, *src, *p).await {
                            self.wait_operation(op).await;
                        }
                    }
                }
            }
            out.push(id);
        }
        out
    }

    /// 某个会话中各来源的 ID（按添加顺序）。
    ///
    /// # Errors
    ///
    /// 会话不存在。
    pub async fn source_ids(&self, session: SessionId) -> Result<Vec<SourceId>, CoreError> {
        Ok(lock(&self.session(session)?.sources)
            .iter()
            .map(|e| e.id)
            .collect())
    }

    pub(crate) fn with_sources<R>(
        &self,
        session: SessionId,
        f: impl FnOnce(&[SourceEntry]) -> R,
    ) -> Result<R, CoreError> {
        let s = self.session(session)?;
        let sources = lock(&s.sources);
        Ok(f(&sources))
    }
}

/// 批量模式下投稿链接的目标稿件（`TargetOnly`）。
fn target_bvid(input: &str) -> Option<String> {
    match bili23_api::url::recognize(input).ok()?.target {
        LinkTarget::Video {
            video: VideoRef::Bvid(b),
            ..
        } => Some(b),
        LinkTarget::Video {
            video: VideoRef::Aid(a),
            ..
        } => bili23_api::bvid::aid_to_bvid(a),
        _ => None,
    }
}

/// 会话中正在进行的长操作表（`Inner::ops`）。
pub(crate) type Ops = Mutex<HashMap<OperationId, OpHandle>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_target() {
        assert_eq!(
            target_bvid("https://www.bilibili.com/video/BV1GJ411x7h7").as_deref(),
            Some("BV1GJ411x7h7")
        );
        assert_eq!(
            target_bvid("https://www.bilibili.com/video/av80433022").as_deref(),
            Some("BV1GJ411x7h7")
        );
        assert_eq!(target_bvid("https://space.bilibili.com/1"), None);
        assert_eq!(target_bvid("nonsense"), None);
        assert!(is_risk(ErrorCode::Risk412) && !is_risk(ErrorCode::NetTimeout));
    }
}
