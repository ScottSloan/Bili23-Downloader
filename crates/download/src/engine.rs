//! 任务调度器（P3 清单第 7 项、Q2、Q6；ADR-003 §1 退出协议；ADR-006 §4 事件分类）。
//!
//! **一个 actor 持有全部任务的运行时状态**，外部操作（建任务、暂停、继续、取消、重试、删除、回答查重问题、关闭）
//! 都是发给它的消息；每个运行中的任务有一个工作者，工作者只通过消息报告"进入下一阶段 / 结束"。
//! 状态只由 actor 修改，迁移前查 [`crate::state::can_transition`]，从结构上避免竞态（Plan 列出的 P3 主要风险）。
//!
//! - **代际计数**：每次启动工作者、暂停、取消都把任务的 `generation` 加一；带旧代际的消息只用来归还名额，
//!   不再改状态（沿用 2.x 的 generation 做法）；
//! - **名额**：下载名额（取流 + 下载阶段）与合并名额（`post_processing`，#490 默认 1）分开计数，进入合并阶段即归还
//!   下载名额；名额只在工作者真正结束时归还，暂停后立刻继续不会出现两个工作者同时写同一个文件；
//! - **持久化**：状态迁移与事件都在 actor 中排队，每个 tick（默认 250 ms）在一个事务中落盘、合并成一条事件推送
//!   （ADR-006"状态迁移类可以批量"）；续传状态由下载器按 2 秒节奏直接落盘；
//! - **进度**：按任务合并为最新值，每个 tick 推送一批（每任务至多 4 Hz，全局每 tick 一条事件），最后一个值必定送达；
//! - **自动重试**：只对可重试的错误，退避 30 → 60 → 120 → 240 → 300 秒封顶，最多 `auto_retry_max` 次；
//!   两次失败之间有进展时计数归零（2.x `downloader.py:776-814`）；
//! - **启动恢复**：进行中的任务回到队列（按偏移续传），等待回答的保持等待，已完成但没入库的补做登记（草案 03 §7）；
//! - **退出**：停止接收 → 取消所有工作者 → 有界等待 → 运行中的任务以 `queued` 落盘。

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_api::net::BoxFuture;
use bili23_domain::{CoreError, ErrorCode, TaskId, TaskProgress, TaskState, TaskTransition};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use crate::fallback::{FallbackOutcome, StreamResolver, download_with_fallback};
use crate::fetch::{FetchConfig, FetchError, Fetcher, ProgressSink, ResumeState};
use crate::state::can_transition;
use crate::tasks_db::{NewTask, StateWrite, TaskRecord, TaskStore};

/// 调度参数。
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// 同时下载的任务数（`download.max_concurrent_tasks`）
    pub max_downloads: usize,
    /// 同时合并的任务数（`postprocess.max_concurrent_ffmpeg`，#490 默认 1）
    pub max_post: usize,
    /// 自动重试的最大次数（`download.auto_retry_max_attempts`，0 表示关闭）
    pub auto_retry_max: u32,
    /// 自动重试的首次退避
    pub retry_base: Duration,
    /// 自动重试的退避上限
    pub retry_cap: Duration,
    /// 下载参数
    pub fetch: FetchConfig,
    /// 回退链是否允许换编码（`download.fallback_other_codec`）
    pub other_codec: bool,
    /// 合并推送与落盘的间隔
    pub tick: Duration,
    /// 启动时不派发（只管理任务状态，P4 清单 Q2）；之后用 [`Engine::set_held`] 放开
    pub start_held: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            max_downloads: 1,
            max_post: 1,
            auto_retry_max: 5,
            retry_base: Duration::from_secs(30),
            retry_cap: Duration::from_secs(300),
            fetch: FetchConfig::default(),
            other_codec: true,
            tick: Duration::from_millis(250),
            start_held: false,
        }
    }
}

/// 交给流水线的任务上下文。
#[derive(Debug, Clone)]
pub struct TaskContext {
    /// 任务记录（启动工作者时的快照）
    pub record: TaskRecord,
    /// 本次工作者的代际
    pub generation: i64,
    /// 用户对查重问题的回答（`task.resolve_conflicts`）
    pub decision: Option<Value>,
    /// 回答是不是刚给出的。暂停、失败或重开程序之后再次取流时沿用以前的回答，此时为 `false`：
    /// 情形可能已经变了，回答不再适用时应当重新判定
    pub decision_is_new: bool,
}

/// 取流阶段的结果。
pub enum ResolveOutcome {
    /// 可以下载：回退链用的解析器，以及最终路径（已经通过媒体库预留）
    Ready {
        /// 各步骤的文件清单
        resolver: Arc<dyn StreamResolver>,
        /// 最终路径（主文件的基名，草案 02 §7.2）
        final_path: Option<String>,
        /// 实际选中的流（结构化，前端展示用）：此后各状态与完成时的附带信息中以 `selected` 给出
        selected: Option<Value>,
    },
    /// 需要用户回答（查重第 2 检查点，草案 03 §6.1）
    Ask {
        /// 问题（结构化，前端据此展示）
        question: Value,
    },
    /// 按策略跳过
    Skip {
        /// 原因（结构化）
        reason: Value,
    },
}

/// 任务流水线中与具体内容相关的部分，由 `bili23-app` 用 api、media、library 实现。
pub trait TaskPipeline: Send + Sync {
    /// 取流、选流、渲染最终路径、查重第 2 检查点。
    fn resolve<'a>(
        &'a self,
        ctx: &'a TaskContext,
    ) -> BoxFuture<'a, Result<ResolveOutcome, CoreError>>;
    /// 合并、附加内容、写元数据标签。返回附加内容的警告（#488：只降级）。
    fn post_process<'a>(
        &'a self,
        ctx: &'a TaskContext,
        files: &'a FallbackOutcome,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<CoreError>, CoreError>>;
    /// 幂等地登记到媒体库（以 `task_id` 为键）。
    fn register<'a>(&'a self, ctx: &'a TaskContext) -> BoxFuture<'a, Result<(), CoreError>>;
    /// 任务被取消或删除：清理临时文件、释放最终路径的预留。**不删除任何成品**（有意差异 D2）。
    fn discard<'a>(&'a self, record: &'a TaskRecord) -> BoxFuture<'a, ()>;
    /// 合并之后、登记之前取一次：实际的最终路径（与取流时定下的不同时，例如覆盖时改用旧文件的基名）
    /// 与给用户的附带说明（例如"没有字幕"）。默认没有。
    fn finished(&self, _id: TaskId) -> Finished {
        Finished::default()
    }
}

/// [`TaskPipeline::finished`] 的结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Finished {
    /// 实际的最终路径（不含扩展名的基名）；`None` 表示与取流时定下的相同
    pub final_path: Option<String>,
    /// 附带说明的稳定代码（例如 `no_subtitles`），写进完成时的 `detail.notes`；不算警告
    pub notes: Vec<String>,
}

/// 事件的去处（`bili23-app` 转成事件封套发布）。
pub trait EngineObserver: Send + Sync {
    /// 一批状态迁移（含新建）。
    fn transitions(&self, batch: Vec<TaskTransition>);
    /// 一批进度。
    fn progress(&self, batch: Vec<TaskProgress>);
    /// 各状态的任务数。
    fn counts(&self, counts: BTreeMap<TaskState, u64>);
    /// 任务被删除。
    fn removed(&self, ids: Vec<TaskId>);
    /// 队列跑空：没有排队或运行中的任务了。
    fn drained(&self);
}

/// 用户对一个查重问题的回答。
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// 任务
    pub id: TaskId,
    /// 回答（结构化，原样交给流水线）
    pub answer: Value,
}

/// 一批操作中被拒绝的任务及原因（其余照常执行）。
pub type Rejected = Vec<(TaskId, CoreError)>;

enum Cmd {
    Create(Vec<NewTask>, oneshot::Sender<Result<(), CoreError>>),
    Pause(Vec<TaskId>, oneshot::Sender<Rejected>),
    Resume(Vec<TaskId>, oneshot::Sender<Rejected>),
    Cancel(Vec<TaskId>, oneshot::Sender<Rejected>),
    /// 任务，以及重试前要换上的任务参数（`None` 为不变）
    Retry(Vec<(TaskId, Option<Value>)>, oneshot::Sender<Rejected>),
    Remove(Vec<TaskId>, oneshot::Sender<Result<Rejected, CoreError>>),
    Decide(Vec<Decision>, oneshot::Sender<Rejected>),
    SetLimits(Option<usize>, Option<usize>),
    SetHeld(bool),
    Sync(oneshot::Sender<()>),
    Busy(oneshot::Sender<bool>),
    Shutdown(Duration, oneshot::Sender<()>),
}

enum Outcome {
    Completed(Vec<CoreError>, Vec<String>),
    Failed(CoreError),
    Ask(Value),
    Skip(Value),
    Cancelled,
}

enum Msg {
    Stage(TaskId, i64, TaskState),
    Selected(TaskId, i64, Value),
    Done(TaskId, i64, Outcome),
    RetryDue(TaskId, i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Download,
    Post,
}

struct Rt {
    record: TaskRecord,
    cancel: Option<CancellationToken>,
    worker: Option<Slot>,
    /// 中止工作者（退出时到了时限还没有停下的）
    abort: Option<tokio::task::AbortHandle>,
    attempts: u32,
    done_at_fail: u64,
    /// 本次尝试中取流阶段给出的 `selected`（每次开始时清空）
    selected: Option<Value>,
}

#[derive(Default)]
struct Hub {
    files: HashMap<TaskId, HashMap<String, (u64, u64)>>,
    dirty: HashSet<TaskId>,
    last: HashMap<TaskId, u64>,
}

impl Hub {
    fn total(&self, id: TaskId) -> (u64, u64) {
        self.files.get(&id).map_or((0, 0), |m| {
            m.values().fold((0, 0), |(d, t), (fd, ft)| (d + fd, t + ft))
        })
    }
}

struct TaskSink {
    id: TaskId,
    store: TaskStore,
    hub: Arc<Mutex<Hub>>,
}

impl ProgressSink for TaskSink {
    fn progress(&self, key: &str, done: u64, total: u64) {
        let mut hub = self
            .hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        hub.files
            .entry(self.id)
            .or_default()
            .insert(key.to_owned(), (done, total));
        hub.dirty.insert(self.id);
    }

    fn persist<'a>(
        &'a self,
        key: &'a str,
        state: &'a ResumeState,
    ) -> BoxFuture<'a, Result<(), CoreError>> {
        Box::pin(
            self.store
                .save_resume(self.id, key.to_owned(), String::new(), state.clone()),
        )
    }
}

struct Deps {
    store: TaskStore,
    fetcher: Fetcher,
    pipeline: Arc<dyn TaskPipeline>,
    observer: Arc<dyn EngineObserver>,
    hub: Arc<Mutex<Hub>>,
    post: Arc<Semaphore>,
}

/// 调度器句柄（可以廉价克隆）。
#[derive(Clone)]
pub struct Engine {
    tx: mpsc::UnboundedSender<Cmd>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn stopped() -> CoreError {
    CoreError::new(ErrorCode::Internal, "task engine has stopped")
}

fn reject(id: TaskId, state: TaskState, op: &str) -> (TaskId, CoreError) {
    (
        id,
        CoreError::new(
            ErrorCode::ArgInvalid,
            format!("cannot {op} a task in state {state}"),
        )
        .with("task_id", id.to_string())
        .with("state", state.as_str())
        .retryable(false),
    )
}

impl Engine {
    /// 启动调度器：读出未完成的任务做恢复，然后开始调度。必须在 tokio 运行时中调用。
    ///
    /// # Errors
    ///
    /// 读写任务库失败。
    pub async fn start(
        store: TaskStore,
        fetcher: Fetcher,
        pipeline: Arc<dyn TaskPipeline>,
        observer: Arc<dyn EngineObserver>,
        cfg: EngineConfig,
    ) -> Result<Self, CoreError> {
        let counts = store.counts().await?;
        let unfinished = store.load_unfinished().await?;
        let mut tasks = HashMap::new();
        let mut queue = VecDeque::new();
        let mut writes = Vec::new();
        let mut register = Vec::new();
        for mut record in unfinished {
            match record.state {
                TaskState::Completed | TaskState::CompletedWithWarnings => {
                    register.push(record);
                    continue;
                }
                s if crate::state::is_running(s) => {
                    record.state = TaskState::Queued;
                    writes.push(StateWrite {
                        id: record.id,
                        state: TaskState::Queued,
                        generation: record.generation,
                        outcome: None,
                        decision: record.decision.clone(),
                    });
                }
                _ => {}
            }
            // 回答了还没轮到就退出的，接着排队
            if record.state == TaskState::Queued
                || (record.state == TaskState::AwaitingDecision && record.decision.is_some())
            {
                queue.push_back(record.id);
            }
            tasks.insert(
                record.id,
                Rt {
                    record,
                    cancel: None,
                    worker: None,
                    abort: None,
                    attempts: 0,
                    done_at_fail: 0,
                    selected: None,
                },
            );
        }
        // 恢复时把进行中的状态改回 queued，然后重新统计各状态的任务数
        store.write_states(writes, now_ms()).await?;
        let counts = store.counts().await.unwrap_or(counts);
        let (tx, rx) = mpsc::unbounded_channel();
        let (mtx, mrx) = mpsc::unbounded_channel();
        let deps = Arc::new(Deps {
            store,
            fetcher,
            pipeline,
            observer,
            hub: Arc::new(Mutex::new(Hub::default())),
            post: Arc::new(Semaphore::new(cfg.max_post.max(1))),
        });
        // 已完成但没入库的任务补做登记（幂等；失败时下次启动再补）
        for record in register {
            let deps = deps.clone();
            tokio::spawn(async move {
                let ctx = TaskContext {
                    generation: record.generation,
                    record,
                    decision: None,
                    decision_is_new: false,
                };
                if deps.pipeline.register(&ctx).await.is_ok() {
                    let _ = deps.store.mark_registered(ctx.record.id).await;
                }
            });
        }
        let held = cfg.start_held;
        let actor = Actor {
            cfg,
            deps,
            tasks,
            queue,
            counts,
            pending: Vec::new(),
            writes: Vec::new(),
            downloads: 0,
            mtx,
            held,
            accepting: true,
            was_active: false,
            touched: false,
            shutdown: None,
        };
        tokio::spawn(actor.run(rx, mrx));
        Ok(Self { tx })
    }

    async fn call<T>(&self, make: impl FnOnce(oneshot::Sender<T>) -> Cmd) -> Result<T, CoreError> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(make(tx)).map_err(|_| stopped())?;
        rx.await.map_err(|_| stopped())
    }

    /// 建任务（一个事务写入）。
    ///
    /// # Errors
    ///
    /// 写入失败；调度器已关闭。
    pub async fn create(&self, tasks: Vec<NewTask>) -> Result<(), CoreError> {
        self.call(|tx| Cmd::Create(tasks, tx)).await?
    }

    /// 暂停。返回被拒绝的任务（例如合并中、已结束）。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn pause(&self, ids: Vec<TaskId>) -> Result<Rejected, CoreError> {
        self.call(|tx| Cmd::Pause(ids, tx)).await
    }

    /// 继续（已暂停 → 排队）。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn resume(&self, ids: Vec<TaskId>) -> Result<Rejected, CoreError> {
        self.call(|tx| Cmd::Resume(ids, tx)).await
    }

    /// 取消。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn cancel(&self, ids: Vec<TaskId>) -> Result<Rejected, CoreError> {
        self.call(|tx| Cmd::Cancel(ids, tx)).await
    }

    /// 重试失败的任务（手动重试会把自动重试的计数清零）。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn retry(&self, ids: Vec<TaskId>) -> Result<Rejected, CoreError> {
        let ids = ids.into_iter().map(|id| (id, None)).collect();
        self.call(|tx| Cmd::Retry(ids, tx)).await
    }

    /// 换上新的任务参数再重试。只对失败的任务生效；被拒绝的任务参数不变。已经下载的部分照常续传。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn retry_with(&self, tasks: Vec<(TaskId, Value)>) -> Result<Rejected, CoreError> {
        let ids = tasks.into_iter().map(|(id, s)| (id, Some(s))).collect();
        self.call(|tx| Cmd::Retry(ids, tx)).await
    }

    /// 删除任务记录（运行中的任务要先暂停或取消）。不删除任何成品文件。
    ///
    /// # Errors
    ///
    /// 写入失败；调度器已关闭。
    pub async fn remove(&self, ids: Vec<TaskId>) -> Result<Rejected, CoreError> {
        self.call(|tx| Cmd::Remove(ids, tx)).await?
    }

    /// 回答查重问题（`task.resolve_conflicts`），被回答的任务回到取流阶段。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn decide(&self, decisions: Vec<Decision>) -> Result<Rejected, CoreError> {
        self.call(|tx| Cmd::Decide(decisions, tx)).await
    }

    /// 运行中修改名额（`None` 表示不变）。
    pub fn set_limits(&self, max_downloads: Option<usize>, max_post: Option<usize>) {
        let _ = self.tx.send(Cmd::SetLimits(max_downloads, max_post));
    }

    /// 暂停 / 恢复派发（P4 清单 Q2、Q3）：暂停期间不再开始新的任务（排队中的保持排队，不改状态），
    /// 已经在运行的任务照常完成。用于"只管理、不运行"的模式与风控暂停。
    pub fn set_held(&self, held: bool) {
        let _ = self.tx.send(Cmd::SetHeld(held));
    }

    /// 屏障：把已经发生、还在攒批的状态变化立即写库并交给观察者（不等下一个 tick），然后返回。
    ///
    /// 状态变化按 tick 批量发出，而风控信号是 412 当时同步送达的；调用方据此判断"还有没有运行中的任务"之前先调用它，
    /// 返回时此前的状态变化都已发出（观察者同步发布）。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn sync(&self) -> Result<(), CoreError> {
        self.call(Cmd::Sync).await
    }

    /// 还有没有事情要做：有工作者在运行，或者有会自己开始的任务（排队，已回答的查重，等待自动重试）。
    /// 暂停派发期间（[`Engine::set_held`]）排队的任务不会开始，不算。
    ///
    /// # Errors
    ///
    /// 调度器已关闭。
    pub async fn is_busy(&self) -> Result<bool, CoreError> {
        self.call(Cmd::Busy).await
    }

    /// 退出协议：停止接收 → 取消所有工作者 → 最多等待 `budget`，还没有停下的直接中止 → 运行中的任务以 `queued` 落盘。
    /// 返回之后不再有工作者写文件，其他进程可以接着下载。
    pub async fn shutdown(&self, budget: Duration) {
        let _ = self.call(|tx| Cmd::Shutdown(budget, tx)).await;
    }
}

#[allow(clippy::struct_excessive_bools)] // 几个互相独立的开关（接收、暂停派发、活跃、触碰），合成状态机反而难读
struct Actor {
    cfg: EngineConfig,
    deps: Arc<Deps>,
    tasks: HashMap<TaskId, Rt>,
    queue: VecDeque<TaskId>,
    counts: BTreeMap<TaskState, u64>,
    pending: Vec<TaskTransition>,
    writes: Vec<StateWrite>,
    downloads: usize,
    mtx: mpsc::UnboundedSender<Msg>,
    accepting: bool,
    /// 暂停派发（[`Engine::set_held`]）
    held: bool,
    was_active: bool,
    /// 上次推送以来有任务进入过排队或运行中的状态（同一个 tick 内跑完的任务也要触发 `drained`）
    touched: bool,
    shutdown: Option<(Instant, oneshot::Sender<()>)>,
}

impl Actor {
    async fn run(
        mut self,
        mut rx: mpsc::UnboundedReceiver<Cmd>,
        mut mrx: mpsc::UnboundedReceiver<Msg>,
    ) {
        let mut tick = tokio::time::interval(self.cfg.tick);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.schedule();
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(c) => self.command(c).await,
                    None => self.begin_shutdown(Duration::ZERO, None),
                },
                Some(m) = mrx.recv() => self.message(m),
                _ = tick.tick() => self.flush().await,
            }
            if let Some((deadline, _)) = &self.shutdown {
                let idle = self.tasks.values().all(|rt| rt.worker.is_none());
                if idle || Instant::now() >= *deadline {
                    self.finish_shutdown().await;
                    return;
                }
            }
        }
    }

    fn transition(&mut self, id: TaskId, to: TaskState, detail: Option<Value>) -> bool {
        let Some(rt) = self.tasks.get_mut(&id) else {
            return false;
        };
        let from = rt.record.state;
        if !can_transition(from, to) {
            return false;
        }
        rt.record.state = to;
        rt.record.outcome.clone_from(&detail);
        if to == TaskState::Queued || crate::state::is_running(to) {
            self.touched = true;
        }
        if let Some(c) = self.counts.get_mut(&from) {
            *c = c.saturating_sub(1);
        }
        *self.counts.entry(to).or_default() += 1;
        self.writes.push(StateWrite {
            id,
            state: to,
            generation: rt.record.generation,
            outcome: detail.clone(),
            decision: rt.record.decision.clone(),
        });
        self.pending.push(TaskTransition {
            id,
            from: Some(from),
            to,
            detail,
        });
        true
    }

    fn bump(&mut self, id: TaskId) {
        if let Some(rt) = self.tasks.get_mut(&id) {
            rt.record.generation += 1;
            if let Some(c) = rt.cancel.take() {
                c.cancel();
            }
        }
    }

    #[allow(clippy::too_many_lines)] // 每种命令一个分支
    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Create(new, reply) => {
                if !self.accepting {
                    let _ = reply.send(Err(stopped()));
                    return;
                }
                let records: Vec<TaskRecord> = new
                    .iter()
                    .map(|t| TaskRecord {
                        id: t.id,
                        state: t.state,
                        generation: 0,
                        title: t.title.clone(),
                        content_kind: t.content_kind,
                        source_key: t.source_key.clone(),
                        batch_id: t.batch_id.clone(),
                        created_at_ms: t.created_at_ms,
                        preview_path: t.preview_path.clone(),
                        final_path: None,
                        spec: t.spec.clone(),
                        outcome: None,
                        decision: None,
                        registered: false,
                    })
                    .collect();
                if let Err(e) = self.deps.store.insert_many(new).await {
                    let _ = reply.send(Err(e));
                    return;
                }
                for record in records {
                    let id = record.id;
                    let state = record.state;
                    *self.counts.entry(state).or_default() += 1;
                    self.pending.push(TaskTransition {
                        id,
                        from: None,
                        to: state,
                        detail: None,
                    });
                    if state == TaskState::Queued {
                        self.queue.push_back(id);
                    }
                    if !state.is_terminal() {
                        self.tasks.insert(
                            id,
                            Rt {
                                record,
                                cancel: None,
                                worker: None,
                                abort: None,
                                attempts: 0,
                                done_at_fail: 0,
                                selected: None,
                            },
                        );
                    }
                }
                let _ = reply.send(Ok(()));
                self.schedule();
            }
            Cmd::Pause(ids, reply) => {
                let mut rejected = Vec::new();
                for id in ids {
                    let state = self.state_of(id);
                    match state {
                        Some(s) if can_transition(s, TaskState::Paused) => {
                            self.bump(id);
                            self.transition(id, TaskState::Paused, None);
                            self.queue.retain(|q| *q != id);
                        }
                        Some(s) => rejected.push(reject(id, s, "pause")),
                        None => rejected.push(reject(id, TaskState::Completed, "pause")),
                    }
                }
                let _ = reply.send(rejected);
            }
            Cmd::Resume(ids, reply) => {
                let mut rejected = Vec::new();
                for id in ids {
                    match self.state_of(id) {
                        Some(TaskState::Paused) => {
                            self.transition(id, TaskState::Queued, None);
                            self.queue.push_back(id);
                        }
                        Some(s) => rejected.push(reject(id, s, "resume")),
                        None => rejected.push(reject(id, TaskState::Completed, "resume")),
                    }
                }
                let _ = reply.send(rejected);
                self.schedule();
            }
            Cmd::Cancel(ids, reply) => {
                let mut rejected = Vec::new();
                for id in ids {
                    match self.state_of(id) {
                        Some(s) if can_transition(s, TaskState::Cancelled) => {
                            self.bump(id);
                            self.transition(id, TaskState::Cancelled, None);
                            self.queue.retain(|q| *q != id);
                            self.discard(id);
                        }
                        Some(s) => rejected.push(reject(id, s, "cancel")),
                        None => rejected.push(reject(id, TaskState::Completed, "cancel")),
                    }
                }
                let _ = reply.send(rejected);
            }
            Cmd::Retry(ids, reply) => {
                let mut rejected = Vec::new();
                for (id, spec) in ids {
                    let in_memory = self.tasks.contains_key(&id);
                    if !in_memory {
                        // 失败的任务不常驻内存：从库中取回
                        match self.deps.store.record(id).await {
                            Ok(Some(record)) if record.state == TaskState::Failed => {
                                self.tasks.insert(
                                    id,
                                    Rt {
                                        record,
                                        cancel: None,
                                        worker: None,
                                        abort: None,
                                        attempts: 0,
                                        done_at_fail: 0,
                                        selected: None,
                                    },
                                );
                            }
                            Ok(Some(record)) => {
                                rejected.push(reject(id, record.state, "retry"));
                                continue;
                            }
                            _ => {
                                rejected.push(reject(id, TaskState::Completed, "retry"));
                                continue;
                            }
                        }
                    }
                    match self.state_of(id) {
                        Some(TaskState::Failed) => {
                            if let Some(spec) = spec {
                                if let Err(e) = self.deps.store.set_spec(id, &spec).await {
                                    rejected.push((id, e));
                                    continue;
                                }
                                if let Some(rt) = self.tasks.get_mut(&id) {
                                    rt.record.spec = spec;
                                }
                            }
                            self.bump(id);
                            if let Some(rt) = self.tasks.get_mut(&id) {
                                rt.attempts = 0;
                            }
                            self.transition(id, TaskState::Queued, None);
                            self.queue.push_back(id);
                        }
                        Some(s) => rejected.push(reject(id, s, "retry")),
                        None => rejected.push(reject(id, TaskState::Completed, "retry")),
                    }
                }
                let _ = reply.send(rejected);
                self.schedule();
            }
            Cmd::Remove(ids, reply) => {
                let mut rejected = Vec::new();
                let mut gone = Vec::new();
                for id in ids {
                    match self.tasks.get(&id) {
                        Some(rt)
                            if rt.worker.is_some() || crate::state::is_running(rt.record.state) =>
                        {
                            rejected.push(reject(id, rt.record.state, "remove"));
                        }
                        Some(rt) => {
                            let state = rt.record.state;
                            if let Some(c) = self.counts.get_mut(&state) {
                                *c = c.saturating_sub(1);
                            }
                            if let Some(rt) = self.tasks.remove(&id) {
                                let deps = self.deps.clone();
                                tokio::spawn(
                                    async move { deps.pipeline.discard(&rt.record).await },
                                );
                            }
                            self.queue.retain(|q| *q != id);
                            gone.push(id);
                        }
                        None => match self.deps.store.record(id).await {
                            Ok(Some(record)) => {
                                if let Some(c) = self.counts.get_mut(&record.state) {
                                    *c = c.saturating_sub(1);
                                }
                                gone.push(id);
                            }
                            Ok(None) => {}
                            Err(e) => {
                                let _ = reply.send(Err(e));
                                return;
                            }
                        },
                    }
                }
                if let Err(e) = self.deps.store.delete(gone.clone()).await {
                    let _ = reply.send(Err(e));
                    return;
                }
                if !gone.is_empty() {
                    self.deps.observer.removed(gone);
                    self.deps.observer.counts(self.counts.clone());
                }
                let _ = reply.send(Ok(rejected));
            }
            Cmd::Decide(decisions, reply) => {
                let mut rejected = Vec::new();
                for d in decisions {
                    match self.tasks.get_mut(&d.id) {
                        Some(rt)
                            if rt.record.state == TaskState::AwaitingDecision
                                && rt.record.decision.is_none() =>
                        {
                            rt.record.decision = Some(d.answer);
                            self.writes.push(StateWrite {
                                id: d.id,
                                state: rt.record.state,
                                generation: rt.record.generation,
                                outcome: rt.record.outcome.clone(),
                                decision: rt.record.decision.clone(),
                            });
                            self.queue.push_front(d.id);
                        }
                        Some(rt) => rejected.push(reject(d.id, rt.record.state, "decide")),
                        None => rejected.push(reject(d.id, TaskState::Completed, "decide")),
                    }
                }
                let _ = reply.send(rejected);
                self.schedule();
            }
            Cmd::SetLimits(downloads, post) => {
                if let Some(n) = downloads {
                    self.cfg.max_downloads = n.max(1);
                }
                if let Some(n) = post.map(|n| n.max(1)) {
                    let old = self.cfg.max_post;
                    if n > old {
                        self.deps.post.add_permits(n - old);
                    } else {
                        self.deps.post.forget_permits(old - n);
                    }
                    self.cfg.max_post = n;
                }
                self.schedule();
            }
            Cmd::SetHeld(held) => {
                self.held = held;
                self.schedule();
            }
            Cmd::Busy(reply) => {
                let _ = reply.send(self.is_busy());
            }
            Cmd::Sync(reply) => {
                self.flush().await;
                let _ = reply.send(());
            }
            Cmd::Shutdown(budget, reply) => self.begin_shutdown(budget, Some(reply)),
        }
    }

    fn state_of(&self, id: TaskId) -> Option<TaskState> {
        self.tasks.get(&id).map(|rt| rt.record.state)
    }

    fn discard(&self, id: TaskId) {
        if let Some(rt) = self.tasks.get(&id) {
            let record = rt.record.clone();
            let deps = self.deps.clone();
            tokio::spawn(async move { deps.pipeline.discard(&record).await });
        }
    }

    fn schedule(&mut self) {
        if !self.accepting || self.held {
            return;
        }
        let mut deferred = Vec::new();
        while self.downloads < self.cfg.max_downloads {
            let Some(id) = self.queue.pop_front() else {
                break;
            };
            let Some(rt) = self.tasks.get(&id) else {
                continue;
            };
            let startable = match rt.record.state {
                TaskState::Queued => true,
                TaskState::AwaitingDecision => rt.record.decision.is_some(),
                _ => false,
            };
            if !startable {
                continue;
            }
            if rt.worker.is_some() {
                // 上一个工作者还没退出（刚暂停又继续）：等它结束后再排
                deferred.push(id);
                continue;
            }
            self.start(id);
        }
        for id in deferred.into_iter().rev() {
            self.queue.push_front(id);
        }
    }

    fn start(&mut self, id: TaskId) {
        self.bump(id);
        let decision_is_new = self.state_of(id) == Some(TaskState::AwaitingDecision);
        if let Some(rt) = self.tasks.get_mut(&id) {
            rt.selected = None;
        }
        if !self.transition(id, TaskState::Resolving, None) {
            return;
        }
        let Some(rt) = self.tasks.get_mut(&id) else {
            return;
        };
        let cancel = CancellationToken::new();
        rt.cancel = Some(cancel.clone());
        rt.worker = Some(Slot::Download);
        self.downloads += 1;
        let ctx = TaskContext {
            record: rt.record.clone(),
            generation: rt.record.generation,
            decision: rt.record.decision.clone(),
            decision_is_new,
        };
        let deps = self.deps.clone();
        let mtx = self.mtx.clone();
        let fetch = self.cfg.fetch.clone();
        let other_codec = self.cfg.other_codec;
        let worker = tokio::spawn(async move {
            let epoch = ctx.generation;
            let span = tracing::info_span!("task", task_id = %id);
            let outcome = work(&ctx, &deps, &mtx, &fetch, other_codec, &cancel)
                .instrument(span)
                .await
                .unwrap_or_else(Outcome::Failed);
            let _ = mtx.send(Msg::Done(id, epoch, outcome));
        });
        rt.abort = Some(worker.abort_handle());
    }

    fn is_busy(&self) -> bool {
        self.tasks.values().any(|rt| {
            rt.worker.is_some()
                || crate::state::is_running(rt.record.state)
                || (!self.held
                    && match rt.record.state {
                        // 留在这里的失败任务都在等待自动重试
                        TaskState::Queued | TaskState::Failed => true,
                        TaskState::AwaitingDecision => rt.record.decision.is_some(),
                        _ => false,
                    })
        })
    }

    fn release(&mut self, id: TaskId) {
        if let Some(rt) = self.tasks.get_mut(&id) {
            if rt.worker.take() == Some(Slot::Download) {
                self.downloads = self.downloads.saturating_sub(1);
            }
            rt.cancel = None;
            rt.abort = None;
        }
    }

    fn current(&self, id: TaskId, epoch: i64) -> bool {
        self.tasks
            .get(&id)
            .is_some_and(|rt| rt.record.generation == epoch)
    }

    fn message(&mut self, m: Msg) {
        match m {
            Msg::Stage(id, epoch, to) => {
                if !self.current(id, epoch) {
                    return;
                }
                if to == TaskState::PostProcessing
                    && let Some(rt) = self.tasks.get_mut(&id)
                    && rt.worker == Some(Slot::Download)
                {
                    rt.worker = Some(Slot::Post);
                    self.downloads = self.downloads.saturating_sub(1);
                }
                let detail = self.selected_detail(id);
                self.transition(id, to, detail);
                self.schedule();
            }
            Msg::Selected(id, epoch, selected) => {
                if self.current(id, epoch)
                    && let Some(rt) = self.tasks.get_mut(&id)
                {
                    rt.selected = Some(selected);
                }
            }
            Msg::Done(id, epoch, outcome) => {
                let current = self.current(id, epoch);
                self.release(id);
                if current {
                    self.finish(id, outcome);
                }
                self.schedule();
            }
            Msg::RetryDue(id, epoch) => {
                if self.current(id, epoch) && self.state_of(id) == Some(TaskState::Failed) {
                    self.transition(id, TaskState::Queued, None);
                    self.queue.push_back(id);
                    self.schedule();
                }
            }
        }
    }

    /// 取流之后各状态的附带信息：`{"selected": …}`（取流阶段没有给出时为 `None`）。
    fn selected_detail(&self, id: TaskId) -> Option<Value> {
        self.tasks
            .get(&id)
            .and_then(|rt| rt.selected.clone())
            .map(|s| json!({ "selected": s }))
    }

    fn finish(&mut self, id: TaskId, outcome: Outcome) {
        match outcome {
            Outcome::Completed(warnings, notes) => {
                let mut detail = self.selected_detail(id);
                if !notes.is_empty() {
                    detail
                        .get_or_insert_with(|| json!({}))
                        .as_object_mut()
                        .map(|o| o.insert("notes".into(), json!(notes)));
                }
                let to = if warnings.is_empty() {
                    TaskState::Completed
                } else {
                    detail
                        .get_or_insert_with(|| json!({}))
                        .as_object_mut()
                        .map(|o| o.insert("warnings".into(), json!(warnings)));
                    TaskState::CompletedWithWarnings
                };
                self.transition(id, to, detail);
                self.tasks.remove(&id);
            }
            Outcome::Skip(reason) => {
                self.transition(id, TaskState::Skipped, Some(reason));
                self.tasks.remove(&id);
            }
            Outcome::Ask(question) => {
                if let Some(rt) = self.tasks.get_mut(&id) {
                    rt.record.decision = None;
                }
                self.transition(id, TaskState::AwaitingDecision, Some(question));
            }
            Outcome::Failed(e) => self.fail(id, &e),
            Outcome::Cancelled => {
                // 当前代际的工作者自己报告取消，只会发生在退出时：回到队列，下次启动续传
                if !self.accepting {
                    self.transition(id, TaskState::Queued, None);
                }
            }
        }
    }

    fn fail(&mut self, id: TaskId, e: &CoreError) {
        let done = self
            .deps
            .hub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .total(id)
            .0;
        let Some(rt) = self.tasks.get_mut(&id) else {
            return;
        };
        if done > rt.done_at_fail {
            rt.attempts = 0;
        }
        rt.done_at_fail = done;
        let auto = e.retryable && rt.attempts < self.cfg.auto_retry_max;
        let mut detail = json!({ "error": e });
        if auto {
            rt.attempts += 1;
            let factor = 2u32.saturating_pow(rt.attempts - 1);
            let wait = (self.cfg.retry_base * factor).min(self.cfg.retry_cap);
            detail["auto_retry_in_secs"] = json!(wait.as_secs_f64());
            let wait_ms = i64::try_from(wait.as_millis()).unwrap_or(i64::MAX);
            detail["auto_retry_at_ms"] = json!(now_ms().saturating_add(wait_ms));
            detail["attempt"] = json!(rt.attempts);
            let epoch = rt.record.generation;
            let mtx = self.mtx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                let _ = mtx.send(Msg::RetryDue(id, epoch));
            });
        }
        self.transition(id, TaskState::Failed, Some(detail));
        if !auto {
            self.tasks.remove(&id);
        }
    }

    async fn flush(&mut self) {
        let writes = std::mem::take(&mut self.writes);
        if !writes.is_empty() {
            // 写库失败不能让调度停下：记下来，下一个 tick 重试
            if let Err(_e) = self.deps.store.write_states(writes.clone(), now_ms()).await {
                self.writes.splice(0..0, writes);
            }
        }
        let batch = std::mem::take(&mut self.pending);
        let changed = !batch.is_empty();
        if changed {
            self.deps.observer.transitions(batch);
        }
        let progress = {
            let mut hub = self
                .deps
                .hub
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let dirty: Vec<TaskId> = hub.dirty.drain().collect();
            let secs = self.cfg.tick.as_secs_f64().max(0.001);
            let mut out = Vec::with_capacity(dirty.len());
            for id in dirty {
                let (done, total) = hub.total(id);
                let last = hub.last.insert(id, done).unwrap_or(done);
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )]
                let speed = (done.saturating_sub(last) as f64 / secs) as u64;
                out.push(TaskProgress {
                    id,
                    done,
                    total,
                    speed_bps: speed,
                });
            }
            // 已经结束的任务不再需要进度缓存
            let live: HashSet<TaskId> = self.tasks.keys().copied().collect();
            hub.files.retain(|id, _| live.contains(id));
            hub.last.retain(|id, _| live.contains(id));
            out
        };
        if !progress.is_empty() {
            self.deps.observer.progress(progress);
        }
        if changed {
            self.counts.retain(|_, n| *n > 0);
            self.deps.observer.counts(self.counts.clone());
            let active = self.tasks.values().any(|rt| {
                rt.record.state == TaskState::Queued || crate::state::is_running(rt.record.state)
            });
            if (self.was_active || self.touched) && !active {
                self.deps.observer.drained();
            }
            self.was_active = active;
            self.touched = false;
        }
    }

    fn begin_shutdown(&mut self, budget: Duration, reply: Option<oneshot::Sender<()>>) {
        self.accepting = false;
        for rt in self.tasks.values() {
            if let Some(c) = &rt.cancel {
                c.cancel();
            }
        }
        if let Some(reply) = reply {
            self.shutdown = Some((Instant::now() + budget, reply));
        } else if self.shutdown.is_none() {
            // 句柄全部丢弃：没有人等待结果
            let (tx, _rx) = oneshot::channel();
            self.shutdown = Some((Instant::now() + budget, tx));
        }
    }

    async fn finish_shutdown(&mut self) {
        for rt in self.tasks.values_mut() {
            if let Some(a) = rt.abort.take() {
                a.abort();
            }
        }
        let running: Vec<TaskId> = self
            .tasks
            .iter()
            .filter(|(_, rt)| crate::state::is_running(rt.record.state))
            .map(|(id, _)| *id)
            .collect();
        for id in running {
            self.transition(id, TaskState::Queued, None);
        }
        self.flush().await;
        if let Some((_, reply)) = self.shutdown.take() {
            let _ = reply.send(());
        }
    }
}

/// 一个任务的工作者：取流 → 下载 → 合并 → 登记。
async fn work(
    ctx: &TaskContext,
    deps: &Arc<Deps>,
    mtx: &mpsc::UnboundedSender<Msg>,
    fetch: &FetchConfig,
    other_codec: bool,
    cancel: &CancellationToken,
) -> Result<Outcome, CoreError> {
    let id = ctx.record.id;
    let epoch = ctx.generation;
    let resolver = match deps.pipeline.resolve(ctx).await? {
        ResolveOutcome::Ready {
            resolver,
            final_path,
            selected,
        } => {
            if let Some(p) = final_path {
                deps.store.set_final_path(id, p).await?;
            }
            if let Some(s) = selected {
                let _ = mtx.send(Msg::Selected(id, epoch, s));
            }
            resolver
        }
        ResolveOutcome::Ask { question } => return Ok(Outcome::Ask(question)),
        ResolveOutcome::Skip { reason } => return Ok(Outcome::Skip(reason)),
    };
    if cancel.is_cancelled() {
        return Ok(Outcome::Cancelled);
    }
    let _ = mtx.send(Msg::Stage(id, epoch, TaskState::Downloading));
    let resume = deps.store.load_resume(id).await?;
    let sink: Arc<dyn ProgressSink> = Arc::new(TaskSink {
        id,
        store: deps.store.clone(),
        hub: deps.hub.clone(),
    });
    let files = match download_with_fallback(
        &deps.fetcher,
        &*resolver,
        resume,
        sink,
        fetch,
        other_codec,
        cancel,
    )
    .await
    {
        Ok(f) => f,
        Err(FetchError::Cancelled) => return Ok(Outcome::Cancelled),
        Err(FetchError::Failed(e)) => return Err(e),
    };
    let _ = mtx.send(Msg::Stage(id, epoch, TaskState::PostProcessing));
    let permit = tokio::select! {
        () = cancel.cancelled() => return Ok(Outcome::Cancelled),
        p = deps.post.clone().acquire_owned() => p.map_err(|_| stopped())?,
    };
    let warnings = deps.pipeline.post_process(ctx, &files, cancel).await?;
    drop(permit);
    if cancel.is_cancelled() {
        return Ok(Outcome::Cancelled);
    }
    let fin = deps.pipeline.finished(id);
    if let Some(p) = fin.final_path {
        deps.store.set_final_path(id, p).await?;
    }
    let _ = mtx.send(Msg::Stage(id, epoch, TaskState::Registering));
    deps.pipeline.register(ctx).await?;
    deps.store.mark_registered(id).await?;
    Ok(Outcome::Completed(warnings, fin.notes))
}
