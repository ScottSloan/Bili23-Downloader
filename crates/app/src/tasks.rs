//! 下载任务的用例（ADR-006 §2 `task.*`；P3 清单第 7 项）。
//!
//! 调度器（`bili23_download::Engine`）在第一次用到任务功能时启动（它需要 tokio 运行时，而 [`App::start`] 是同步的），
//! 之后常驻到 [`App::shutdown`] 或 [`App::release_engine`]（`bili23 mcp` 把下载让给界面，见 [`crate::handoff`]）。调度器的事件经 `HubObserver` 转成事件封套，发布到全局流（`scope` 为空）：
//!
//! | 调度器回调 | 事件 | 载荷 |
//! |---|---|---|
//! | 新建的任务（`from` 为空的迁移） | `task.created` | `{"items": [TaskTransition…]}` |
//! | 其余状态迁移 | `task.state_changed` | `{"items": [TaskTransition…]}` |
//! | 进度 | `task.progress` | `{"items": [TaskProgress…]}` |
//! | 各状态的任务数 | `task.counts_changed` | `{"counts": {"queued": n, …}}` |
//! | 删除 | `task.removed` | `{"ids": [...]}` |
//! | 队列跑空 | `task.queue_drained` | `{}` |
//!
//! 调度器每个 tick 至多各发一条，所以 1600 个任务同时运行时事件频率也有上限（ADR-006 §4）。

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bili23_api::net::{HttpConfig, Purpose, StreamClient};
use bili23_domain::{
    CoreError, DedupAction, ErrorCode, EventKind, Scope, TaskId, TaskListQuery, TaskPage,
    TaskProgress, TaskState, TaskSummary, TaskTransition,
};
use bili23_download::{
    Decision, Engine, EngineConfig, EngineObserver, FetchConfig, Fetcher, HostHealth, NewTask,
    RateLimiter, TaskPipeline, TaskStore,
};
use serde_json::json;

use crate::events::EventHub;
use crate::{App, PROXY_SECRET, proxy_config};

/// 运行中的任务服务。
pub(crate) struct TaskService {
    pub engine: Engine,
    pub store: TaskStore,
    pub limiter: Arc<RateLimiter>,
    /// 只管理、不派发（[`TaskMode::Manage`]）
    pub manage: AtomicBool,
}

/// 任务服务的运行方式（P4 清单 Q2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskMode {
    /// 只管理任务状态（暂停、取消、删除、回答查重问题），不派发、不开始下载。CLI 的管理类命令使用
    Manage,
    /// 派发并运行排队中的任务（GUI、CLI 的 `download` / `task run` / `task resume` / `task retry`）
    Run,
}

pub use bili23_domain::{ConflictDecision, TaskRejection};

fn rejections(r: Vec<(TaskId, CoreError)>) -> Vec<TaskRejection> {
    r.into_iter()
        .map(|(id, error)| TaskRejection { id, error })
        .collect()
}

/// 把调度器的回调转成事件封套。
pub(crate) struct HubObserver {
    pub events: EventHub,
}

impl EngineObserver for HubObserver {
    fn transitions(&self, batch: Vec<TaskTransition>) {
        for t in &batch {
            match t.to {
                TaskState::Failed => {
                    tracing::info!(task_id = %t.id, detail = ?t.detail, "task failed");
                }
                TaskState::Completed | TaskState::CompletedWithWarnings | TaskState::Skipped => {
                    tracing::info!(task_id = %t.id, state = %t.to, "task finished");
                }
                _ => tracing::debug!(task_id = %t.id, state = %t.to, "task state"),
            }
        }
        let (created, changed): (Vec<_>, Vec<_>) =
            batch.into_iter().partition(|t| t.from.is_none());
        if !created.is_empty() {
            self.events.publish(
                Scope::default(),
                EventKind::TasksCreated,
                json!({ "items": created }),
            );
        }
        if !changed.is_empty() {
            self.events.publish(
                Scope::default(),
                EventKind::TaskStateChanged,
                json!({ "items": changed }),
            );
        }
    }

    fn progress(&self, batch: Vec<TaskProgress>) {
        self.events.publish(
            Scope::default(),
            EventKind::TaskProgress,
            json!({ "items": batch }),
        );
    }

    fn counts(&self, counts: BTreeMap<TaskState, u64>) {
        self.events.publish(
            Scope::default(),
            EventKind::TaskCountsChanged,
            json!({ "counts": counts }),
        );
    }

    fn removed(&self, ids: Vec<TaskId>) {
        self.events.publish(
            Scope::default(),
            EventKind::TasksRemoved,
            json!({ "ids": ids }),
        );
    }

    fn drained(&self) {
        self.events
            .publish(Scope::default(), EventKind::TaskQueueDrained, json!({}));
    }
}

/// 由配置得到调度参数（`download.*`、`postprocess.max_concurrent_ffmpeg`）。
/// 查询时校正残留的运行中状态（见 [`App::stale_running`]）：按启动恢复的结果显示为排队，`outcome.interrupted`
/// 标明上次运行被中断（2026-12-01，CLI 易用性第 2 轮复测：强行结束进程后 `task list` 长期显示 `downloading`）。
fn settle_stale(t: &mut TaskSummary) {
    if bili23_download::state::is_running(t.state) {
        t.state = TaskState::Queued;
        let mut o = t.outcome.take().unwrap_or_else(|| serde_json::json!({}));
        if let Some(m) = o.as_object_mut() {
            m.insert("interrupted".into(), serde_json::Value::Bool(true));
        }
        t.outcome = Some(o);
    }
}

pub(crate) fn engine_config(cfg: &bili23_store::Config) -> EngineConfig {
    EngineConfig {
        max_downloads: usize::from(cfg.download.max_concurrent_tasks.max(1)),
        max_post: usize::from(cfg.postprocess.max_concurrent_ffmpeg.max(1)),
        auto_retry_max: u32::from(cfg.download.auto_retry_max_attempts),
        fetch: FetchConfig {
            connections: usize::from(cfg.download.connections_per_task.max(1)),
            ..FetchConfig::default()
        },
        other_codec: cfg.download.fallback_other_codec,
        ..EngineConfig::default()
    }
}

/// 限速：配置的单位是 MiB/s。
#[allow(clippy::cast_precision_loss)]
pub(crate) fn speed_limit(cfg: &bili23_store::Config) -> Option<f64> {
    cfg.download
        .speed_limit_mib_s
        .filter(|v| *v > 0.0)
        .map(|v| v * 1024.0 * 1024.0)
}

impl App {
    pub(crate) fn running_service(&self) -> Option<Arc<TaskService>> {
        self.inner
            .task_service
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn task_service(&self) -> Result<Arc<TaskService>, CoreError> {
        self.running_service()
            .ok_or_else(|| CoreError::new(ErrorCode::Internal, "task service has not been started"))
    }

    /// 任务服务；还没有启动时以"只管理"的方式启动（要取得引擎持有者锁）。
    async fn managed_service(&self) -> Result<Arc<TaskService>, CoreError> {
        if self.running_service().is_none() {
            self.ensure_tasks_mode(TaskMode::Manage).await?;
        }
        self.task_service()
    }

    /// 任务库（查询用）：任务服务已启动时用它的，否则只打开任务库，不取锁、不启动调度器（P4 清单 Q1）。
    pub(crate) async fn task_store(&self) -> Result<TaskStore, CoreError> {
        if let Some(svc) = self.running_service() {
            return Ok(svc.store.clone());
        }
        let path = self
            .inner
            .paths
            .data
            .join(bili23_download::tasks_db::DB_NAME);
        self.inner
            .task_store
            .get_or_try_init(|| async move {
                let (store, _report) = tokio::task::spawn_blocking(move || TaskStore::open(&path))
                    .await
                    .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))??;
                Ok::<_, CoreError>(store)
            })
            .await
            .cloned()
    }

    /// 按"只管理"与风控暂停两种原因决定调度器是否暂停派发（P4 清单 Q2、Q3）。
    pub(crate) fn apply_hold(&self) {
        if let Some(svc) = self.running_service() {
            let held = svc.manage.load(Ordering::SeqCst) || self.risk_paused();
            svc.engine.set_held(held);
        }
    }

    /// 启动任务服务（使用正式的流水线）并按 `mode` 运行；已经启动时只切换方式（`Manage` 不会把运行中的服务改回
    /// 只管理）。两种方式都要先取得引擎持有者锁（P4 清单 Q1）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）；见 [`App::start_tasks`]。
    pub async fn ensure_tasks_mode(&self, mode: TaskMode) -> Result<(), CoreError> {
        if let Some(svc) = self.running_service() {
            if mode == TaskMode::Run && svc.manage.swap(false, Ordering::SeqCst) {
                self.apply_hold();
            }
            return Ok(());
        }
        self.start_tasks_with(
            Arc::new(crate::pipeline::AppPipeline::new(self)),
            mode == TaskMode::Manage,
        )
        .await
    }

    /// `task.run`：放开派发，运行库中排队的任务；同时清除风控暂停（这是用户的手动操作，P4 清单 Q3）。
    ///
    /// # Errors
    ///
    /// 见 [`App::ensure_tasks_mode`]。
    pub async fn task_run(&self) -> Result<(), CoreError> {
        self.clear_risk();
        self.ensure_tasks_mode(TaskMode::Run).await?;
        self.apply_hold();
        Ok(())
    }

    /// 启动任务服务：打开 `tasks.db`、建立下载与探测客户端、启动调度器（含启动恢复）。重复调用无效果。
    ///
    /// `pipeline` 是任务流水线（取流、合并、入库）；正式的实现在第 B9 批接入，测试可以传入自己的实现。
    ///
    /// # Errors
    ///
    /// 打开任务库失败、HTTP 客户端初始化失败。
    #[doc(hidden)]
    pub async fn start_tasks(&self, pipeline: Arc<dyn TaskPipeline>) -> Result<(), CoreError> {
        self.start_tasks_with(pipeline, false).await
    }

    pub(crate) async fn start_tasks_with(
        &self,
        pipeline: Arc<dyn TaskPipeline>,
        manage: bool,
    ) -> Result<(), CoreError> {
        let _switch = self.inner.engine_switch.lock().await;
        // 等锁期间别人启动好了
        if let Some(svc) = self.running_service() {
            if !manage && svc.manage.swap(false, Ordering::SeqCst) {
                self.apply_hold();
            }
            return Ok(());
        }
        if self.inner.shutdown.is_cancelled() {
            return Err(CoreError::new(ErrorCode::Internal, "shutting down"));
        }
        self.acquire_engine()?;
        let store = self.task_store().await?;
        let inner = self.inner.clone();
        let risk = self.risk_paused();
        let cfg = inner
            .config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let password = if cfg.network.proxy.mode == bili23_store::config::ProxyMode::Manual {
            inner.vault.raw_get(PROXY_SECRET).ok().flatten()
        } else {
            None
        };
        let proxy = proxy_config(&cfg, password);
        let client = |purpose| {
            let mut http = HttpConfig::new(purpose, proxy.clone(), cfg.network.user_agent.clone());
            http.max_idle_per_host = usize::from(cfg.download.connections_per_task.max(1)) * 2;
            StreamClient::new(&http)
        };
        let limiter = Arc::new(RateLimiter::new(speed_limit(&cfg)));
        let fetcher = Fetcher::new(
            client(Purpose::Download)?,
            client(Purpose::Probe)?,
            Arc::new(HostHealth::default()),
            limiter.clone(),
        );
        let observer = Arc::new(HubObserver {
            events: inner.events.clone(),
        });
        let engine = Engine::start(
            store.clone(),
            fetcher,
            pipeline,
            observer,
            EngineConfig {
                start_held: manage || risk,
                max_downloads: inner
                    .jobs
                    .unwrap_or_else(|| engine_config(&cfg).max_downloads),
                ..engine_config(&cfg)
            },
        )
        .await?;
        bili23_platform::perm::harden_db(store.db().path());
        *self
            .inner
            .task_service
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(TaskService {
            engine,
            store,
            limiter,
            manage: AtomicBool::new(manage),
        }));
        Ok(())
    }

    /// `task.create` 的底层：写入已经准备好的任务（任务参数的生成见第 B9 批的 `task.create`）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）、写入失败。
    #[doc(hidden)]
    pub async fn create_tasks(&self, tasks: Vec<NewTask>) -> Result<(), CoreError> {
        self.managed_service().await?.engine.create(tasks).await
    }

    /// `task.list`：排序、筛选与键集分页（ledger 第 4、5 行）。
    ///
    /// # Errors
    ///
    /// 参数无效（`ARG_INVALID`）、读库失败。
    pub async fn task_list(&self, query: TaskListQuery) -> Result<TaskPage, CoreError> {
        if !self.stale_running() {
            return self.task_store().await?.list(query).await;
        }
        // 运行中的状态是残留：问"排队"时连同它们一起查，问运行中的状态时一个也没有
        let wanted = query.states.clone();
        let mut q = query;
        if wanted.contains(&TaskState::Queued) {
            q.states.extend(
                [
                    TaskState::Resolving,
                    TaskState::Downloading,
                    TaskState::PostProcessing,
                    TaskState::Registering,
                ]
                .into_iter()
                .filter(|s| !wanted.contains(s)),
            );
        }
        let mut page = self.task_store().await?.list(q).await?;
        for t in &mut page.items {
            settle_stale(t);
        }
        if !wanted.is_empty() {
            page.items.retain(|t| wanted.contains(&t.state));
        }
        Ok(page)
    }

    /// `task.get`。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn task_get(&self, id: TaskId) -> Result<Option<TaskSummary>, CoreError> {
        let mut t = self.task_store().await?.get(id).await?;
        if self.stale_running()
            && let Some(t) = t.as_mut()
        {
            settle_stale(t);
        }
        Ok(t)
    }

    /// `task.counts`：各状态的任务数（聚合值事件 `task.counts_changed` 的快照）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn task_counts(&self) -> Result<BTreeMap<TaskState, u64>, CoreError> {
        let mut c = self.task_store().await?.counts().await?;
        if self.stale_running() {
            let stale: u64 = c
                .iter()
                .filter(|(s, _)| bili23_download::state::is_running(**s))
                .map(|(_, n)| *n)
                .sum();
            c.retain(|s, _| !bili23_download::state::is_running(*s));
            if stale > 0 {
                *c.entry(TaskState::Queued).or_default() += stale;
            }
        }
        Ok(c)
    }

    /// 任务库中"运行中"的状态是不是残留：本进程没有任务服务，也没有别的进程持有引擎锁（例如上一个进程被强行结束）。
    /// 这时任何任务都不可能在运行；下一次启动任务服务时，启动恢复会把它们改回排队（引擎的启动恢复）。
    fn stale_running(&self) -> bool {
        self.running_service().is_none() && self.engine_holder().is_none()
    }

    /// 把调度器中还在攒批的状态变化立即写库并发出事件（[`bili23_download::Engine::sync`]）。
    /// 前台跟踪任务的一方在风控暂停时据此确认"已经没有运行中的任务"，不会因为事件晚到一个 tick 而提前结束。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）；调度器已关闭。
    pub async fn task_sync(&self) -> Result<(), CoreError> {
        self.managed_service().await?.engine.sync().await
    }

    /// `task.pause`。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn task_pause(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(
            self.managed_service().await?.engine.pause(ids).await?,
        ))
    }

    /// `task.resume`。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn task_resume(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        let svc = self.managed_service().await?;
        let r = rejections(svc.engine.resume(ids).await?);
        // 用户的手动操作：清除风控暂停（P4 清单 Q3）；只管理的方式下仍然不派发
        self.clear_risk();
        self.apply_hold();
        Ok(r)
    }

    /// `task.cancel`。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn task_cancel(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(
            self.managed_service().await?.engine.cancel(ids).await?,
        ))
    }

    /// `task.retry`。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn task_retry(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        let svc = self.managed_service().await?;
        let r = rejections(svc.engine.retry(ids).await?);
        // 用户的手动操作：清除风控暂停（P4 清单 Q3）；只管理的方式下仍然不派发
        self.clear_risk();
        self.apply_hold();
        Ok(r)
    }

    /// `task.keep_streams`：合并失败的任务不再合并，把已经下载的视频流、音频流原样放到保存位置并登记
    /// （草案 03 §7"保留原始文件，放弃合并"）。不运行 FFmpeg，所以 FFmpeg 不可用时也能做；
    /// 会重新取一次播放地址，已经下载完的流不重新下载。
    ///
    /// 不是因为合并失败而结束的任务会被拒绝。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）、读库失败。
    pub async fn task_keep_streams(
        &self,
        ids: Vec<TaskId>,
    ) -> Result<Vec<TaskRejection>, CoreError> {
        let svc = self.managed_service().await?;
        let mut tasks = Vec::new();
        let mut rejected = Vec::new();
        for id in ids {
            let spec = match svc.store.record(id).await? {
                Some(r) => crate::pipeline::keep_streams_spec(&r),
                None => Err(CoreError::new(ErrorCode::ArgInvalid, "no such task")
                    .with("task_id", id.to_string())
                    .with("reason", "not_found")),
            };
            match spec {
                Ok(spec) => tasks.push((id, spec)),
                Err(error) => rejected.push(TaskRejection { id, error }),
            }
        }
        rejected.extend(rejections(svc.engine.retry_with(tasks).await?));
        self.clear_risk();
        self.apply_hold();
        Ok(rejected)
    }

    /// `task.remove`：只删记录，不删除任何文件（有意差异 D2）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）、写库失败。
    pub async fn task_remove(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(
            self.managed_service().await?.engine.remove(ids).await?,
        ))
    }

    /// `task.resolve_conflicts`：批量回答查重问题（草案 03 §6.1）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn task_resolve_conflicts(
        &self,
        decisions: Vec<ConflictDecision>,
    ) -> Result<Vec<TaskRejection>, CoreError> {
        // "询问"不是回答；"直接下载"与"先查找"只用于"文件缺失"，这种情形不会询问（草案 03 §6.2）
        let (bad, ok): (Vec<_>, Vec<_>) = decisions.into_iter().partition(|d| {
            matches!(
                d.choice,
                DedupAction::Ask | DedupAction::Proceed | DedupAction::FindFirst
            )
        });
        let decisions = ok
            .into_iter()
            .map(|d| Decision {
                id: d.id,
                answer: json!({"choice": d.choice.as_str()}),
            })
            .collect();
        let mut out = rejections(
            self.managed_service()
                .await?
                .engine
                .decide(decisions)
                .await?,
        );
        out.extend(bad.into_iter().map(|d| {
            TaskRejection {
                id: d.id,
                error: CoreError::new(ErrorCode::ArgInvalid, "not an answer to a dedup question")
                    .with("choice", d.choice.as_str()),
            }
        }));
        Ok(out)
    }

    /// 运行中修改并发与限速（设置页改了 `download.*` 之后调用）。
    pub fn task_apply_limits(&self) {
        let Ok(svc) = self.task_service() else {
            return;
        };
        let cfg = self.config();
        let ec = engine_config(&cfg);
        svc.engine.set_limits(
            Some(self.inner.jobs.unwrap_or(ec.max_downloads)),
            Some(ec.max_post),
        );
        svc.limiter.set_rate(speed_limit(&cfg));
    }

    /// 退出协议中任务服务的部分：取消工作者、有界等待、落盘，然后关闭任务库。
    pub(crate) async fn shutdown_tasks(&self, budget: Duration) {
        // 正在启动或让出引擎（[`App::release_engine`]）时等它做完，才能关闭任务库
        let _switch = tokio::time::timeout(budget, self.inner.engine_switch.lock()).await;
        if let Some(svc) = self.running_service() {
            svc.engine.shutdown(budget).await;
        }
        // 只查询过任务、没有启动任务服务时，任务库也是打开的
        if let Some(store) = self.inner.task_store.get() {
            let db = store.db().clone();
            let _ = tokio::task::spawn_blocking(move || db.close()).await;
        }
    }
}
