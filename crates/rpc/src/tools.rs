//! 13 个工具的实现（清单第 3 节、ADR-010 §4）：由 `bili23-app` 的用例组合而成，与协议无关。
//!
//! - 解析会话由 [`Tools`] 自己保管，最多 [`MAX_SESSIONS`] 个，超出时关闭最久没用的；不属于它的会话（界面的标签页）
//!   访问不到；
//! - 长操作按 `operation_id` 等待，一次调用最多等 [`MAX_WAIT`]，没有完成就返回 `in_progress`，操作在后台继续；
//! - 处于风控暂停时，会发请求或恢复下载的工具一律拒绝：这些用例会把调用当作用户的手动操作而解除暂停。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bili23_app::tasks::TaskMode;
use bili23_app::{App, Filter, Subscription, links};
use bili23_domain::{
    CoreError, CreateOptions, DedupAction, DedupPolicy, ErrorCategory, ErrorCode, EventKind,
    ExpandPolicy, ExtrasOverride, ItemAccess, LibraryWorksQuery, LinkKind, NodeId, NodeView,
    OperationId, Projection, SessionId, SourceId, SourceState, StreamPreference, StreamSelection,
    TaskId, TaskListQuery, TaskRejection, TaskSort, TaskState, WorkSort,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use tokio::sync::OnceCell;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::params as p;
use crate::view as v;

/// 最多同时保留的解析会话数。
pub const MAX_SESSIONS: usize = 8;
/// 一次调用最多等待长操作多久：客户端一般在 60 秒左右超时。
pub const MAX_WAIT: Duration = Duration::from_secs(50);
/// 一次最多创建的下载数、最多操作的任务数。
pub const MAX_BATCH: usize = 200;
/// 操作任务之后最多等新状态写进库多久。
const MAX_APPLY: Duration = Duration::from_secs(2);
/// 一次解析最多的链接数。
const MAX_LINKS: usize = 10;
/// 一次最多加载的页数。
const MAX_PAGES: u32 = 20;
/// 一页结果的上限。
const MAX_LIMIT: usize = 100;

/// 工具没有得出结果。
#[derive(Debug)]
pub enum ToolError {
    /// 没有这个工具
    UnknownTool,
    /// 客户端取消了请求
    Cancelled,
    /// 执行失败，原因交给模型
    Failed(CoreError),
}

impl From<CoreError> for ToolError {
    fn from(e: CoreError) -> Self {
        Self::Failed(e)
    }
}

type ToolResult<T> = Result<T, ToolError>;

/// 进度的接收方：第几次、说明。
pub type Progress = Box<dyn Fn(u64, String) + Send + Sync>;

/// 一次调用的上下文。
pub struct Call {
    /// 客户端取消请求时触发
    pub cancel: CancellationToken,
    /// 客户端要求进度时，收到进度后调用
    pub progress: Option<Progress>,
    /// 等待长操作的截止时间
    pub deadline: Instant,
    steps: std::sync::atomic::AtomicU64,
}

impl Call {
    /// 新的一次调用，从现在起最多等 [`MAX_WAIT`]。
    pub fn new(cancel: CancellationToken, progress: Option<Progress>) -> Self {
        Self {
            cancel,
            progress,
            deadline: Instant::now() + MAX_WAIT,
            steps: std::sync::atomic::AtomicU64::new(0),
        }
    }

    fn report(&self, payload: &Value) {
        let Some(f) = &self.progress else { return };
        let n = self.steps.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let unit = payload["unit"].as_str().unwrap_or("step");
        let done = payload["done"].as_u64().unwrap_or(n);
        f(n, format!("{unit} {done} loaded"));
    }
}

impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call").finish_non_exhaustive()
    }
}

/// 配置 `mcp.*` 中与工具有关的部分。
#[derive(Debug, Clone, Copy, Default, Deserialize)]
struct Settings {
    read_only: bool,
    allow_history: bool,
}

/// 一个由 MCP 打开的解析会话。
#[derive(Debug, Clone, Copy)]
struct Entry {
    id: SessionId,
    /// 上一次调用没有等到结束的操作
    running: Option<OperationId>,
}

/// 长操作的结果。
enum Waited {
    /// 结束；失败时带原因
    Done(Option<CoreError>),
    /// 到截止时间还没有结束，在后台继续
    Running,
}

/// 展开条目的结果。
enum Expanded {
    Ready {
        nodes: Vec<NodeId>,
        failed: Vec<NodeId>,
        error: Option<CoreError>,
    },
    Running,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn bad(field: &str, message: impl Into<String>) -> ToolError {
    CoreError::new(ErrorCode::ArgInvalid, message)
        .with("field", field.to_owned())
        .into()
}

fn parse<T: DeserializeOwned>(args: Map<String, Value>) -> ToolResult<T> {
    serde_json::from_value(Value::Object(args)).map_err(|e| {
        CoreError::new(ErrorCode::ArgInvalid, format!("invalid arguments: {e}")).into()
    })
}

fn task_not_found(id: TaskId) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, "task not found").with("task_id", id.to_string())
}

fn page_limit(field: &str, given: Option<usize>, default: usize) -> ToolResult<usize> {
    let n = given.unwrap_or(default);
    if (1..=MAX_LIMIT).contains(&n) {
        Ok(n)
    } else {
        Err(bad(field, format!("must be between 1 and {MAX_LIMIT}")))
    }
}

/// 库中已有时的策略：跳过，或者两份都留。不会覆盖或替换已有文件，也不询问（ADR-010 §4）。
fn dedup(on_exists: p::OnExists) -> Option<DedupPolicy> {
    DedupPolicy::default().on_exists(match on_exists {
        p::OnExists::Skip => DedupAction::Skip,
        p::OnExists::KeepBoth => DedupAction::DownloadAnyway,
    })
}

fn extras(e: p::Extras) -> Option<ExtrasOverride> {
    let codes = |f: Vec<p::DanmakuFormat>| f.iter().map(|x| x.as_str().to_owned()).collect();
    let o = ExtrasOverride {
        danmaku_formats: e.danmaku_formats.map(codes),
        subtitles: e.subtitles,
        subtitle_format: e.subtitle_format.map(|f| f.as_str().to_owned()),
        subtitle_languages: e.subtitle_languages,
        cover: e.cover,
        cover_format: e.cover_format.map(|f| f.as_str().to_owned()),
        nfo: e.nfo,
        json_metadata: e.json_metadata,
        chapters: e.chapters,
    };
    (o != ExtrasOverride::default()).then_some(o)
}

/// 工具的共同状态。克隆得到的是同一份。
#[derive(Clone)]
pub struct Tools {
    inner: Arc<Inner>,
}

struct Inner {
    app: App,
    /// 命令行 `--read-only`；与配置 `mcp.read_only` 任一打开即生效
    read_only: bool,
    sessions: Mutex<Vec<Entry>>,
    bootstrapped: OnceCell<()>,
}

impl std::fmt::Debug for Tools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tools").finish_non_exhaustive()
    }
}

impl Tools {
    /// 新建。要在 tokio 运行时中调用。
    pub fn new(app: App, read_only: bool) -> Self {
        app.track_item_states();
        Self {
            inner: Arc::new(Inner {
                app,
                read_only,
                sessions: Mutex::default(),
                bootstrapped: OnceCell::new(),
            }),
        }
    }

    pub(crate) fn app(&self) -> &App {
        &self.inner.app
    }

    /// 不管配置如何，本进程自己就要拒绝的工具：没有这个工具，或者带了 `--read-only`。
    pub(crate) fn refuses(&self, name: &str) -> bool {
        crate::catalog::find(name).is_none_or(|d| !d.read_only && self.inner.read_only)
    }

    async fn settings(&self) -> Result<Settings, CoreError> {
        let v = self.app().config_get(Some("mcp")).await?;
        serde_json::from_value(v).map_err(|e| CoreError::new(ErrorCode::CfgInvalid, e.to_string()))
    }

    /// 现在是不是只提供查看类工具，按配置文件此刻的内容。读不了设置时按"是"处理。
    pub async fn read_only(&self) -> bool {
        self.app().reload_external().await;
        self.is_read_only().await
    }

    async fn is_read_only(&self) -> bool {
        self.inner.read_only || self.settings().await.map_or(true, |s| s.read_only)
    }

    /// 执行一个工具，返回结构化的结果。
    ///
    /// # Errors
    ///
    /// 见 [`ToolError`]。
    pub async fn call(
        &self,
        name: &str,
        args: Map<String, Value>,
        call: &Call,
    ) -> ToolResult<Value> {
        let def = crate::catalog::find(name).ok_or(ToolError::UnknownTool)?;
        // 界面或命令行可能在这期间改过设置、换过账号（P7 清单 F3）
        self.app().reload_external().await;
        if !def.read_only && self.is_read_only().await {
            return Err(CoreError::new(
                ErrorCode::PolicyBlocked,
                "read-only mode is on: tools that create or change downloads are turned off",
            )
            .into());
        }
        let out = match name {
            "parse_url" => to_json(self.parse_url(parse(args)?, call).await?),
            "get_items" => to_json(self.get_items(parse(args)?, call).await?),
            "get_stream_options" => to_json(self.stream_options(parse(args)?, call).await?),
            "create_download" => to_json(self.create_download(parse(args)?, call).await?),
            "pause_tasks" => to_json(self.pause(parse(args)?).await?),
            "resume_tasks" => to_json(self.resume(parse(args)?).await?),
            "cancel_tasks" => to_json(self.cancel(parse(args)?).await?),
            "retry_tasks" => to_json(self.retry(parse(args)?).await?),
            "list_tasks" => to_json(self.list_tasks(parse(args)?).await?),
            "get_task" => to_json(self.get_task(&parse(args)?).await?),
            "get_login_status" => {
                let p::NoParams {} = parse(args)?;
                to_json(self.login_status().await?)
            }
            "search_library" => to_json(self.search_library(parse(args)?).await?),
            "get_library_work" => to_json(self.library_work(parse(args)?).await?),
            _ => return Err(ToolError::UnknownTool),
        };
        Ok(out?)
    }

    /// 风控暂停期间不发请求、不恢复下载。
    fn ensure_not_held(&self) -> ToolResult<()> {
        if self.app().risk_paused() {
            return Err(CoreError::new(
                ErrorCode::Risk412,
                "paused because Bilibili is limiting requests",
            )
            .with("paused", true)
            .into());
        }
        Ok(())
    }

    /// 第一次发请求之前初始化风控参数。失败不影响后续请求。
    async fn bootstrap(&self) {
        self.inner
            .bootstrapped
            .get_or_init(|| async {
                self.app().bootstrap().await;
            })
            .await;
    }

    /// 解析之前：初始化风控参数，并查明账号，否则大会员的条目会被标成不能下载。
    async fn prepare(&self) {
        self.bootstrap().await;
        self.app().ensure_account().await;
    }

    // ---- 会话 ----

    /// 打开一个会话；超出上限时关闭最久没用的。
    async fn open(&self) -> Result<SessionId, CoreError> {
        let denied = if self.settings().await?.allow_history {
            Vec::new()
        } else {
            vec![LinkKind::History, LinkKind::WatchLater]
        };
        let id = self
            .app()
            .open_private_session(ExpandPolicy::Natural, denied)
            .await;
        let evicted: Vec<Entry> = {
            let mut s = lock(&self.inner.sessions);
            s.push(Entry { id, running: None });
            let over = s.len().saturating_sub(MAX_SESSIONS);
            s.drain(..over).collect()
        };
        for e in evicted {
            let _ = self.app().close_session(e.id).await;
        }
        Ok(id)
    }

    async fn close(&self, id: SessionId) {
        lock(&self.inner.sessions).retain(|e| e.id != id);
        let _ = self.app().close_session(id).await;
    }

    /// 确认会话是本工具打开的，并记为最近用过。
    fn touch(&self, id: SessionId) -> ToolResult<Entry> {
        let mut s = lock(&self.inner.sessions);
        let Some(at) = s.iter().position(|e| e.id == id) else {
            return Err(CoreError::new(
                ErrorCode::ArgInvalid,
                format!(
                    "session not found: it was closed (only the {MAX_SESSIONS} most recently used are kept), or the application was opened or closed since; call parse_url again"
                ),
            )
            .with("field", "session_id")
            .into());
        };
        let e = s.remove(at);
        s.push(e);
        Ok(e)
    }

    fn set_running(&self, id: SessionId, op: Option<OperationId>) {
        if let Some(e) = lock(&self.inner.sessions).iter_mut().find(|e| e.id == id) {
            e.running = op;
        }
    }

    // ---- 长操作 ----

    /// 订阅会话中长操作的事件：进度，以及结束时的原因。要在开始操作之前订阅。
    fn watch(&self, session: SessionId) -> Subscription {
        self.app().subscribe(
            Filter {
                kinds: vec![EventKind::OperationProgress, EventKind::OperationFinished],
                ..Filter::session(session)
            },
            None,
        )
    }

    /// 等操作结束。到截止时间时操作在后台继续，记在会话上，下一次调用先等它；客户端取消时一并取消操作。
    async fn wait(
        &self,
        call: &Call,
        session: SessionId,
        op: OperationId,
        mut events: Subscription,
    ) -> ToolResult<Waited> {
        self.set_running(session, Some(op));
        let mut error = None;
        let mut open = true;
        let mut take = |e: &bili23_app::Event| {
            if e.scope.operation_id != Some(op) {
                return;
            }
            if e.kind == EventKind::OperationProgress {
                call.report(&e.payload);
            } else if e.kind == EventKind::OperationFinished
                && let Some(x) = e.payload.get("error")
            {
                error = serde_json::from_value::<CoreError>(x.clone()).ok();
            }
        };
        let done = self.app().wait_operation(op);
        tokio::pin!(done);
        loop {
            tokio::select! {
                biased;
                () = call.cancel.cancelled() => {
                    self.app().cancel_operation(op).await;
                    self.set_running(session, None);
                    return Err(ToolError::Cancelled);
                }
                e = events.recv(), if open => match e {
                    Some(e) => take(&e),
                    None => open = false,
                },
                () = &mut done => break,
                () = tokio::time::sleep_until(call.deadline) => return Ok(Waited::Running),
            }
        }
        for e in events.drain() {
            take(&e);
        }
        self.set_running(session, None);
        Ok(Waited::Done(error))
    }

    /// 上一次调用没有等到结束的操作：先等它。返回会话现在能不能用。
    async fn settle(&self, call: &Call, e: Entry) -> ToolResult<bool> {
        let Some(op) = e.running else {
            return Ok(true);
        };
        let events = self.watch(e.id);
        Ok(matches!(
            self.wait(call, e.id, op, events).await?,
            Waited::Done(_)
        ))
    }

    /// 给一个来源再加载至多 `pages` 页。
    async fn load(
        &self,
        call: &Call,
        session: SessionId,
        source: SourceId,
        pages: u32,
    ) -> ToolResult<Waited> {
        let events = self.watch(session);
        let op = self.app().load_all(session, source, pages).await?;
        self.wait(call, session, op, events).await
    }

    /// 把条目换成可以取流、建任务的条目：没有展开的先展开，多P稿件换成各分P。单个条目展开失败（例如稿件已下架）
    /// 不影响其他条目；网络、登录、风控问题对所有条目都一样，直接返回错误。
    async fn expand(
        &self,
        call: &Call,
        session: SessionId,
        ids: &[NodeId],
    ) -> ToolResult<Expanded> {
        let mut failed: Vec<NodeId> = Vec::new();
        let mut error = None;
        loop {
            let r = self.app().expand_nodes(session, ids).await?;
            let pending: Vec<NodeId> = r
                .unresolved
                .into_iter()
                .filter(|n| !failed.contains(n))
                .collect();
            if pending.is_empty() {
                return Ok(Expanded::Ready {
                    nodes: r.node_ids,
                    failed,
                    error,
                });
            }
            self.prepare().await;
            let events = self.watch(session);
            let op = self.app().resolve_nodes(session, pending.clone()).await?;
            let e = match self.wait(call, session, op, events).await? {
                Waited::Running => return Ok(Expanded::Running),
                Waited::Done(e) => e,
            };
            let left = self.app().expand_nodes(session, ids).await?.unresolved;
            let mut left = pending.into_iter().filter(|n| left.contains(n));
            match e {
                // 展开按顺序进行，遇到错误就停下：剩下的第一个就是出错的那个，其余的下一轮再试
                Some(e) => {
                    if matches!(
                        e.category,
                        ErrorCategory::Net | ErrorCategory::Auth | ErrorCategory::Risk
                    ) {
                        return Err(e.into());
                    }
                    failed.extend(left.next());
                    error = Some(e);
                }
                None => failed.extend(left),
            }
        }
    }

    // ---- 解析 ----

    async fn parse_url(&self, a: p::ParseUrl, call: &Call) -> ToolResult<v::ItemsResult> {
        let url = a.url.trim();
        if url.is_empty() {
            return Err(bad("url", "url is empty"));
        }
        if links::find_links(url).len().max(url.lines().count()) > MAX_LINKS {
            return Err(bad(
                "url",
                format!("too many links, at most {MAX_LINKS} in one call"),
            ));
        }
        self.ensure_not_held()?;
        self.prepare().await;
        let session = self.open().await?;
        let events = self.watch(session);
        let (op, _) = self
            .app()
            .add_sources(session, vec![url.to_owned()])
            .await?;
        let done = match self.wait(call, session, op, events).await {
            Ok(w) => matches!(w, Waited::Done(_)),
            Err(e) => {
                self.close(session).await;
                return Err(e);
            }
        };
        let r = self.list(session, None, 0, 50, done, None).await?;
        // 全部失败时没有可用的内容，直接报错；部分失败体现在各来源的 `error` 中
        if done && r.sources.iter().all(|s| s.error.is_some()) {
            let e = self
                .app()
                .session_snapshot(session, Projection::Items, Some(0..0))
                .await?
                .sources
                .into_iter()
                .find_map(|s| s.error)
                .unwrap_or_else(|| {
                    CoreError::new(ErrorCode::ArgInvalidUrl, "no link was recognized")
                });
            self.close(session).await;
            return Err(e.into());
        }
        Ok(r)
    }

    async fn get_items(&self, a: p::GetItems, call: &Call) -> ToolResult<v::ItemsResult> {
        let session = a.session_id.0;
        let limit = page_limit("limit", a.limit, 50)?;
        if a.load_pages > MAX_PAGES {
            return Err(bad("load_pages", format!("must be at most {MAX_PAGES}")));
        }
        let entry = self.touch(session)?;
        let mut done = self.settle(call, entry).await?;
        let mut load_error = None;
        if done && a.load_pages > 0 {
            self.ensure_not_held()?;
            let sources = self
                .app()
                .session_snapshot(session, Projection::Items, Some(0..0))
                .await?
                .sources;
            let only = a.source_id.map(|s| s.0);
            if let Some(id) = only
                && !sources.iter().any(|s| s.source_id == id)
            {
                return Err(bad("source_id", "source not found in this session"));
            }
            for s in sources.iter().filter(|s| {
                only.is_none_or(|id| s.source_id == id)
                    && !s.exhausted
                    && s.state != SourceState::Failed
            }) {
                match self.load(call, session, s.source_id, a.load_pages).await? {
                    Waited::Running => {
                        done = false;
                        break;
                    }
                    Waited::Done(Some(e)) => {
                        load_error = Some(v::ErrorView::from(&e));
                        break;
                    }
                    Waited::Done(None) => {}
                }
            }
        }
        self.list(
            session,
            a.select.as_deref(),
            a.offset,
            limit,
            done,
            load_error,
        )
        .await
    }

    /// 会话中符合选择表达式的一页条目。
    async fn list(
        &self,
        session: SessionId,
        select: Option<&str>,
        offset: usize,
        limit: usize,
        done: bool,
        load_error: Option<v::ErrorView>,
    ) -> ToolResult<v::ItemsResult> {
        let chosen = self
            .app()
            .resolve_selection(session, select.unwrap_or("loaded"))
            .await?
            .node_ids;
        let snap = self
            .app()
            .session_snapshot(session, Projection::Tree, None)
            .await?;
        let nodes: HashMap<NodeId, &NodeView> = snap.nodes.iter().map(|n| (n.node_id, n)).collect();
        let items: Vec<v::ItemView> = chosen
            .iter()
            .skip(offset)
            .take(limit)
            .filter_map(|id| {
                let n = nodes.get(id)?;
                let parent = n.parent_id.and_then(|x| nodes.get(&x).copied());
                v::ItemView::new(self.app(), n, parent)
            })
            .collect();
        let end = offset.saturating_add(limit);
        Ok(v::ItemsResult {
            session_id: session.to_string(),
            status: if done { "ready" } else { "in_progress" }.to_owned(),
            sources: snap.sources.iter().map(v::SourceView::from).collect(),
            items,
            total: chosen.len(),
            next_offset: (end < chosen.len()).then_some(end),
            load_error,
        })
    }

    async fn stream_options(
        &self,
        a: p::GetStreamOptions,
        call: &Call,
    ) -> ToolResult<v::StreamOptionsResult> {
        const MAX: usize = 4;
        let session = a.session_id.0;
        if a.item_ids.is_empty() || a.item_ids.len() > MAX {
            return Err(bad(
                "item_ids",
                format!("pass 1 to {MAX} items in one call"),
            ));
        }
        let entry = self.touch(session)?;
        let running = v::StreamOptionsResult {
            status: "in_progress".to_owned(),
            items: Vec::new(),
            not_queried: Vec::new(),
        };
        if !self.settle(call, entry).await? {
            return Ok(running);
        }
        self.ensure_not_held()?;
        let ids: Vec<NodeId> = a.item_ids.iter().map(|x| x.0).collect();
        let (mut nodes, failed, error) = match self.expand(call, session, &ids).await? {
            Expanded::Running => return Ok(running),
            Expanded::Ready {
                nodes,
                failed,
                error,
            } => (nodes, failed, error),
        };
        if nodes.is_empty() {
            return Err(error
                .unwrap_or_else(|| {
                    CoreError::new(ErrorCode::ResNotFound, "these items cannot be played")
                        .with("item_ids", strings(&failed))
                })
                .into());
        }
        let rest = nodes.split_off(nodes.len().min(MAX));
        self.prepare().await;
        let options = tokio::select! {
            () = call.cancel.cancelled() => return Err(ToolError::Cancelled),
            r = self.app().stream_options(session, nodes, false) => r?,
        };
        let mut items = Vec::with_capacity(options.len());
        for o in options {
            let (view, _) = self.app().node_detail(session, o.node_id).await?;
            let mut out = v::StreamOptionsView::new(&o, view.title);
            if a.include_subtitles && o.error.is_none() {
                match self.app().subtitle_options(session, o.node_id).await {
                    Ok(s) => out.subtitles = Some(s.into_iter().map(Into::into).collect()),
                    // 查不到字幕不影响清晰度的结果
                    Err(e) => tracing::warn!(code = %e.code, "subtitle lookup failed"),
                }
            }
            items.push(out);
        }
        Ok(v::StreamOptionsResult {
            status: "ready".to_owned(),
            items,
            not_queried: strings(&rest),
        })
    }

    // ---- 下载 ----

    /// 选择表达式对应的条目；表达式要求"全部"时先加载剩余的页。`None` 表示还在加载。
    async fn select(
        &self,
        call: &Call,
        session: SessionId,
        expr: &str,
    ) -> ToolResult<Option<Vec<NodeId>>> {
        let mut r = self.app().resolve_selection(session, expr).await?;
        for src in r.needs_loading.clone() {
            if r.node_ids.len() > MAX_BATCH {
                break;
            }
            match self.load(call, session, src, MAX_PAGES).await? {
                Waited::Running => return Ok(None),
                Waited::Done(Some(e)) => return Err(e.into()),
                Waited::Done(None) => {}
            }
            r = self.app().resolve_selection(session, expr).await?;
        }
        if r.node_ids.is_empty() {
            return Err(CoreError::new(
                ErrorCode::ArgBadSelection,
                "the selection matches no item; list the items with get_items",
            )
            .with("select", expr)
            .into());
        }
        if r.node_ids.len() <= MAX_BATCH && !r.needs_loading.is_empty() {
            return Err(CoreError::new(
                ErrorCode::ArgBadSelection,
                "the selection covers pages that are not loaded yet; load them with load_pages of get_items, or select loaded items only",
            )
            .with("select", expr)
            .into());
        }
        Ok(Some(r.node_ids))
    }

    async fn create_download(
        &self,
        a: p::CreateDownload,
        call: &Call,
    ) -> ToolResult<v::CreateResult> {
        let running = || v::CreateResult {
            status: "in_progress".to_owned(),
            ..v::CreateResult::default()
        };
        let too_many = |n: usize| {
            bad(
                "item_ids",
                format!("{n} items requested, at most {MAX_BATCH} in one call; split them up"),
            )
        };
        let session = a.session_id.0;
        let by_id = match (&a.item_ids, &a.select) {
            (Some(ids), None) if !ids.is_empty() => {
                Some(ids.iter().map(|x| x.0).collect::<Vec<_>>())
            }
            (None, Some(_)) => None,
            _ => {
                return Err(bad(
                    "item_ids",
                    "give either item_ids (not empty) or select",
                ));
            }
        };
        if let Some(ids) = by_id.as_ref().filter(|ids| ids.len() > MAX_BATCH) {
            return Err(too_many(ids.len()));
        }
        let entry = self.touch(session)?;
        if !self.settle(call, entry).await? {
            return Ok(running());
        }
        self.ensure_not_held()?;
        let ids = match (by_id, &a.select) {
            (Some(ids), _) => ids,
            (None, expr) => {
                let expr = expr.as_deref().unwrap_or_default();
                match self.select(call, session, expr).await? {
                    Some(ids) => ids,
                    None => return Ok(running()),
                }
            }
        };
        if ids.len() > MAX_BATCH {
            return Err(too_many(ids.len()));
        }
        // 已经下架的条目展开不了，不必为它们发请求
        let (ids, mut failed) = self.split_invalid(session, ids).await?;
        let (nodes, error) = match self.expand(call, session, &ids).await? {
            Expanded::Running => return Ok(running()),
            Expanded::Ready {
                nodes,
                failed: f,
                error,
            } => {
                failed.extend(f);
                (nodes, error)
            }
        };
        if nodes.is_empty() {
            return Err(error
                .unwrap_or_else(|| {
                    CoreError::new(ErrorCode::ResNotFound, "these items are not available")
                        .with("item_ids", strings(&failed))
                })
                .into());
        }
        if nodes.len() > MAX_BATCH {
            return Err(too_many(nodes.len()));
        }
        // 从这里开始不再理会取消：任务要么都建，要么都不建
        let mut out = self
            .create(session, nodes, a.on_exists, self.options(a))
            .await?;
        out.failed_item_ids = strings(&failed);
        out.lookup_error = error.as_ref().map(v::ErrorView::from);
        Ok(out)
    }

    /// 建任务的选项。保存位置与命名规则沿用用户的设置，没有参数能改变它们。
    fn options(&self, a: p::CreateDownload) -> CreateOptions {
        let (video, codec, audio) = (a.video_quality, a.video_codec, a.audio_quality);
        CreateOptions {
            preference: (video.is_some() || codec.is_some() || audio.is_some()).then(|| {
                let user = self.app().stream_preference();
                StreamPreference {
                    video_quality: video.map(|q| q.0.qn()).or(user.video_quality),
                    video_codec: codec.map(|c| c.0.codecid()).or(user.video_codec),
                    audio_quality: audio.map(|q| q.0.id()).or(user.audio_quality),
                    ..user
                }
            }),
            streams: a.streams.map(|s| match s {
                p::Streams::Av => StreamSelection::Av,
                p::Streams::VideoOnly => StreamSelection::VideoOnly,
                p::Streams::AudioOnly => StreamSelection::AudioOnly,
                p::Streams::None => StreamSelection::None,
            }),
            extras: a.extras.and_then(extras),
            non_interactive: true,
            keep_existing: true,
            ..CreateOptions::default()
        }
    }

    async fn create(
        &self,
        session: SessionId,
        nodes: Vec<NodeId>,
        on_exists: p::OnExists,
        opts: CreateOptions,
    ) -> ToolResult<v::CreateResult> {
        let report = self
            .app()
            .task_create(
                session,
                nodes,
                CreateOptions {
                    dedup: dedup(on_exists),
                    ..opts
                },
            )
            .await?;
        self.applied(&report.reused, &[], |s| {
            matches!(s, TaskState::Paused | TaskState::Failed)
        })
        .await?;
        let mut out = v::CreateResult {
            status: "created".to_owned(),
            duplicate_item_ids: strings(&report.duplicates),
            kept_existing: self.views(&report.kept).await?,
            continued: self.views(&report.reused).await?,
            ..v::CreateResult::default()
        };
        let fresh: Vec<TaskId> = report
            .tasks
            .into_iter()
            .filter(|t| !report.reused.contains(t))
            .collect();
        for id in fresh {
            let Some(t) = self.app().task_get(id).await? else {
                continue;
            };
            if t.state == TaskState::Skipped {
                out.already_downloaded.push(v::TaskView::from(&t));
            } else {
                out.created.push(v::TaskView::from(&t));
            }
        }
        Ok(out)
    }

    /// 分出已经失效的条目。
    async fn split_invalid(
        &self,
        session: SessionId,
        ids: Vec<NodeId>,
    ) -> ToolResult<(Vec<NodeId>, Vec<NodeId>)> {
        let snap = self
            .app()
            .session_snapshot(session, Projection::Items, None)
            .await?;
        let invalid: std::collections::HashSet<NodeId> = snap
            .nodes
            .iter()
            .filter(|n| {
                n.item
                    .as_ref()
                    .is_some_and(|i| i.access == ItemAccess::Invalid)
            })
            .map(|n| n.node_id)
            .collect();
        Ok(ids.into_iter().partition(|n| !invalid.contains(n)))
    }

    // ---- 任务 ----

    async fn views(&self, ids: &[TaskId]) -> ToolResult<Vec<v::TaskView>> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(t) = self.app().task_get(*id).await? {
                out.push(v::TaskView::from(&t));
            }
        }
        Ok(out)
    }

    fn task_ids(a: p::TaskIds) -> ToolResult<Vec<TaskId>> {
        if a.task_ids.is_empty() || a.task_ids.len() > MAX_BATCH {
            return Err(bad(
                "task_ids",
                format!("pass 1 to {MAX_BATCH} tasks in one call"),
            ));
        }
        let mut ids: Vec<TaskId> = Vec::with_capacity(a.task_ids.len());
        for id in a.task_ids {
            if !ids.contains(&id.0) {
                ids.push(id.0);
            }
        }
        Ok(ids)
    }

    async fn outcome(
        &self,
        ids: Vec<TaskId>,
        rejected: Vec<TaskRejection>,
    ) -> ToolResult<v::TaskOpResult> {
        let done: Vec<TaskId> = ids
            .into_iter()
            .filter(|id| !rejected.iter().any(|r| r.id == *id))
            .collect();
        let mut refused = Vec::with_capacity(rejected.len());
        for r in rejected {
            refused.push(v::Rejection {
                task_id: r.id.to_string(),
                error: v::ErrorView::from(&self.refusal(r).await?),
            });
        }
        Ok(v::TaskOpResult {
            tasks: self.views(&done).await?,
            rejected: refused,
        })
    }

    /// 引擎只认得还没结束的任务，其余的一律说成"已完成"。这里按库里的记录改成实际的状态，或说明任务不存在。
    async fn refusal(&self, r: TaskRejection) -> ToolResult<CoreError> {
        if r.error.code != ErrorCode::ArgInvalid {
            return Ok(r.error);
        }
        Ok(match self.app().task_get(r.id).await? {
            Some(t) => CoreError::new(
                ErrorCode::ArgInvalid,
                format!("not possible while the task is in state {}", t.state),
            )
            .with("task_id", r.id.to_string())
            .with("state", t.state.as_str()),
            None => task_not_found(r.id),
        })
    }

    /// 引擎分批把任务状态写进库，而查询读的是库：等到各任务离开 `before` 中的状态再返回，否则结果里还是旧的状态。
    /// 至多等 [`MAX_APPLY`]（重试的任务可能马上又失败）。
    async fn applied(
        &self,
        ids: &[TaskId],
        rejected: &[TaskRejection],
        before: fn(TaskState) -> bool,
    ) -> ToolResult<()> {
        let until = Instant::now() + MAX_APPLY;
        for id in ids {
            if rejected.iter().any(|r| r.id == *id) {
                continue;
            }
            while Instant::now() < until
                && self
                    .app()
                    .task_get(*id)
                    .await?
                    .is_some_and(|t| before(t.state))
            {
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }
        Ok(())
    }

    async fn pause(&self, a: p::TaskIds) -> ToolResult<v::TaskOpResult> {
        let ids = Self::task_ids(a)?;
        let r = self.app().task_pause(ids.clone()).await?;
        self.applied(&ids, &r, |s| s != TaskState::Paused && !s.is_terminal())
            .await?;
        self.outcome(ids, r).await
    }

    async fn cancel(&self, a: p::TaskIds) -> ToolResult<v::TaskOpResult> {
        let ids = Self::task_ids(a)?;
        let r = self.app().task_cancel(ids.clone()).await?;
        self.applied(&ids, &r, |s| !s.is_terminal()).await?;
        self.outcome(ids, r).await
    }

    async fn resume(&self, a: p::TaskIds) -> ToolResult<v::TaskOpResult> {
        let ids = Self::task_ids(a)?;
        self.ensure_not_held()?;
        self.app().ensure_tasks_mode(TaskMode::Run).await?;
        let r = self.app().task_resume(ids.clone()).await?;
        self.applied(&ids, &r, |s| s == TaskState::Paused).await?;
        self.outcome(ids, r).await
    }

    async fn retry(&self, a: p::TaskIds) -> ToolResult<v::TaskOpResult> {
        let ids = Self::task_ids(a)?;
        self.ensure_not_held()?;
        self.app().ensure_tasks_mode(TaskMode::Run).await?;
        let r = self.app().task_retry(ids.clone()).await?;
        self.applied(&ids, &r, |s| s == TaskState::Failed).await?;
        self.outcome(ids, r).await
    }

    async fn list_tasks(&self, a: p::ListTasks) -> ToolResult<v::TaskListResult> {
        let limit = page_limit("limit", a.limit.map(|n| n as usize), 20)?;
        let page = self
            .app()
            .task_list(TaskListQuery {
                states: a.states.into_iter().map(|s| s.0).collect(),
                text: a.text.filter(|t| !t.trim().is_empty()),
                sort: a.sort.map_or(TaskSort::Created, |s| s.0),
                descending: !a.ascending,
                after: a.cursor,
                limit: u32::try_from(limit).unwrap_or(20),
            })
            .await?;
        Ok(v::TaskListResult {
            tasks: page.items.iter().map(v::TaskView::from).collect(),
            next_cursor: page.next,
            counts: self
                .app()
                .task_counts()
                .await?
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .map(|(s, n)| (s.to_string(), n))
                .collect(),
            held_by_risk_control: self.app().risk_paused(),
        })
    }

    async fn get_task(&self, a: &p::GetTask) -> ToolResult<v::TaskDetail> {
        let id = a.task_id.0;
        let t = self
            .app()
            .task_get(id)
            .await?
            .ok_or_else(|| task_not_found(id))?;
        Ok(v::TaskDetail::from(&t))
    }

    // ---- 登录与媒体库 ----

    async fn login_status(&self) -> ToolResult<v::LoginResult> {
        self.ensure_not_held()?;
        self.bootstrap().await;
        let s = self.app().login_status().await?;
        Ok(v::LoginResult {
            logged_in: s.logged_in,
            nickname: s.uname.filter(|_| s.logged_in),
            vip: s.vip,
        })
    }

    async fn search_library(&self, a: p::SearchLibrary) -> ToolResult<v::LibraryResult> {
        let limit = page_limit("limit", a.limit.map(|n| n as usize), 20)?;
        let limit = u32::try_from(limit).unwrap_or(20);
        let page = self
            .app()
            .library_works(LibraryWorksQuery {
                text: a.text.filter(|t| !t.trim().is_empty()),
                content_kind: a.content_kind.map(|c| c.0),
                status: a.status.map(|s| s.0),
                flat: false,
                sort: a.sort.map_or(WorkSort::Added, |s| s.0),
                reverse: a.reverse,
                offset: a.offset,
                limit,
            })
            .await?;
        let end = a.offset.saturating_add(limit);
        Ok(v::LibraryResult {
            works: page
                .works
                .iter()
                .map(|w| v::WorkView::new(self.app(), w))
                .collect(),
            total: page.total,
            next_offset: (end < page.total).then_some(end),
        })
    }

    async fn library_work(&self, a: p::GetLibraryWork) -> ToolResult<v::LibraryWorkResult> {
        let limit = page_limit("limit", a.limit, 50)?;
        let d = self.app().library_work(&a.work_id).await?;
        let mut items = Vec::new();
        for it in d.items.iter().skip(a.offset).take(limit) {
            let variants = match self.app().library_item(&it.item_id.to_string()).await {
                Ok(x) => x.variants,
                // 刚被移除
                Err(e) if e.code == ErrorCode::LibNotFound => continue,
                Err(e) => return Err(e.into()),
            };
            items.push(v::LibraryItemView::new(it, &variants));
        }
        let end = a.offset.saturating_add(limit);
        Ok(v::LibraryWorkResult {
            work: v::WorkView::new(self.app(), &d.work),
            url: v::non_empty(&d.meta.url),
            description: v::description(&d.meta.description),
            shared_files: d.files.iter().map(v::LibraryFile::from).collect(),
            items,
            next_offset: (end < d.items.len()).then_some(end),
        })
    }
}

fn strings<T: ToString>(ids: &[T]) -> Vec<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[allow(clippy::needless_pass_by_value)] // 各工具的结果都是临时值
fn to_json<T: serde::Serialize>(v: T) -> Result<Value, CoreError> {
    serde_json::to_value(v).map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))
}
