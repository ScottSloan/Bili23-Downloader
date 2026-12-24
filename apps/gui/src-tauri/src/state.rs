//! 宿主持有的 core 状态：[`App`] 的句柄，以及启动阶段的错误。
//!
//! `App::start` 可能失败（配置无效、凭据库不可用等）。失败时窗口照常打开，所有命令返回启动错误，
//! 前端据此给出说明（`app_status`），而不是让进程直接退出。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use bili23_app::App;
use bili23_domain::{CoreError, ErrorCode};

/// 启动时取引擎持有者锁、启动任务服务的结果（P4 报告 §7"GUI 取锁"）。
#[derive(Debug, Clone, Default)]
pub enum EngineState {
    /// 还在启动
    #[default]
    Starting,
    /// 任务服务已运行
    Running,
    /// 启动失败（例如 CLI 正在持有引擎锁：`IO_ENGINE_BUSY`）
    Failed(CoreError),
}

/// Tauri 托管的状态。
pub struct Core {
    app: Result<App, CoreError>,
    engine: Mutex<EngineState>,
    /// 前端已经加载并调用过宿主命令（启动自检用）
    frontend: AtomicBool,
}

impl Core {
    /// 用 `App::start` 的结果建立状态。
    pub fn new(app: Result<App, CoreError>) -> Self {
        Self {
            app,
            engine: Mutex::new(EngineState::Starting),
            frontend: AtomicBool::new(false),
        }
    }

    /// 前端调用了宿主命令：说明 `WebView` 能运行、页面已加载、IPC 可用。
    pub fn mark_frontend_ready(&self) {
        self.frontend.store(true, Ordering::SeqCst);
    }

    /// 见 [`Core::mark_frontend_ready`]。
    pub fn frontend_ready(&self) -> bool {
        self.frontend.load(Ordering::SeqCst)
    }

    /// core 句柄；启动失败时返回启动错误。
    ///
    /// # Errors
    ///
    /// `App::start` 失败时的错误。
    pub fn app(&self) -> Result<&App, CoreError> {
        self.app.as_ref().map_err(Clone::clone)
    }

    /// 启动错误（启动成功时为 `None`）。
    pub fn start_error(&self) -> Option<CoreError> {
        self.app.as_ref().err().cloned()
    }

    /// 任务服务的状态。
    pub fn engine(&self) -> EngineState {
        self.engine
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 记录任务服务的状态。
    pub fn set_engine(&self, state: EngineState) {
        *self
            .engine
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = state;
    }
}

/// 宿主自身的错误（不是 core 返回的）统一转成 `INTERNAL`，前端按错误码显示。
pub fn internal(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::Internal, message.into())
}
