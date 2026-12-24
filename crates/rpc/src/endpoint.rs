//! 按设置打开、关闭 HTTP 端点（`mcp.enabled`、`mcp.port`），不用重启程序。由界面持有。

use std::sync::{Arc, OnceLock};

use bili23_app::App;
use bili23_domain::{CoreError, ErrorCode};
use tokio::sync::{Mutex, watch};

use crate::http::HttpServer;
use crate::server::McpServer;
use crate::tools::Tools;

/// 端点的状态。
#[derive(Debug, Clone, PartialEq)]
pub enum EndpointState {
    /// 没有打开
    Off,
    /// 正在运行
    Running {
        /// 端口
        port: u16,
    },
    /// 打不开：端口被占用（`context.reason = "port_in_use"`）、凭据库不可用等
    Failed(CoreError),
}

/// 端点的开关。克隆得到的是同一份。
#[derive(Clone)]
pub struct Endpoint {
    inner: Arc<Inner>,
}

struct Inner {
    app: App,
    /// 第一次打开时才建立；关闭再打开时沿用，解析会话还在
    tools: OnceLock<Tools>,
    slot: Mutex<Slot>,
    state: watch::Sender<EndpointState>,
}

#[derive(Default)]
struct Slot {
    server: Option<HttpServer>,
    /// 程序正在退出，不再打开
    closed: bool,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("state", &*self.inner.state.borrow())
            .finish_non_exhaustive()
    }
}

fn bind_error(e: &std::io::Error, port: u16) -> CoreError {
    let c = CoreError::new(
        ErrorCode::IoOther,
        format!("cannot listen on port {port}: {e}"),
    )
    .with("port", port);
    match e.kind() {
        std::io::ErrorKind::AddrInUse => c.with("reason", "port_in_use"),
        // Windows 上端口被系统保留、或被别的程序独占
        std::io::ErrorKind::PermissionDenied => c.with("reason", "port_denied"),
        _ => c,
    }
}

impl Endpoint {
    /// 新建，还没有打开。
    pub fn new(app: App) -> Self {
        Self {
            inner: Arc::new(Inner {
                app,
                tools: OnceLock::new(),
                slot: Mutex::default(),
                state: watch::Sender::new(EndpointState::Off),
            }),
        }
    }

    /// 当前状态与它的变化。
    pub fn state(&self) -> watch::Receiver<EndpointState> {
        self.inner.state.subscribe()
    }

    /// 按设置打开，之后随设置变化。不会返回；程序退出时调用 [`Endpoint::close`]。
    pub async fn run(&self) {
        let mut changes = self.inner.app.config_changes();
        loop {
            self.apply().await;
            if changes.changed().await.is_err() {
                return;
            }
        }
    }

    /// 使端点与现在的设置一致。已经一致时什么也不做；上次没有打开成功时重试。
    pub async fn apply(&self) {
        let mut slot = self.inner.slot.lock().await;
        self.sync(&mut slot).await;
    }

    async fn sync(&self, slot: &mut Slot) {
        let want = self.inner.app.mcp_endpoint_settings();
        let on = want.enabled && !slot.closed;
        if on && slot.server.as_ref().is_some_and(|s| s.port() == want.port) {
            return;
        }
        self.shut(slot).await;
        let state = if on {
            match self.open(want.port).await {
                Ok(s) => {
                    slot.server = Some(s);
                    tracing::info!(port = want.port, "mcp endpoint started");
                    EndpointState::Running { port: want.port }
                }
                Err(e) => {
                    tracing::warn!(code = %e.code, dev_message = %e.dev_message, "mcp endpoint failed to start");
                    EndpointState::Failed(e)
                }
            }
        } else {
            EndpointState::Off
        };
        self.inner.state.send_if_modified(|s| {
            let changed = *s != state;
            *s = state;
            changed
        });
    }

    async fn open(&self, port: u16) -> Result<HttpServer, CoreError> {
        let app = &self.inner.app;
        let token = match app.mcp_token().await? {
            Some(t) => t,
            None => app.mcp_new_token().await?,
        };
        let tools = self
            .inner
            .tools
            .get_or_init(|| Tools::new(app.clone(), false));
        let server = HttpServer::start(McpServer::new(tools.clone()), port, token)
            .await
            .map_err(|e| bind_error(&e, port))?;
        // 登记不了时直接连接的客户端仍然能用，只是 `bili23 mcp` 不会转发过来
        if let Err(e) = app.register_mcp_endpoint(port) {
            tracing::warn!(code = %e.code, dev_message = %e.dev_message, "mcp endpoint not registered");
        }
        Ok(server)
    }

    async fn shut(&self, slot: &mut Slot) {
        if let Some(s) = slot.server.take() {
            self.inner.app.unregister_mcp_endpoint();
            s.stop().await;
            tracing::info!("mcp endpoint stopped");
        }
    }

    /// 换一个新的令牌。旧的立即失效：正在运行时断开所有连接，用新的令牌重新打开。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`），原来的令牌继续有效。
    pub async fn reset_token(&self) -> Result<String, CoreError> {
        let mut slot = self.inner.slot.lock().await;
        let token = self.inner.app.mcp_new_token().await?;
        self.shut(&mut slot).await;
        self.sync(&mut slot).await;
        Ok(token)
    }

    /// 关闭，不再打开。最多约 1 秒。
    pub async fn close(&self) {
        let mut slot = self.inner.slot.lock().await;
        slot.closed = true;
        self.sync(&mut slot).await;
    }
}
