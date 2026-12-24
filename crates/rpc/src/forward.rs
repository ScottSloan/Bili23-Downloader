//! `bili23 mcp` 把工具调用转给界面（ADR-010 方案 C）：界面开着、开关也打开时，任务直接出现在它的下载列表里。
//!
//! 每次调用单独连接、单独判断，所以界面随时打开或关闭都不影响：连不上时由本进程执行。发送令牌之前，先在**同一个连接**上
//! 让对方用令牌证明自己（`bili23_app::mcp::proof`）；请求一旦发出，出错时只报告，不在本地重做，以免执行两次。

use std::time::Duration;

use bili23_app::App;
use bili23_app::mcp::{proof, random_hex, same_secret};
use bili23_domain::{CoreError, ErrorCode};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::client::conn::http1::{self, SendRequest};
use hyper::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HOST};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rmcp::ErrorData;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::http::{NONCE_HEADER, PATH, PROOF_PATH};
use crate::tools::Progress;

/// 连接并核对对方身份的时限。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// 多久收不到任何内容就当作断开。界面每 15 秒发一次保活。
const SILENCE: Duration = Duration::from_secs(45);
/// 回复的大小上限。
const MAX_REPLY: usize = 32 * 1024 * 1024;
/// 界面与命令行可能不是同一个版本，用两边都支持的旧协议，不必带那一代才有的请求头。
const PROTOCOL: &str = "2025-06-18";

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// 转发的结果。
#[derive(Debug)]
pub(crate) enum Forwarded {
    /// 界面给出的结果
    Done(Box<CallToolResult>),
    /// 界面返回的协议错误
    Refused(ErrorData),
    /// 没有得到结果
    Failed(CoreError),
    /// 客户端取消了请求
    Cancelled,
}

/// 已经核对过身份的连接，只用一次。丢弃时断开，界面随之取消还没完成的请求。
pub(crate) struct Link {
    sender: SendRequest<Full<Bytes>>,
    connection: JoinHandle<()>,
    port: u16,
    token: String,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.connection.abort();
    }
}

fn request(port: u16, method: Method, path: &str) -> hyper::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, format!("127.0.0.1:{port}"))
}

/// 连接界面的端点。`None` 表示由本进程执行：界面没开、没有打开开关、连不上，或者对方证明不了自己。
pub(crate) async fn connect(app: &App) -> Option<Link> {
    let port = app.gui_mcp_port()?;
    let link = tokio::time::timeout(CONNECT_TIMEOUT, open(app, port)).await;
    match link {
        Ok(Ok(l)) => Some(l),
        Ok(Err(e)) => {
            tracing::warn!(port, %e, "not forwarding to the application");
            None
        }
        Err(_) => {
            tracing::warn!(port, "the application did not answer in time");
            None
        }
    }
}

async fn open(app: &App, port: u16) -> Result<Link, Problem> {
    let token = app
        .mcp_token()
        .await
        .map_err(|e| format!("{}: {}", e.code, e.dev_message))?
        .ok_or("no token")?;
    let stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let (sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
    let mut link = Link {
        sender,
        connection: tokio::spawn(async move {
            let _ = connection.await;
        }),
        port,
        token,
    };
    let nonce = random_hex();
    let ask = request(port, Method::GET, PROOF_PATH)
        .header(NONCE_HEADER, &nonce)
        .body(Full::default())?;
    let answer = link.sender.send_request(ask).await?;
    let ok = answer.status() == StatusCode::OK;
    let answer = Limited::new(answer.into_body(), 1024).collect().await?;
    let answer = String::from_utf8_lossy(&answer.to_bytes()).into_owned();
    if !ok || !same_secret(&answer, &proof(&link.token, port, &nonce)) {
        return Err("the program on this port could not prove that it is the application".into());
    }
    // 只在证明过的这个连接上发送令牌
    link.sender.ready().await?;
    Ok(link)
}

impl Link {
    /// 调用一个工具。
    pub(crate) async fn call(
        mut self,
        params: &CallToolRequestParams,
        progress: Option<Progress>,
        cancel: &CancellationToken,
    ) -> Forwarded {
        let mut p = json!({"name": params.name, "arguments": params.arguments});
        if progress.is_some() {
            p["_meta"] = json!({"progressToken": 1});
        }
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": p});
        let done = tokio::select! {
            () = cancel.cancelled() => return Forwarded::Cancelled,
            r = self.exchange(&body, progress) => r,
        };
        done.unwrap_or_else(|e| {
            tracing::warn!(%e, "lost the connection to the application");
            Forwarded::Failed(CoreError::new(
                ErrorCode::IoOther,
                "the application was closed or stopped answering before it returned a result; \
                 the operation may have taken effect, check list_tasks before trying again",
            ))
        })
    }

    async fn exchange(
        &mut self,
        body: &Value,
        progress: Option<Progress>,
    ) -> Result<Forwarded, Problem> {
        let req = request(self.port, Method::POST, PATH)
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .header(ACCEPT, "application/json, text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .header("mcp-protocol-version", PROTOCOL)
            .body(Full::from(body.to_string()))?;
        let res = self.sender.send_request(req).await?;
        let status = res.status();
        // 这些都是在执行之前拒绝的
        let refused = match status {
            StatusCode::UNAUTHORIZED => Some("the token has just been replaced"),
            StatusCode::SERVICE_UNAVAILABLE => {
                Some("the application is handling too many requests at the same time")
            }
            _ => None,
        };
        if let Some(why) = refused {
            let mut e = CoreError::new(ErrorCode::IoOther, format!("{why}; try again"));
            e.retryable = true;
            return Ok(Forwarded::Failed(e));
        }
        let sse = res
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        if sse {
            return events(res, progress).await;
        }
        let raw = Limited::new(res.into_body(), MAX_REPLY).collect().await?;
        let v: Value =
            serde_json::from_slice(&raw.to_bytes()).map_err(|_| format!("HTTP {status}"))?;
        result(v)?.ok_or_else(|| format!("HTTP {status}").into())
    }
}

/// 一条消息是不是这次调用的结果。
fn result(mut v: Value) -> Result<Option<Forwarded>, Problem> {
    if v.get("method").is_some() {
        return Ok(None);
    }
    if let Some(e) = v.get_mut("error") {
        return Ok(Some(Forwarded::Refused(serde_json::from_value(e.take())?)));
    }
    match v.get_mut("result") {
        Some(r) => Ok(Some(Forwarded::Done(serde_json::from_value(r.take())?))),
        None => Ok(None),
    }
}

/// 逐条读事件流，直到收到结果；中间的进度转给客户端。
async fn events(res: Response<Incoming>, progress: Option<Progress>) -> Result<Forwarded, Problem> {
    let mut body = res.into_body();
    let mut lines = Lines::default();
    loop {
        let frame = tokio::time::timeout(SILENCE, body.frame())
            .await?
            .ok_or("the stream ended without a result")??;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        for text in lines.push(&data)? {
            let v: Value = serde_json::from_str(&text)?;
            if v["method"] == "notifications/progress" {
                if let Some(f) = &progress {
                    let p = &v["params"];
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    // 从 1 开始的次数
                    let n = p["progress"].as_f64().unwrap_or_default() as u64;
                    f(n, p["message"].as_str().unwrap_or_default().to_owned());
                }
            } else if let Some(r) = result(v)? {
                return Ok(r);
            }
        }
    }
}

/// 从事件流中取出每条事件的 `data`。
#[derive(Default)]
struct Lines {
    pending: Vec<u8>,
    data: String,
    total: usize,
}

impl Lines {
    fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, Problem> {
        self.total += chunk.len();
        if self.total > MAX_REPLY {
            return Err("the reply is too large".into());
        }
        let mut out = Vec::new();
        for part in chunk.split_inclusive(|b| *b == b'\n') {
            self.pending.extend_from_slice(part);
            if self.pending.last() != Some(&b'\n') {
                break;
            }
            let line = std::mem::take(&mut self.pending);
            let line = std::str::from_utf8(&line)?.trim_end_matches(['\r', '\n']);
            if let Some(d) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(d.strip_prefix(' ').unwrap_or(d));
            } else if line.is_empty() && !self.data.is_empty() {
                out.push(std::mem::take(&mut self.data));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 事件可能在任何字节处断开，包括一个汉字的中间。
    #[test]
    fn events_split_anywhere() {
        let text = ": 保活\n\nevent: message\ndata: {\"a\":\"标题\"}\n\nid: 1\ndata:x\r\ndata: y\r\n\r\ndata: 未完";
        for size in 1..text.len() {
            let mut l = Lines::default();
            let got: Vec<String> = text
                .as_bytes()
                .chunks(size)
                .flat_map(|c| l.push(c).unwrap())
                .collect();
            assert_eq!(got, ["{\"a\":\"标题\"}", "x\ny"], "{size}");
        }
        let mut l = Lines {
            total: MAX_REPLY,
            ..Lines::default()
        };
        assert!(l.push(b"x").is_err());
    }
}
