//! 传输层：把一次"已经准备好"的请求发出去，取回响应。
//!
//! 重试、风控、Cookie、签名都在它之上（[`crate::net::client`]），所以 parser 和这些策略都可以脱离网络测试：
//! 真实网络用 [`crate::net::http::HttpTransport`]，回放用 `crate::replay::ReplayTransport`，单元测试用脚本化的假传输。

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use super::error::TransportError;
use super::request::{Body, Method, ResponseKind};

/// 装箱的 `Send` future（trait 中的 async 方法需要对象安全）。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 发往线上的请求：地址、最终的查询参数（已签名）、请求头、请求体。
#[derive(Debug, Clone)]
pub struct WireRequest {
    /// 端点编号（日志与诊断用）
    pub endpoint: &'static str,
    /// 方法
    pub method: Method,
    /// 不含 query 的地址
    pub url: String,
    /// 最终发送的查询参数（未编码）
    pub query: Vec<(String, String)>,
    /// 请求头（`Cookie`、`Referer`、`User-Agent` 等）
    pub headers: Vec<(String, String)>,
    /// 请求体
    pub body: Option<Body>,
    /// 期望的响应形式
    pub response: ResponseKind,
}

impl WireRequest {
    /// 完整地址（query 按 Python `urlencode` 的规则编码）。
    pub fn full_url(&self) -> String {
        if self.query.is_empty() {
            self.url.clone()
        } else {
            format!("{}?{}", self.url, crate::wbi::encode_query(&self.query))
        }
    }

    /// 请求头的值（不区分大小写）。
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// 响应内容。
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// JSON
    Json(Value),
    /// 文本
    Text(String),
    /// 字节
    Bytes(Vec<u8>),
    /// 跟随跳转后的最终地址
    Redirect(String),
}

/// 响应。
#[derive(Debug, Clone, PartialEq)]
pub struct WireResponse {
    /// HTTP 状态码。非 2xx 时 `payload` 是响应正文的文本形式
    pub status: u16,
    /// 响应头（`Set-Cookie` 可能出现多次）
    pub headers: Vec<(String, String)>,
    /// 内容
    pub payload: Payload,
}

impl WireResponse {
    /// 200 + 给定内容、没有响应头（回放与测试用）。
    pub fn ok(payload: Payload) -> Self {
        Self {
            status: 200,
            headers: Vec::new(),
            payload,
        }
    }

    /// 全部同名响应头的值（不区分大小写）。
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.headers
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// 传输层。
pub trait Transport: Send + Sync {
    /// 发出请求。
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_url_and_headers() {
        let mut r = WireRequest {
            endpoint: "P01",
            method: Method::Get,
            url: "https://api.bilibili.com/x".into(),
            query: vec![],
            headers: vec![("Referer".into(), "r".into())],
            body: None,
            response: ResponseKind::Json,
        };
        assert_eq!(r.full_url(), "https://api.bilibili.com/x");
        r.query = vec![("a".into(), "1 2".into()), ("b".into(), "中".into())];
        assert_eq!(r.full_url(), "https://api.bilibili.com/x?a=1+2&b=%E4%B8%AD");
        assert_eq!(r.header("referer"), Some("r"));
        assert_eq!(r.header("cookie"), None);
        let resp = WireResponse {
            status: 200,
            headers: vec![
                ("Set-Cookie".into(), "a=1".into()),
                ("set-cookie".into(), "b=2".into()),
            ],
            payload: Payload::Text(String::new()),
        };
        assert_eq!(
            resp.headers_named("SET-COOKIE").collect::<Vec<_>>(),
            ["a=1", "b=2"]
        );
        assert_eq!(WireResponse::ok(Payload::Bytes(vec![])).status, 200);
    }
}
