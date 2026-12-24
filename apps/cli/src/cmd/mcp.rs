//! `mcp`：标准输入输出上的 MCP 服务器（ADR-010）。工具与协议在 `bili23-rpc` 中，这里只接上标准输入输出。
//!
//! 标准输出只写协议消息；日志与提示走标准错误。标准输入关闭后返回，由 [`crate::run`] 按退出协议保存进度。

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex, PoisonError};

use bili23_app::handoff::{IDLE_RELEASE, MCP_PROGRAM};
use bili23_domain::{CoreError, ErrorCode};
use bili23_rpc::{McpServer, Tools};

use crate::ctx::{Ctx, Shared};
use crate::{exit, t};

struct Input(Arc<Mutex<Box<dyn BufRead + Send>>>);

impl Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(buf)
    }
}

struct Output(Shared);

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flush()
    }
}

pub async fn run(ctx: &mut Ctx, read_only: bool) -> Result<u8, CoreError> {
    ctx.env.options.program = MCP_PROGRAM.into();
    let app = ctx.app()?;
    // 只在下载期间占用引擎，界面打开时让给它（ADR-010 方案 C）
    app.share_engine(IDLE_RELEASE);
    if ctx.env.interactive {
        ctx.note(t!(
            ctx.lang,
            "这条命令由 AI 客户端启动，不用手动运行；按 Ctrl+C 退出"
        ));
    }
    let server = McpServer::new(Tools::new(app, read_only)).forwarding();
    bili23_rpc::stdio::serve(
        server,
        BufReader::new(Input(ctx.env.stdin.clone())),
        Output(ctx.env.stdout.clone()),
        ctx.env.interrupt.clone(),
    )
    .await
    .map_err(|e| CoreError::new(ErrorCode::IoOther, format!("mcp: {e}")))?;
    Ok(exit::OK)
}
