//! 界面内的 HTTP 端点（ADR-010 §3、§6）：`http://127.0.0.1:<端口>/mcp`。
//!
//! 每个请求按这个顺序检查，前一项不过就不看后面的：`Host` → `Origin` → 路径 → 令牌 → 同时处理的请求数 → 请求体大小
//! → 消息形状（[`crate::message`]），全部通过才交给 SDK。
//!
//! - 只监听 `127.0.0.1`。`Host` 必须是本端点的地址（防 DNS 重绑定）；带 `Origin` 的请求来自网页，一律拒绝；
//! - 令牌要用 `Authorization: Bearer` 发送，定长比较，交给 SDK 之前从请求头中去掉；
//! - 不建立协议会话：每个请求单独处理，界面重启之后客户端不必重新连接；
//! - [`PROOF_PATH`] 不需要令牌，让 `bili23 mcp` 在发送令牌之前确认对方是谁（见 `bili23_app::mcp`）。

use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bili23_app::mcp::{proof, same_secret};
use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::header::{
    AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap, ORIGIN, RETRY_AFTER,
    WWW_AUTHENTICATE,
};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

use crate::message::{self, MAX_MESSAGE};
use crate::server::McpServer;

/// 端点的路径。
pub const PATH: &str = "/mcp";
/// 证明身份的路径。
pub const PROOF_PATH: &str = "/mcp/proof";
/// 证明用的一次性随机数所在的请求头。
pub const NONCE_HEADER: &str = "x-bili23-nonce";
/// 同时处理的请求数上限。
pub const MAX_REQUESTS: usize = 16;
/// 同时保持的连接数上限，超出时直接断开新的。
const MAX_CONNECTIONS: usize = 64;
/// 等请求头、等下一个请求的时限。
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);
/// 收完请求体的时限。
const BODY_TIMEOUT: Duration = Duration::from_secs(30);
/// 停止时等进行中的回复结束多久。
const STOP_BUDGET: Duration = Duration::from_secs(1);

type ResponseBody = BoxBody<Bytes, Infallible>;
type Reply = Response<ResponseBody>;

fn reply(status: StatusCode, content_type: &'static str, body: impl Into<Bytes>) -> Reply {
    let mut r = Response::new(Full::new(body.into()).boxed());
    *r.status_mut() = status;
    let v = hyper::header::HeaderValue::from_static(content_type);
    r.headers_mut().insert(CONTENT_TYPE, v);
    r
}

fn refuse(status: StatusCode, why: &'static str) -> Reply {
    reply(status, "text/plain; charset=utf-8", why)
}

/// 只出现一次的请求头。
fn single(h: &HeaderMap, name: impl hyper::header::AsHeaderName) -> Option<&str> {
    let mut all = h.get_all(name).iter();
    let v = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(v)
}

/// 回复发完之前占着一个名额。
struct Counted {
    body: ResponseBody,
    _permit: OwnedSemaphorePermit,
}

impl Body for Counted {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        Pin::new(&mut self.body).poll_frame(cx)
    }
    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }
    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

struct Shared {
    port: u16,
    token: String,
    requests: Arc<Semaphore>,
    service: StreamableHttpService<McpServer, NeverSessionManager>,
}

impl Shared {
    fn host_allowed(&self, req: &Request<Incoming>) -> bool {
        let ok = |s: &str| {
            s.rsplit_once(':').is_some_and(|(host, port)| {
                port.parse() == Ok(self.port)
                    && (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
            })
        };
        single(req.headers(), HOST).is_some_and(ok)
            && req.uri().authority().is_none_or(|a| ok(a.as_str()))
    }

    fn authorized(&self, h: &HeaderMap) -> bool {
        single(h, AUTHORIZATION)
            .and_then(|v| v.split_once(' '))
            .is_some_and(|(scheme, t)| {
                scheme.eq_ignore_ascii_case("bearer") && same_secret(t.trim(), &self.token)
            })
    }

    fn prove(&self, req: &Request<Incoming>) -> Reply {
        match single(req.headers(), NONCE_HEADER) {
            Some(n) if n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit()) => reply(
                StatusCode::OK,
                "text/plain",
                proof(&self.token, self.port, n),
            ),
            _ => refuse(StatusCode::BAD_REQUEST, "invalid nonce"),
        }
    }

    async fn handle(&self, req: Request<Incoming>) -> Reply {
        if !self.host_allowed(&req) {
            tracing::warn!("mcp request refused: wrong Host");
            return refuse(StatusCode::FORBIDDEN, "Host is not allowed");
        }
        if req.headers().contains_key(ORIGIN) {
            tracing::warn!("mcp request refused: sent by a web page");
            return refuse(
                StatusCode::FORBIDDEN,
                "requests from web pages are not allowed",
            );
        }
        match req.uri().path() {
            PATH => {}
            PROOF_PATH => return self.prove(&req),
            _ => return refuse(StatusCode::NOT_FOUND, "not found"),
        }
        if !self.authorized(req.headers()) {
            tracing::warn!("mcp request refused: missing or wrong token");
            let mut r = refuse(
                StatusCode::UNAUTHORIZED,
                "missing or wrong token; copy the client configuration from Bili23 Downloader again",
            );
            let v = hyper::header::HeaderValue::from_static("Bearer");
            r.headers_mut().insert(WWW_AUTHENTICATE, v);
            return r;
        }
        let Ok(permit) = self.requests.clone().try_acquire_owned() else {
            let mut r = refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                "too many requests at the same time",
            );
            let v = hyper::header::HeaderValue::from_static("1");
            r.headers_mut().insert(RETRY_AFTER, v);
            return r;
        };
        let (mut parts, body) = req.into_parts();
        // 后面的代码用不到令牌
        parts.headers.remove(AUTHORIZATION);
        let body = if parts.method == Method::POST {
            match read_message(&parts.headers, body).await {
                Ok(b) => b,
                Err(r) => return *r,
            }
        } else {
            Bytes::new()
        };
        let req = Request::from_parts(parts, Full::new(body));
        self.service.handle(req).await.map(|body| {
            Counted {
                body,
                _permit: permit,
            }
            .boxed()
        })
    }
}

/// 收下请求体并检查形状。
async fn read_message(h: &HeaderMap, body: Incoming) -> Result<Bytes, Box<Reply>> {
    let too_large = || {
        Box::new(refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "the request body is larger than 1 MiB",
        ))
    };
    let declared = single(h, CONTENT_LENGTH).and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > MAX_MESSAGE as u64) {
        return Err(too_large());
    }
    let read = Limited::new(body, MAX_MESSAGE).collect();
    let raw = match tokio::time::timeout(BODY_TIMEOUT, read).await {
        Ok(Ok(b)) => b.to_bytes(),
        Ok(Err(e)) if e.is::<LengthLimitError>() => return Err(too_large()),
        Ok(Err(_)) => {
            return Err(Box::new(refuse(
                StatusCode::BAD_REQUEST,
                "the request body is incomplete",
            )));
        }
        Err(_) => {
            return Err(Box::new(refuse(
                StatusCode::REQUEST_TIMEOUT,
                "the request body took too long",
            )));
        }
    };
    match message::parse(&raw) {
        Ok(v) => Ok(v.to_string().into()),
        // 通知没有编号可回
        Err(e) => {
            let text = e.map(|v| v.to_string()).unwrap_or_default();
            Err(Box::new(reply(
                StatusCode::BAD_REQUEST,
                "application/json",
                text,
            )))
        }
    }
}

/// 正在运行的 HTTP 端点。要用 [`HttpServer::stop`] 停止；丢弃时后台任务也会停下，但不等它。
#[derive(Debug)]
pub struct HttpServer {
    port: u16,
    stop: CancellationToken,
    task: JoinHandle<()>,
}

impl HttpServer {
    /// 在 `127.0.0.1:port` 上启动。`port` 为 0 时由系统选（测试用）。
    ///
    /// # Errors
    ///
    /// 端口被占用、没有权限。
    pub async fn start(server: McpServer, port: u16, token: String) -> std::io::Result<Self> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).await?;
        let port = listener.local_addr()?.port();
        let stop = CancellationToken::new();
        let config = StreamableHttpServerConfig::default()
            .with_allowed_hosts(["127.0.0.1", "localhost"])
            .enforce_origin_validation()
            .with_legacy_session_mode(false)
            .with_sse_retry(None)
            .with_max_request_body_bytes(MAX_MESSAGE)
            .with_cancellation_token(stop.child_token());
        let shared = Arc::new(Shared {
            port,
            token,
            requests: Arc::new(Semaphore::new(MAX_REQUESTS)),
            service: StreamableHttpService::new(
                move || Ok(server.clone()),
                Arc::new(NeverSessionManager::default()),
                config,
            ),
        });
        let task = tokio::spawn(accept(listener, shared, stop.clone()));
        Ok(Self { port, stop, task })
    }

    /// 端口。
    pub fn port(&self) -> u16 {
        self.port
    }

    /// 停止：不再接受连接，进行中的请求随即取消，最多等 1 秒让回复发完。返回之后端口已经释放。
    pub async fn stop(mut self) {
        self.stop.cancel();
        let _ = (&mut self.task).await;
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

async fn accept(listener: TcpListener, shared: Arc<Shared>, stop: CancellationToken) {
    let mut open = JoinSet::new();
    loop {
        let stream = tokio::select! {
            () = stop.cancelled() => break,
            Some(_) = open.join_next() => continue,
            r = listener.accept() => match r {
                Ok((s, _)) => s,
                Err(e) => {
                    tracing::warn!(%e, "mcp endpoint cannot accept connections");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            },
        };
        if open.len() < MAX_CONNECTIONS {
            open.spawn(serve(stream, shared.clone(), stop.clone()));
        }
    }
    drop(listener);
    while open.join_next().await.is_some() {}
}

async fn serve(stream: TcpStream, shared: Arc<Shared>, stop: CancellationToken) {
    let service = service_fn(move |req| {
        let shared = shared.clone();
        async move { Ok::<_, Infallible>(shared.handle(req).await) }
    });
    let conn = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .max_buf_size(64 * 1024)
        .serve_connection(TokioIo::new(stream), service);
    let mut conn = std::pin::pin!(conn);
    tokio::select! {
        r = conn.as_mut() => if let Err(e) = r {
            tracing::debug!(%e, "mcp connection closed");
        },
        () = stop.cancelled() => {
            conn.as_mut().graceful_shutdown();
            let _ = tokio::time::timeout(STOP_BUDGET, conn).await;
        }
    }
}
