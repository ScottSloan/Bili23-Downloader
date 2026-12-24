//! 引擎的让出与交接（ADR-010 方案 C；P7 清单第 3 项）。
//!
//! 同一个数据目录同时只有一个进程管下载（引擎持有者锁）。`bili23 mcp` 由 AI 客户端启动，可能一直开着，
//! 不能像界面那样从头占到尾：
//!
//! - 它用 [`App::share_engine`] 声明愿意让出：没有事情可做一段时间后自动释放；有别的进程请求时立刻保存进度并释放；
//! - 界面用 [`App::start_tasks_or_take_over`] 启动下载：锁被 `bili23 mcp` 占着时请求交接，拿到之后接着下载；
//!   占着锁的是别的程序（例如正在下载的命令行）时照旧报错，不打断它。
//!
//! 请求写在数据目录的 `engine.lock.request`（[`bili23_platform::lock`]），不需要两个进程之间有连接。
//! 释放引擎不影响解析会话，之后需要时会重新取锁、重新启动。

use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use bili23_domain::{CoreError, ErrorCode};
use bili23_platform::lock;

use crate::App;
use crate::tasks::TaskMode;

/// `bili23 mcp` 写进引擎持有者锁的程序名。界面据此判断能不能请求交接。
pub const MCP_PROGRAM: &str = "bili23-mcp";

/// 界面写进引擎持有者锁的程序名。`bili23 mcp` 据此判断能不能把调用转给它。
pub const GUI_PROGRAM: &str = "bili23-gui";

/// 全部任务结束后过多久释放引擎。
pub const IDLE_RELEASE: Duration = Duration::from_secs(60);

/// 界面最多等多久。
pub const TAKE_OVER_WAIT: Duration = Duration::from_secs(20);

/// 让出时等工作者停下的时限。
const RELEASE_BUDGET: Duration = Duration::from_secs(5);

/// 查看有没有请求、重新尝试取锁的间隔。
const POLL: Duration = Duration::from_millis(200);

/// 锁刚被取得时，持有者的信息可能还没写好：等这么久仍然不知道是谁，就当作不能交接。
const UNKNOWN_HOLDER: Duration = Duration::from_secs(1);

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// 占着锁的程序；读不到时为 `None`。
fn program(e: &CoreError) -> Option<&str> {
    e.context.get("program").and_then(serde_json::Value::as_str)
}

impl App {
    fn data_dir(&self) -> &std::path::Path {
        &self.inner.paths.data
    }

    fn holds_engine(&self) -> bool {
        self.inner
            .engine_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// 愿意让出的宿主不和正在请求交接的一方抢锁。
    pub(crate) fn yield_to_request(&self) -> Result<(), CoreError> {
        if self.inner.shares_engine.load(Ordering::SeqCst)
            && let Some(by) = lock::pending_request(self.data_dir(), now_ms())
        {
            return Err(lock::busy(self.data_dir(), Some(by)));
        }
        Ok(())
    }

    /// 停下下载并释放引擎持有者锁，保留解析会话。运行中的任务保存进度、改回排队，之后由取得锁的进程接着下载；
    /// 等待自动重试的任务留在"失败"，不再自动重试。没有持有锁时什么也不做。
    ///
    /// 修改媒体库的用例会一直使用锁，正在执行它们的宿主不能调用。
    pub async fn release_engine(&self) {
        let _switch = self.inner.engine_switch.lock().await;
        let svc = self
            .inner
            .task_service
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(svc) = svc {
            // 正在执行的用例先做完（例如把任务写进库）
            let until = Instant::now() + Duration::from_secs(1);
            while Arc::strong_count(&svc) > 1 && Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            svc.engine.shutdown(RELEASE_BUDGET).await;
        }
        self.inner
            .engine_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    /// 只在需要时占用引擎（见模块说明），直到程序退出。`idle` 是没有事情可做多久之后释放，一般为 [`IDLE_RELEASE`]。
    /// 要在 tokio 运行时中调用；重复调用无效果。
    pub fn share_engine(&self, idle: Duration) {
        if self.inner.shares_engine.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        let stop = self.inner.shutdown.clone();
        self.spawn(async move {
            let mut idle_since: Option<Instant> = None;
            loop {
                tokio::select! {
                    () = stop.cancelled() => return,
                    () = tokio::time::sleep(POLL) => {}
                }
                let Some(inner) = weak.upgrade() else { return };
                let app = App { inner };
                if !app.holds_engine() {
                    idle_since = None;
                    continue;
                }
                if let Some(by) = lock::pending_request(app.data_dir(), now_ms()) {
                    tracing::info!(pid = by.pid, program = by.program, "handing over downloads");
                    app.release_engine().await;
                    continue;
                }
                let svc = app.running_service();
                let busy = match &svc {
                    Some(s) => s.engine.is_busy().await.unwrap_or(false),
                    None => false,
                };
                if busy {
                    idle_since = None;
                    continue;
                }
                if idle_since.get_or_insert_with(Instant::now).elapsed() < idle {
                    continue;
                }
                let running = svc.is_some_and(|s| !s.manage.load(Ordering::SeqCst));
                tracing::info!("no downloads left; releasing the engine lock");
                app.release_engine().await;
                idle_since = None;
                if running && !app.risk_paused() {
                    app.restart_if_queued().await;
                }
            }
        });
    }

    /// 决定释放的同时恰好建了任务：重新启动，否则它们没有人下载。
    async fn restart_if_queued(&self) {
        let queued = match self.task_counts().await {
            Ok(c) => c
                .get(&bili23_domain::TaskState::Queued)
                .is_some_and(|n| *n > 0),
            Err(_) => false,
        };
        if queued && let Err(e) = self.ensure_tasks_mode(TaskMode::Run).await {
            tracing::warn!(code = %e.code, dev_message = %e.dev_message, "failed to restart downloads");
        }
    }

    /// 启动下载（[`TaskMode::Run`]）；引擎被 `bili23 mcp` 占着时请求它让出，最多等 `wait`（一般为 [`TAKE_OVER_WAIT`]）。
    ///
    /// # Errors
    ///
    /// 引擎被别的程序占着，或者等到时限对方仍未让出（`IO_ENGINE_BUSY`）；其余同 [`App::ensure_tasks_mode`]。
    pub async fn start_tasks_or_take_over(&self, wait: Duration) -> Result<(), CoreError> {
        self.take_over_with(Arc::new(crate::pipeline::AppPipeline::new(self)), wait)
            .await
    }

    /// 用给定的流水线启动（测试用）。
    ///
    /// # Errors
    ///
    /// 同 [`App::start_tasks_or_take_over`]。
    #[doc(hidden)]
    pub async fn take_over_with(
        &self,
        pipeline: Arc<dyn bili23_download::TaskPipeline>,
        wait: Duration,
    ) -> Result<(), CoreError> {
        let started = Instant::now();
        let mut requested = false;
        let result = loop {
            let e = match self.start_tasks_with(pipeline.clone(), false).await {
                Err(e) if e.code == ErrorCode::IoEngineBusy => e,
                r => break r,
            };
            let limit = match program(&e) {
                Some(MCP_PROGRAM) => {
                    if let Err(e) =
                        lock::request_handoff(self.data_dir(), &self.inner.program, now_ms())
                    {
                        tracing::warn!(code = %e.code, dev_message = %e.dev_message, "cannot request a handoff");
                    }
                    if !requested {
                        tracing::info!(pid = ?e.context.get("pid"), "waiting for bili23 mcp to hand over downloads");
                    }
                    requested = true;
                    wait
                }
                Some(_) => break Err(e),
                None if requested => wait,
                None => UNKNOWN_HOLDER,
            };
            if started.elapsed() >= limit {
                break Err(e);
            }
            tokio::select! {
                () = self.inner.shutdown.cancelled() => break Err(e),
                () = tokio::time::sleep(POLL) => {}
            }
        };
        if requested {
            lock::withdraw_request(self.data_dir());
        }
        result
    }
}
