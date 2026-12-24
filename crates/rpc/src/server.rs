//! 协议处理：把 [`Tools`] 接到官方 SDK（`rmcp`）上。新旧两代协议由 SDK 区分，这里不关心版本（ADR-010 §3）。

use bili23_domain::{CoreError, ErrorCode};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ProgressNotificationParam, ResultType,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use tokio::sync::mpsc;

use crate::catalog::{self, INSTRUCTIONS, ToolDef};
use crate::forward::Forwarded;
use crate::tools::{Call, Progress, ToolError, Tools};
use crate::view::ErrorView;

/// MCP 服务器。克隆得到的是同一份状态。
#[derive(Debug, Clone)]
pub struct McpServer {
    tools: Tools,
    /// 界面开着时把调用转给它（`bili23 mcp`）
    forwards: bool,
}

impl McpServer {
    /// 新建。
    pub fn new(tools: Tools) -> Self {
        Self {
            tools,
            forwards: false,
        }
    }

    /// 界面开着、MCP 开关也打开时，把工具调用转给界面；其余时候自己执行。
    #[must_use]
    pub fn forwarding(mut self) -> Self {
        self.forwards = true;
        self
    }

    /// 转给界面执行。`None` 表示要自己执行。
    async fn forward(
        &self,
        request: &CallToolRequestParams,
        ctx: &RequestContext<RoleServer>,
    ) -> Option<Result<CallToolResponse, ErrorData>> {
        if !self.forwards || self.tools.refuses(&request.name) {
            return None;
        }
        let link = crate::forward::connect(self.tools.app()).await?;
        tracing::info!(tool = %request.name, "forwarded to the application");
        Some(match link.call(request, progress(ctx), &ctx.ct).await {
            Forwarded::Done(mut r) => {
                // 转发用的是旧协议，结果里没有这个字段；新协议的客户端要求有，对旧协议的客户端 SDK 会再去掉
                r.result_type = Some(ResultType::COMPLETE);
                Ok((*r).into())
            }
            Forwarded::Refused(e) => Err(e),
            Forwarded::Failed(e) => Ok(failed(&e).into()),
            Forwarded::Cancelled => Ok(cancelled().into()),
        })
    }
}

fn describe(d: &ToolDef) -> Tool {
    Tool::new(d.name, d.description, d.input.clone())
        .with_title(d.title)
        .with_raw_output_schema(d.output.clone())
        .with_annotations(
            ToolAnnotations::new()
                .read_only(d.read_only)
                .destructive(d.destructive)
                .idempotent(d.idempotent)
                .open_world(d.open_world),
        )
}

/// 失败的结果：标 `isError`，原因写在文字里，让模型看到。不带 `structuredContent`，它要符合返回值的 schema。
fn failed(e: &CoreError) -> CallToolResult {
    let text = serde_json::to_string(&serde_json::json!({ "error": ErrorView::from(e) }))
        .unwrap_or_else(|_| e.code.to_string());
    CallToolResult::error(vec![ContentBlock::text(text)])
}

fn cancelled() -> CallToolResult {
    failed(&CoreError::new(
        ErrorCode::Internal,
        "the request was cancelled",
    ))
}

/// 客户端要求进度时，把进度按顺序转成通知。
fn progress(ctx: &RequestContext<RoleServer>) -> Option<Progress> {
    let token = ctx.meta.get_progress_token()?;
    let peer = ctx.peer.clone();
    let (tx, mut rx) = mpsc::unbounded_channel::<(u64, String)>();
    tokio::spawn(async move {
        while let Some((n, message)) = rx.recv().await {
            #[allow(clippy::cast_precision_loss)]
            let p = ProgressNotificationParam::new(token.clone(), n as f64).with_message(message);
            if peer.notify_progress(p).await.is_err() {
                return;
            }
        }
    });
    Some(Box::new(move |n, message| {
        let _ = tx.send((n, message));
    }))
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        let mut c = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(INSTRUCTIONS);
        c.server_info = Implementation::new("bili23-downloader", env!("CARGO_PKG_VERSION"));
        c
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let read_only = self.tools.read_only().await;
        Ok(ListToolsResult::with_all_items(
            catalog::all()
                .iter()
                .filter(|t| t.read_only || !read_only)
                .map(describe)
                .collect(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if let Some(r) = self.forward(&request, &ctx).await {
            return r;
        }
        let started = std::time::Instant::now();
        let call = Call::new(ctx.ct.clone(), progress(&ctx));
        let args = request.arguments.unwrap_or_default();
        let result = self.tools.call(&request.name, args, &call).await;
        // 只记工具名、用时与错误码：参数里有链接
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match result {
            Ok(v) => {
                tracing::info!(tool = %request.name, ms, "tool finished");
                Ok(CallToolResult::structured(v).into())
            }
            Err(ToolError::Failed(e)) => {
                tracing::info!(tool = %request.name, ms, code = %e.code, "tool failed");
                Ok(failed(&e).into())
            }
            Err(ToolError::Cancelled) => {
                tracing::info!(tool = %request.name, ms, "tool cancelled");
                Ok(cancelled().into())
            }
            Err(ToolError::UnknownTool) => Err(ErrorData::invalid_params(
                format!("unknown tool: {}", request.name),
                None,
            )),
        }
    }
}
