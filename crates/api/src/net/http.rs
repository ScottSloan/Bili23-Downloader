//! 基于 reqwest 的传输层（ADR-003 §2）。
//!
//! 三种用途各建一个独立的客户端，连接池互相隔离（#509 的教训：一个池耗尽不能拖垮其他用途）：
//!
//! | 用途 | 超时（连接 / 读 / 整体） | 其他 |
//! |---|---|---|
//! | API | 15 s / 10 s / 30 s | 只跟随站内跳转（R5 §6.2 第 5 项） |
//! | 下载（P3） | 15 s / 10 s / 无 | `Accept-Encoding: identity`，固定 HTTP/1.1，空闲连接上限 = 线程数 |
//! | 探测（P3） | 5 s / 5 s / 10 s | 不带 Cookie |
//!
//! 重试不在这里：reqwest 0.13 默认会重试协议层的拒绝，这里显式关掉，所有重试都由 `client` 按 ADR-003 的表决定。

use std::time::Duration;

use bili23_domain::CoreError;

use super::error::{TransportError, TransportErrorKind};
use super::proxy::{ProxyConfig, SystemProxy, routes_via_proxy};
use super::request::{Body, Method, ResponseKind};
use super::transport::{BoxFuture, Payload, Transport, WireRequest, WireResponse};

/// 客户端的用途。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// 解析、登录、元数据
    Api,
    /// 分片下载
    Download,
    /// CDN 探测
    Probe,
}

/// 客户端配置。
#[derive(Debug, Clone)]
pub struct HttpConfig {
    /// 用途
    pub purpose: Purpose,
    /// 代理
    pub proxy: ProxyConfig,
    /// User-Agent
    pub user_agent: String,
    /// 连接超时（含 TLS 握手与代理隧道）
    pub connect_timeout: Duration,
    /// 读超时：两次收到数据之间的最长间隔
    pub read_timeout: Duration,
    /// 整体超时
    pub total_timeout: Option<Duration>,
    /// 每个主机的空闲连接上限
    pub max_idle_per_host: usize,
    /// 是否允许 HTTP/2（API 客户端默认关闭，P2 清单 Q4；下载客户端始终关闭）
    pub http2: bool,
}

impl HttpConfig {
    /// 按用途给出默认值。
    pub fn new(purpose: Purpose, proxy: ProxyConfig, user_agent: impl Into<String>) -> Self {
        let (connect, read, total, idle) = match purpose {
            Purpose::Api => (15, 10, Some(30), 8),
            Purpose::Download => (15, 10, None, 8),
            Purpose::Probe => (5, 5, Some(10), 4),
        };
        Self {
            purpose,
            proxy,
            user_agent: user_agent.into(),
            connect_timeout: Duration::from_secs(connect),
            read_timeout: Duration::from_secs(read),
            total_timeout: total.map(Duration::from_secs),
            max_idle_per_host: idle,
            http2: false,
        }
    }
}

/// 拦下站外跳转时放进错误链的标记。
#[derive(Debug)]
struct RedirectBlocked(String);

impl std::fmt::Display for RedirectBlocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "redirect to {} blocked", self.0)
    }
}

impl std::error::Error for RedirectBlocked {}

/// reqwest 传输层。
#[derive(Debug)]
pub struct HttpTransport {
    client: reqwest::Client,
    proxy: ProxyConfig,
    system: Option<SystemProxy>,
}

impl HttpTransport {
    /// 按配置建立客户端。
    ///
    /// # Errors
    ///
    /// 代理地址不合法（`ARG_INVALID`），或者 TLS 后端初始化失败（`INTERNAL`）。
    pub fn new(cfg: &HttpConfig) -> Result<Self, CoreError> {
        let (client, system) = build_client(cfg)?;
        Ok(Self {
            client,
            proxy: cfg.proxy.clone(),
            system,
        })
    }

    async fn run(&self, req: &WireRequest) -> Result<WireResponse, TransportError> {
        let via_proxy = routes_via_proxy(&self.proxy, self.system.as_ref(), &req.url);
        let err = |e: &reqwest::Error| {
            TransportError::new(classify(e, via_proxy), via_proxy, describe(e))
        };
        let url = req.full_url();
        let mut rb = match req.method {
            Method::Get => self.client.get(&url),
            Method::Post => self.client.post(&url),
        };
        for (k, v) in &req.headers {
            rb = rb.header(k, v);
        }
        rb = match &req.body {
            None => rb,
            Some(Body::Json(v)) => rb.json(v),
            Some(Body::Raw { content_type, data }) => rb
                .header(reqwest::header::CONTENT_TYPE, content_type)
                .body(data.clone()),
        };
        let resp = rb.send().await.map_err(|e| err(&e))?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_owned(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        let final_url = resp.url().to_string();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            let text: String = text.chars().take(4096).collect();
            return Ok(WireResponse {
                status,
                headers,
                payload: Payload::Text(text),
            });
        }
        let payload = match req.response {
            ResponseKind::Json => {
                let bytes = resp.bytes().await.map_err(|e| err(&e))?;
                Payload::Json(serde_json::from_slice(&bytes).map_err(|e| {
                    TransportError::new(
                        TransportErrorKind::Decode,
                        via_proxy,
                        format!("invalid json: {e}"),
                    )
                })?)
            }
            ResponseKind::Text => Payload::Text(resp.text().await.map_err(|e| err(&e))?),
            ResponseKind::Bytes => {
                Payload::Bytes(resp.bytes().await.map_err(|e| err(&e))?.to_vec())
            }
            ResponseKind::RedirectUrl => Payload::Redirect(final_url),
        };
        Ok(WireResponse {
            status,
            headers,
            payload,
        })
    }
}

impl Transport for HttpTransport {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(self.run(req))
    }
}

/// 按配置建立 reqwest 客户端；"跟随系统"时一并返回探测到的系统代理（错误归类时判断是否经过代理）。
pub(crate) fn build_client(
    cfg: &HttpConfig,
) -> Result<(reqwest::Client, Option<SystemProxy>), CoreError> {
    cfg.proxy.validate()?;
    let mut b = reqwest::Client::builder()
        .user_agent(cfg.user_agent.clone())
        .connect_timeout(cfg.connect_timeout)
        .read_timeout(cfg.read_timeout)
        .pool_max_idle_per_host(cfg.max_idle_per_host)
        .pool_idle_timeout(Duration::from_secs(60))
        .retry(reqwest::retry::never());
    if let Some(t) = cfg.total_timeout {
        b = b.timeout(t);
    }
    if !cfg.http2 || cfg.purpose == Purpose::Download {
        b = b.http1_only();
    }
    b = match cfg.purpose {
        Purpose::Api => b.redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("too many redirects");
            }
            let host = attempt.url().host_str().unwrap_or_default().to_owned();
            if crate::endpoints::redirect_allowed(&host) {
                attempt.follow()
            } else {
                attempt.error(RedirectBlocked(host))
            }
        })),
        Purpose::Download | Purpose::Probe => b.redirect(reqwest::redirect::Policy::limited(5)),
    };
    let mut system = None;
    b = match &cfg.proxy {
        ProxyConfig::Disabled => b.no_proxy(),
        ProxyConfig::System => {
            system = Some(SystemProxy::detect());
            b
        }
        ProxyConfig::Manual {
            url,
            username,
            password,
        } => {
            let mut p = reqwest::Proxy::all(url.as_str()).map_err(|e| {
                CoreError::new(
                    bili23_domain::ErrorCode::ArgInvalid,
                    format!("invalid proxy: {e}"),
                )
            })?;
            if let Some(u) = username {
                p = p.basic_auth(u, password.as_deref().unwrap_or_default());
            }
            b.proxy(p)
        }
    };
    let client = b.build().map_err(|e| {
        CoreError::new(
            bili23_domain::ErrorCode::Internal,
            format!("http client init failed: {e}"),
        )
    })?;
    Ok((client, system))
}

/// 依次访问错误链（包括 `io::Error` 内部包装的错误）。
fn chain<'a>(
    e: &'a (dyn std::error::Error + 'static),
) -> Vec<&'a (dyn std::error::Error + 'static)> {
    let mut out = Vec::new();
    let mut cur = Some(e);
    while let Some(c) = cur {
        out.push(c);
        if let Some(io) = c.downcast_ref::<std::io::Error>()
            && let Some(inner) = io.get_ref()
        {
            out.push(inner);
            cur = inner.source();
            continue;
        }
        cur = c.source();
    }
    out
}

/// 错误链的文字（不含 URL：reqwest 顶层错误的 Display 带 URL，可能含签名参数，所以从它的 source 开始）。
pub(crate) fn describe(e: &reqwest::Error) -> String {
    use std::error::Error as _;
    match e.source() {
        Some(src) => chain(src)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(": "),
        None => "request failed".to_owned(),
    }
}

/// 把 reqwest 的错误归类（P2 清单第 3 节的表）。
pub(crate) fn classify(e: &reqwest::Error, via_proxy: bool) -> TransportErrorKind {
    let links = chain(e);
    if links
        .iter()
        .any(|c| c.downcast_ref::<RedirectBlocked>().is_some())
    {
        return TransportErrorKind::RedirectBlocked;
    }
    let text = links
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
        .to_ascii_lowercase();
    let tls = links
        .iter()
        .any(|c| c.downcast_ref::<rustls::Error>().is_some())
        || text.contains("invalid peer certificate")
        || text.contains("received corrupt message")
        || text.contains("tls handshake");
    if via_proxy {
        if text.contains("proxy authorization required") || text.contains("407") {
            return TransportErrorKind::ProxyAuth;
        }
        if text.contains("tunnel error: failed to create underlying connection") {
            return TransportErrorKind::ProxyConnect;
        }
        if text.contains("tunnel error") || tls {
            return TransportErrorKind::ProxyTunnel;
        }
        if e.is_timeout() {
            return TransportErrorKind::Timeout;
        }
        if e.is_connect() {
            return TransportErrorKind::ProxyConnect;
        }
    }
    if e.is_timeout() {
        return TransportErrorKind::Timeout;
    }
    if text.contains("dns error") || text.contains("failed to lookup address") {
        return TransportErrorKind::Dns;
    }
    if tls {
        return TransportErrorKind::Tls;
    }
    if e.is_connect() || e.is_request() {
        return TransportErrorKind::Connect;
    }
    if e.is_decode() || e.is_body() {
        return TransportErrorKind::Decode;
    }
    TransportErrorKind::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_by_purpose() {
        let api = HttpConfig::new(Purpose::Api, ProxyConfig::Disabled, "ua");
        assert_eq!(api.connect_timeout, Duration::from_secs(15));
        assert_eq!(api.total_timeout, Some(Duration::from_secs(30)));
        assert!(!api.http2);
        let dl = HttpConfig::new(Purpose::Download, ProxyConfig::Disabled, "ua");
        assert_eq!(dl.total_timeout, None);
        let probe = HttpConfig::new(Purpose::Probe, ProxyConfig::Disabled, "ua");
        assert_eq!(probe.read_timeout, Duration::from_secs(5));
        for cfg in [api, dl, probe] {
            assert!(HttpTransport::new(&cfg).is_ok());
        }
        let bad = HttpConfig::new(
            Purpose::Api,
            ProxyConfig::Manual {
                url: "socks5://h:1".into(),
                username: None,
                password: None,
            },
            "ua",
        );
        assert!(HttpTransport::new(&bad).is_err());
        let sys = HttpConfig::new(Purpose::Api, ProxyConfig::System, "ua");
        assert!(HttpTransport::new(&sys).is_ok());
        assert_eq!(
            RedirectBlocked("x".into()).to_string(),
            "redirect to x blocked"
        );
    }
}
