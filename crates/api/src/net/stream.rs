//! 下载与探测用的流式 HTTP 客户端（ADR-003 §2；P3 执行清单第 6 项）。
//!
//! 与 [`super::http::HttpTransport`] 共用同一套 reqwest 构建与错误归类，但不把整个响应读进内存：
//! 调用方逐块读取正文（分片下载），或只看响应头（CDN 探测）。下载与探测各建一个实例（`Purpose::Download` /
//! `Purpose::Probe`），连接池与 API 客户端互相隔离（#509 的教训）。
//!
//! 这里只做"发请求、给响应"：Range 校验、节点健康度、回退都在 `bili23-download` 中。

use bili23_domain::CoreError;
pub use bytes::Bytes;

use super::error::{TransportError, TransportErrorKind};
use super::http::{HttpConfig, build_client, classify, describe};
use super::proxy::{ProxyConfig, SystemProxy, routes_via_proxy};

/// 请求方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamMethod {
    /// HEAD（探测）
    Head,
    /// GET
    Get,
}

/// 一次流式请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRequest {
    /// 完整地址（含 CDN 下发的鉴权参数；不要写进日志）
    pub url: String,
    /// 方法
    pub method: StreamMethod,
    /// 字节区间：起点与**闭区间**终点；终点为 `None` 表示到文件末尾
    pub range: Option<(u64, Option<u64>)>,
    /// 额外的请求头（例如 `Referer`）
    pub headers: Vec<(String, String)>,
}

impl StreamRequest {
    /// GET 一个区间。
    pub fn range(url: impl Into<String>, start: u64, end_inclusive: Option<u64>) -> Self {
        Self {
            url: url.into(),
            method: StreamMethod::Get,
            range: Some((start, end_inclusive)),
            headers: Vec::new(),
        }
    }

    /// HEAD。
    pub fn head(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            method: StreamMethod::Head,
            range: None,
            headers: Vec::new(),
        }
    }

    /// 追加请求头。
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// 响应：状态码、响应头，以及可以逐块读取的正文。
#[derive(Debug)]
pub struct StreamResponse {
    /// HTTP 状态码
    pub status: u16,
    /// 响应头
    pub headers: Vec<(String, String)>,
    /// 请求是否经过代理
    pub via_proxy: bool,
    body: Option<reqwest::Response>,
}

impl StreamResponse {
    /// 第一个同名响应头的值（不区分大小写）。
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// 读取下一块正文；读完时返回 `None`。读超时（两块之间的间隔超过配置）报 `Timeout`。
    ///
    /// # Errors
    ///
    /// 连接中断、读超时等传输层错误。
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, TransportError> {
        let via_proxy = self.via_proxy;
        match self.body.as_mut() {
            None => Ok(None),
            Some(resp) => resp.chunk().await.map_err(|e| {
                TransportError::new(body_kind(&e, via_proxy), via_proxy, describe(&e))
            }),
        }
    }
}

/// 读正文时出错：连接层的归类照旧，其余（对端提前断开等）算连接失败，以便换节点重试。
fn body_kind(e: &reqwest::Error, via_proxy: bool) -> TransportErrorKind {
    match classify(e, via_proxy) {
        TransportErrorKind::Decode | TransportErrorKind::Other => TransportErrorKind::Connect,
        k => k,
    }
}

/// 流式客户端。
#[derive(Debug, Clone)]
pub struct StreamClient {
    client: reqwest::Client,
    proxy: ProxyConfig,
    system: Option<std::sync::Arc<SystemProxy>>,
}

impl StreamClient {
    /// 按配置建立客户端（通常是 `Purpose::Download` 或 `Purpose::Probe`）。
    ///
    /// # Errors
    ///
    /// 同 [`super::http::HttpTransport::new`]。
    pub fn new(cfg: &HttpConfig) -> Result<Self, CoreError> {
        let (client, system) = build_client(cfg)?;
        Ok(Self {
            client,
            proxy: cfg.proxy.clone(),
            system: system.map(std::sync::Arc::new),
        })
    }

    /// 当前的代理配置（错误归类时写入 `proxy_mode`）。
    pub fn proxy(&self) -> &ProxyConfig {
        &self.proxy
    }

    /// 发出请求，收到响应头后返回；正文由调用方逐块读取。非 2xx 也照常返回（由调用方判断）。
    ///
    /// # Errors
    ///
    /// 连接、TLS、代理、超时等传输层错误。
    pub async fn open(&self, req: &StreamRequest) -> Result<StreamResponse, TransportError> {
        let via_proxy = routes_via_proxy(&self.proxy, self.system.as_deref(), &req.url);
        let mut rb = match req.method {
            StreamMethod::Head => self.client.head(&req.url),
            StreamMethod::Get => self.client.get(&req.url),
        };
        if let Some((start, end)) = req.range {
            let v = match end {
                Some(end) => format!("bytes={start}-{end}"),
                None => format!("bytes={start}-"),
            };
            rb = rb.header(reqwest::header::RANGE, v);
        }
        for (k, v) in &req.headers {
            rb = rb.header(k, v);
        }
        let resp = rb
            .send()
            .await
            .map_err(|e| TransportError::new(classify(&e, via_proxy), via_proxy, describe(&e)))?;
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
        let body = (req.method == StreamMethod::Get).then_some(resp);
        Ok(StreamResponse {
            status,
            headers,
            via_proxy,
            body,
        })
    }
}
