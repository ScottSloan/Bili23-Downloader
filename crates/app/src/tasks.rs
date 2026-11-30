//! 下载任务的用例（ADR-006 §2 `task.*`；P3 清单第 7 项）。
//!
//! 调度器（`bili23_download::Engine`）在第一次用到任务功能时启动（它需要 tokio 运行时，而 [`App::start`] 是同步的），
//! 之后常驻到 [`App::shutdown`]。调度器的事件经 `HubObserver` 转成事件封套，发布到全局流（`scope` 为空）：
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
use std::time::Duration;

use bili23_api::net::{HttpConfig, Purpose, StreamClient};
use bili23_domain::{
    CoreError, ErrorCode, EventKind, Scope, TaskId, TaskListQuery, TaskPage, TaskProgress,
    TaskState, TaskSummary, TaskTransition,
};
use bili23_download::{
    Decision, Engine, EngineConfig, EngineObserver, FetchConfig, Fetcher, HostHealth, NewTask,
    RateLimiter, TaskPipeline, TaskStore,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::events::EventHub;
use crate::{App, PROXY_SECRET, proxy_config};

/// 运行中的任务服务。
pub(crate) struct TaskService {
    pub engine: Engine,
    pub store: TaskStore,
    pub limiter: Arc<RateLimiter>,
}

/// 一批操作中被拒绝的任务。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskRejection {
    /// 任务
    pub id: TaskId,
    /// 原因（`ARG_INVALID`，`context.state` 为任务当时的状态）
    pub error: CoreError,
}

/// 对一个查重问题的回答（`task.resolve_conflicts` 的输入）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConflictDecision {
    /// 任务
    pub id: TaskId,
    /// 回答（`{"choice": "skip" | "redownload" | "new_variant" | "replace"}` 等，草案 03 §6.2）
    pub answer: Value,
}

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
    fn task_service(&self) -> Result<&TaskService, CoreError> {
        self.inner
            .task_service
            .get()
            .ok_or_else(|| CoreError::new(ErrorCode::Internal, "task service has not been started"))
    }

    /// 启动任务服务：打开 `tasks.db`、建立下载与探测客户端、启动调度器（含启动恢复）。重复调用无效果。
    ///
    /// `pipeline` 是任务流水线（取流、合并、入库）；正式的实现在第 B9 批接入，测试可以传入自己的实现。
    ///
    /// # Errors
    ///
    /// 打开任务库失败、HTTP 客户端初始化失败。
    pub async fn start_tasks(&self, pipeline: Arc<dyn TaskPipeline>) -> Result<(), CoreError> {
        let inner = self.inner.clone();
        self.inner
            .task_service
            .get_or_try_init(|| async move {
                let cfg = inner
                    .config
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                let path = inner.paths.data.join(bili23_download::tasks_db::DB_NAME);
                let (store, _report) = tokio::task::spawn_blocking(move || TaskStore::open(&path))
                    .await
                    .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))??;
                let password = if cfg.network.proxy.mode == bili23_store::config::ProxyMode::Manual
                {
                    inner.vault.raw_get(PROXY_SECRET).ok().flatten()
                } else {
                    None
                };
                let proxy = proxy_config(&cfg, password);
                let client = |purpose| {
                    let mut http =
                        HttpConfig::new(purpose, proxy.clone(), cfg.network.user_agent.clone());
                    http.max_idle_per_host =
                        usize::from(cfg.download.connections_per_task.max(1)) * 2;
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
                    engine_config(&cfg),
                )
                .await?;
                Ok::<_, CoreError>(TaskService {
                    engine,
                    store,
                    limiter,
                })
            })
            .await
            .map(|_| ())
    }

    /// `task.create` 的底层：写入已经准备好的任务（任务参数的生成见第 B9 批的 `task.create`）。
    ///
    /// # Errors
    ///
    /// 任务服务未启动、写入失败。
    pub async fn create_tasks(&self, tasks: Vec<NewTask>) -> Result<(), CoreError> {
        self.task_service()?.engine.create(tasks).await
    }

    /// `task.list`：排序、筛选与键集分页（ledger 第 4、5 行）。
    ///
    /// # Errors
    ///
    /// 任务服务未启动、参数无效（`ARG_INVALID`）、读库失败。
    pub async fn task_list(&self, query: TaskListQuery) -> Result<TaskPage, CoreError> {
        self.task_service()?.store.list(query).await
    }

    /// `task.get`。
    ///
    /// # Errors
    ///
    /// 任务服务未启动、读库失败。
    pub async fn task_get(&self, id: TaskId) -> Result<Option<TaskSummary>, CoreError> {
        self.task_service()?.store.get(id).await
    }

    /// `task.counts`：各状态的任务数（聚合值事件 `task.counts_changed` 的快照）。
    ///
    /// # Errors
    ///
    /// 任务服务未启动、读库失败。
    pub async fn task_counts(&self) -> Result<BTreeMap<TaskState, u64>, CoreError> {
        self.task_service()?.store.counts().await
    }

    /// `task.pause`。
    ///
    /// # Errors
    ///
    /// 任务服务未启动。
    pub async fn task_pause(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(self.task_service()?.engine.pause(ids).await?))
    }

    /// `task.resume`。
    ///
    /// # Errors
    ///
    /// 任务服务未启动。
    pub async fn task_resume(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(self.task_service()?.engine.resume(ids).await?))
    }

    /// `task.cancel`。
    ///
    /// # Errors
    ///
    /// 任务服务未启动。
    pub async fn task_cancel(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(self.task_service()?.engine.cancel(ids).await?))
    }

    /// `task.retry`。
    ///
    /// # Errors
    ///
    /// 任务服务未启动。
    pub async fn task_retry(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(self.task_service()?.engine.retry(ids).await?))
    }

    /// `task.remove`：只删记录，不删除任何文件（有意差异 D2）。
    ///
    /// # Errors
    ///
    /// 任务服务未启动、写库失败。
    pub async fn task_remove(&self, ids: Vec<TaskId>) -> Result<Vec<TaskRejection>, CoreError> {
        Ok(rejections(self.task_service()?.engine.remove(ids).await?))
    }

    /// `task.resolve_conflicts`：批量回答查重问题（草案 03 §6.1）。
    ///
    /// # Errors
    ///
    /// 任务服务未启动。
    pub async fn task_resolve_conflicts(
        &self,
        decisions: Vec<ConflictDecision>,
    ) -> Result<Vec<TaskRejection>, CoreError> {
        let decisions = decisions
            .into_iter()
            .map(|d| Decision {
                id: d.id,
                answer: d.answer,
            })
            .collect();
        Ok(rejections(
            self.task_service()?.engine.decide(decisions).await?,
        ))
    }

    /// 运行中修改并发与限速（设置页改了 `download.*` 之后调用）。
    pub fn task_apply_limits(&self) {
        let Ok(svc) = self.task_service() else {
            return;
        };
        let cfg = self.config();
        let ec = engine_config(&cfg);
        svc.engine
            .set_limits(Some(ec.max_downloads), Some(ec.max_post));
        svc.limiter.set_rate(speed_limit(&cfg));
    }

    /// 退出协议中任务服务的部分：取消工作者、有界等待、落盘，然后关闭任务库。
    pub(crate) async fn shutdown_tasks(&self, budget: Duration) {
        if let Some(svc) = self.inner.task_service.get() {
            svc.engine.shutdown(budget).await;
            let db = svc.store.db().clone();
            let _ = tokio::task::spawn_blocking(move || db.close()).await;
        }
    }
}
