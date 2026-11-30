//! 网络层（ADR-003 §2；P2 清单第 1 项）。
//!
//! 分层：[`request::ApiRequest`]（只能从接口目录构造）→ [`client::ApiClient`]（签名、Cookie、并发上限、
//! 按错误码区分的重试）→ [`transport::Transport`]（真实网络 [`http::HttpTransport`]，或回放、测试用的假传输）。

pub mod client;
pub mod cookie;
pub mod error;
pub mod http;
pub mod proxy;
pub mod request;
pub mod stream;
pub mod transport;

pub use client::{ApiClient, ApiResponse, Hooks, RiskSignal, WbiKeys};
pub use cookie::{CookieStore, Credentials};
pub use error::{ProxyMode, TransportError, TransportErrorKind};
pub use http::{HttpConfig, HttpTransport, Purpose};
pub use proxy::{ProxyConfig, SystemProxy};
pub use request::{ApiRequest, Body, Method, ResponseKind};
pub use stream::{Bytes, StreamClient, StreamMethod, StreamRequest, StreamResponse};
pub use transport::{BoxFuture, Payload, Transport, WireRequest, WireResponse};
