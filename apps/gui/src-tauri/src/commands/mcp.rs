//! 设置 › AI 助手（MCP）：端点的状态、令牌与客户端配置（ADR-010）。开关与端口走 `config_set`，端点自己随配置变化。
//!
//! 令牌不交给网页：登录验证码要在同一个页面里加载第三方脚本。复制由宿主写进剪贴板，界面上只显示 [`MASK`]。

use std::path::{Path, PathBuf};

use bili23_app::App;
use bili23_domain::CoreError;
use bili23_rpc::setup::{self, ProgramProblem};
use bili23_rpc::{Endpoint, EndpointState};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use super::CmdResult;
use super::clipboard::{self, ClipboardSeen};
use crate::state::{Core, internal};

/// 端点状态变化时发给前端的事件，前端据此重新读取 [`mcp_status`]。
pub const MCP_EVENT: &str = "mcp://state";
/// 界面上代替令牌的文字。
const MASK: &str = "••••••••";

/// HTTP 端点是否在运行。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum McpState {
    /// 没有打开
    Off,
    /// 正在运行
    Running,
    /// 打不开（见 `error`）
    Failed,
}

/// 为什么给不出 `bili23 mcp` 的配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum McpProgramProblem {
    /// `AppImage` 里的路径每次运行都不同
    AppImage,
    /// macOS 上还没有移到"应用程序"
    Translocated,
    /// 没有找到命令行程序
    Missing,
}

impl From<ProgramProblem> for McpProgramProblem {
    fn from(p: ProgramProblem) -> Self {
        match p {
            ProgramProblem::AppImage => Self::AppImage,
            ProgramProblem::Translocated => Self::Translocated,
            ProgramProblem::Missing => Self::Missing,
        }
    }
}

/// 设置页显示的内容。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct McpStatus {
    pub state: McpState,
    /// 正在运行的端口
    pub port: Option<u16>,
    /// 打不开的原因；端口被占用时 `context.reason` 是 `port_in_use`
    pub error: Option<CoreError>,
    /// 由客户端启动 `bili23 mcp` 的配置，不含令牌
    pub stdio_config: Option<String>,
    /// 没有 `stdio_config` 的原因
    pub stdio_problem: Option<McpProgramProblem>,
    /// 直接连接的配置，令牌用圆点代替；没有运行时为空
    pub http_config: Option<String>,
}

/// 复制什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpCopy {
    /// `bili23 mcp` 的配置
    Stdio,
    /// HTTP 的配置，含令牌
    Http,
    /// 只要令牌
    Token,
}

/// 用 `BILI23_DATA_DIR` 换了数据目录时，它的根目录。便携模式不算：命令行程序在同一个文件夹，自己认得。
fn custom_root(app: &App) -> Option<PathBuf> {
    let paths = app.paths();
    if paths.mode != "override" {
        return None;
    }
    let root = Path::new(&paths.data).parent()?;
    std::path::absolute(root).ok()
}

fn stdio_config(app: &App) -> Result<String, ProgramProblem> {
    let program = setup::cli_program()?;
    Ok(setup::stdio_config(&program, custom_root(app).as_deref()))
}

fn status(app: &App, state: EndpointState) -> McpStatus {
    let (state, port, error) = match state {
        EndpointState::Off => (McpState::Off, None, None),
        EndpointState::Running { port } => (McpState::Running, Some(port), None),
        EndpointState::Failed(e) => (McpState::Failed, None, Some(e)),
    };
    let stdio = stdio_config(app);
    McpStatus {
        state,
        port,
        error,
        stdio_problem: stdio.as_ref().err().map(|p| (*p).into()),
        stdio_config: stdio.ok(),
        http_config: port.map(|p| setup::http_config(p, MASK)),
    }
}

fn endpoint(app: &AppHandle) -> CmdResult<Endpoint> {
    use tauri::Manager as _;
    app.try_state::<Endpoint>()
        .map(|e| e.inner().clone())
        .ok_or_else(|| internal("mcp endpoint not available"))
}

/// 端点状态变化时通知前端，直到端点释放。
pub async fn watch(endpoint: Endpoint, handle: AppHandle) {
    let mut state = endpoint.state();
    while state.changed().await.is_ok() {
        if let Err(e) = handle.emit(MCP_EVENT, ()) {
            tracing::warn!(error = %e, "failed to emit mcp state");
        }
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn mcp_status(app: AppHandle, core: State<'_, Core>) -> CmdResult<McpStatus> {
    let core = core.app()?;
    let state = endpoint(&app)?.state().borrow().clone();
    Ok(status(core, state))
}

/// 上次没有打开成功时再试一次（例如占用端口的程序已经退出）；返回之后的状态。
#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_retry(app: AppHandle, core: State<'_, Core>) -> CmdResult<McpStatus> {
    let core = core.app()?;
    let endpoint = endpoint(&app)?;
    endpoint.apply().await;
    let state = endpoint.state().borrow().clone();
    Ok(status(core, state))
}

/// 换一个新的令牌，旧的立即失效。
#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_reset_token(app: AppHandle, core: State<'_, Core>) -> CmdResult<()> {
    core.app()?;
    endpoint(&app)?.reset_token().await.map(drop)
}

/// 把配置或令牌写进剪贴板。
#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_copy(
    app: AppHandle,
    core: State<'_, Core>,
    seen: State<'_, ClipboardSeen>,
    what: McpCopy,
) -> CmdResult<()> {
    let core = core.app()?;
    let state = endpoint(&app)?.state().borrow().clone();
    let text = copy_text(core, &state, what).await?;
    clipboard::write_text(&seen, text, what != McpCopy::Stdio).await
}

async fn copy_text(app: &App, state: &EndpointState, what: McpCopy) -> CmdResult<String> {
    if what == McpCopy::Stdio {
        return stdio_config(app).map_err(|p| internal(format!("no command line program: {p:?}")));
    }
    let EndpointState::Running { port } = state else {
        return Err(internal("mcp endpoint is not running"));
    };
    let token = app
        .mcp_token()
        .await?
        .ok_or_else(|| internal("mcp token missing"))?;
    Ok(match what {
        McpCopy::Token => token,
        _ => setup::http_config(*port, &token),
    })
}
