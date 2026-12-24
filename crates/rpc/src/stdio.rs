//! 标准输入输出上的传输：每行一条 JSON-RPC 消息。
//!
//! 不用 SDK 自带的实现，原因有两个：
//!
//! - 消息形状不对时，SDK 回的错误不带请求编号，客户端对不上是哪个请求，会一直等下去（2.x #583）。这里在交给
//!   SDK 之前先检查（[`crate::message`]），回带编号的错误，连接保持；
//! - tokio 的标准输入在进程退出时会卡住运行时。这里用单独的线程读，退出时不必等它。
//!
//! 写入也由单独的线程完成，每次写整行，消息之间不会交错。

use std::io::{BufRead, Read, Write};
use std::sync::mpsc as std_mpsc;

use rmcp::service::{RoleServer, RxJsonRpcMessage, ServerInitializeError, TxJsonRpcMessage};
use rmcp::transport::Transport;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::message::{self, INVALID_REQUEST, MAX_MESSAGE, error_reply, request_id};
use crate::server::McpServer;

/// 一行输入。
enum Line {
    Message(Vec<u8>),
    TooLong,
}

/// 读一行，最多保留 [`MAX_MESSAGE`] 字节；更长的读完丢掉。`None` 表示输入结束。
fn read_line(r: &mut impl BufRead) -> std::io::Result<Option<Line>> {
    let mut buf = Vec::new();
    let max = MAX_MESSAGE as u64 + 1;
    if r.by_ref().take(max).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') || buf.len() <= MAX_MESSAGE {
        return Ok(Some(Line::Message(buf)));
    }
    loop {
        buf.clear();
        if r.by_ref().take(max).read_until(b'\n', &mut buf)? == 0 || buf.last() == Some(&b'\n') {
            return Ok(Some(Line::TooLong));
        }
    }
}

type Ack = oneshot::Sender<std::io::Result<()>>;

/// 逐行收发消息的传输。
pub struct LineTransport {
    input: mpsc::Receiver<Line>,
    output: Option<std_mpsc::Sender<(String, Option<Ack>)>>,
    finished: Option<oneshot::Receiver<()>>,
}

impl std::fmt::Debug for LineTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LineTransport").finish_non_exhaustive()
    }
}

impl LineTransport {
    /// 启动读、写两个线程。读线程在输入结束或传输被丢弃后的下一行结束。
    ///
    /// # Errors
    ///
    /// 不能创建线程。
    pub fn new(
        mut input: impl BufRead + Send + 'static,
        mut output: impl Write + Send + 'static,
    ) -> std::io::Result<Self> {
        let (in_tx, in_rx) = mpsc::channel(64);
        std::thread::Builder::new()
            .name("mcp-stdin".into())
            .spawn(move || {
                loop {
                    match read_line(&mut input) {
                        Ok(Some(l)) => {
                            if in_tx.blocking_send(l).is_err() {
                                return;
                            }
                        }
                        Ok(None) => return,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(e) => {
                            tracing::warn!(%e, "standard input failed");
                            return;
                        }
                    }
                }
            })?;
        let (out_tx, out_rx) = std_mpsc::channel::<(String, Option<Ack>)>();
        let (done_tx, done_rx) = oneshot::channel();
        std::thread::Builder::new()
            .name("mcp-stdout".into())
            .spawn(move || {
                for (mut line, ack) in out_rx {
                    line.push('\n');
                    let r = output
                        .write_all(line.as_bytes())
                        .and_then(|()| output.flush());
                    if let Some(ack) = ack {
                        let _ = ack.send(r);
                    }
                }
                let _ = done_tx.send(());
            })?;
        Ok(Self {
            input: in_rx,
            output: Some(out_tx),
            finished: Some(done_rx),
        })
    }

    fn reply(&self, v: &Value) {
        if let Some(tx) = &self.output {
            let _ = tx.send((v.to_string(), None));
        }
    }

    /// 一行输入对应的消息；空行、形状不对的（已经回复）、不认识的通知返回 `None`。
    fn accept(&self, line: Line) -> Option<RxJsonRpcMessage<RoleServer>> {
        let Line::Message(raw) = line else {
            self.reply(&error_reply(None, INVALID_REQUEST, "message too long"));
            return None;
        };
        if raw.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        let msg = match message::parse(&raw) {
            Ok(m) => m,
            Err(reply) => {
                if let Some(r) = reply {
                    self.reply(&r);
                }
                return None;
            }
        };
        let id = msg.as_object().and_then(request_id).cloned();
        let has_method = msg.get("method").is_some();
        match serde_json::from_value::<RxJsonRpcMessage<RoleServer>>(msg) {
            Ok(m) => Some(m),
            Err(e) => {
                if has_method && let Some(id) = &id {
                    self.reply(&error_reply(
                        Some(id),
                        INVALID_REQUEST,
                        &format!("invalid request: {e}"),
                    ));
                } else {
                    tracing::debug!(%e, "message ignored");
                }
                None
            }
        }
    }
}

impl Transport<RoleServer> for LineTransport {
    type Error = std::io::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let closed = || std::io::Error::from(std::io::ErrorKind::BrokenPipe);
        // 在这里就排进队列：返回的 future 被丢弃时，整行仍会写出
        let queued = serde_json::to_string(&item)
            .map_err(std::io::Error::other)
            .and_then(|line| {
                let (tx, rx) = oneshot::channel();
                let out = self.output.as_ref().ok_or_else(closed)?;
                out.send((line, Some(tx))).map_err(|_| closed())?;
                Ok(rx)
            });
        async move { queued?.await.map_err(|_| closed())? }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        loop {
            let line = self.input.recv().await?;
            if let Some(m) = self.accept(line) {
                return Some(m);
            }
        }
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        self.output = None;
        if let Some(done) = self.finished.take() {
            // 对方不读时写线程会一直阻塞，不等它
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), done).await;
        }
        Ok(())
    }
}

/// 在标准输入输出上运行，直到输入结束或 `stop` 触发。
///
/// # Errors
///
/// 不能创建线程；协议的第一条消息不是请求。
pub async fn serve(
    server: McpServer,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
    stop: CancellationToken,
) -> std::io::Result<()> {
    let transport = LineTransport::new(input, output)?;
    match Box::pin(rmcp::service::serve_server_with_ct(server, transport, stop)).await {
        Ok(running) => {
            let reason = running.waiting().await.map_err(std::io::Error::other)?;
            tracing::info!(?reason, "mcp connection closed");
            Ok(())
        }
        // 还没有收到请求就断开、被中断：正常退出
        Err(ServerInitializeError::ConnectionClosed(_) | ServerInitializeError::Cancelled) => {
            Ok(())
        }
        Err(e) => Err(std::io::Error::other(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_dropped_and_the_next_one_is_read() {
        let mut text = vec![b'x'; MAX_MESSAGE * 2 + 5];
        text.extend_from_slice(b"\n{}\nlast");
        let mut r = std::io::Cursor::new(text);
        assert!(matches!(read_line(&mut r), Ok(Some(Line::TooLong))));
        assert!(matches!(read_line(&mut r), Ok(Some(Line::Message(b))) if b == b"{}\n"));
        assert!(matches!(read_line(&mut r), Ok(Some(Line::Message(b))) if b == b"last"));
        assert!(matches!(read_line(&mut r), Ok(None)));
    }
}
