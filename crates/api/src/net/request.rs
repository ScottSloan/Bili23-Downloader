//! 请求描述（与传输方式无关）。

use serde_json::Value;

use crate::endpoints::Endpoint;
use crate::wbi::Param;

/// HTTP 方法。B 站 Web 端接口只用到这两种。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    /// GET
    Get,
    /// POST
    Post,
}

impl Method {
    /// 大写名称（与 2.x `RequestType.name` 相同，回放的请求键使用它）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// 期望的响应形式（对应 2.x 的 `ResponseType`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResponseKind {
    /// JSON
    Json,
    /// 文本（HTML 页面）
    Text,
    /// 原始字节（protobuf、图片）
    Bytes,
    /// 跟随跳转后的最终地址（短链）
    RedirectUrl,
}

impl ResponseKind {
    /// 大写名称（与 2.x `ResponseType.name` 相同）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Text => "TEXT",
            Self::Bytes => "BYTES",
            Self::RedirectUrl => "REDIRECT_URL",
        }
    }
}

/// 请求体。
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// JSON 请求体（`Content-Type: application/json`）
    Json(Value),
    /// 原样发送的请求体（例如 `ExClimbWuzhi` 的 JSON 字符串），带 `Content-Type`
    Raw {
        /// `Content-Type`
        content_type: String,
        /// 内容
        data: Vec<u8>,
    },
}

/// 一次接口请求。只能从 [`Endpoint`] 构造，保证所有请求都经过接口目录（ADR-000）。
#[derive(Debug, Clone)]
pub struct ApiRequest {
    /// 所属端点
    pub endpoint: &'static Endpoint,
    /// 不含 query 的地址
    pub url: String,
    /// 查询参数（按添加顺序；wbi 签名时会重新排序）
    pub params: Vec<(String, Param)>,
    /// 请求体
    pub body: Option<Body>,
    /// 是否检查 JSON 中的业务码 `code`（默认检查）
    pub check_code: bool,
    /// 覆盖默认的 Referer
    pub referer: Option<String>,
    /// 是否携带 Cookie（默认携带；CDN、图床、检查更新等不带）
    pub with_cookies: bool,
}

impl ApiRequest {
    /// 地址固定的端点。
    ///
    /// # Panics
    ///
    /// 端点没有固定地址时 panic（见 [`Endpoint::url`]），属于编程错误。
    pub fn new(endpoint: &'static Endpoint) -> Self {
        Self::build(endpoint, endpoint.url())
    }

    /// 地址由调用方给出的端点（短链、活动页、服务端下发的地址）。地址必须属于该端点。
    ///
    /// # Errors
    ///
    /// 地址无法解析，或者主机、路径与端点登记不符时返回错误文本。
    pub fn with_url(endpoint: &'static Endpoint, url: &str) -> Result<Self, String> {
        let parsed = url::Url::parse(url).map_err(|e| format!("invalid url: {e}"))?;
        if !endpoint.matches_url(&parsed) {
            return Err(format!("url does not belong to endpoint {}", endpoint.id));
        }
        let mut req = Self::build(
            endpoint,
            format!(
                "{}://{}{}",
                parsed.scheme(),
                parsed.host_str().unwrap_or_default(),
                parsed.path()
            ),
        );
        for (k, v) in parsed.query_pairs() {
            req.params
                .push((k.into_owned(), Param::Text(v.into_owned())));
        }
        Ok(req)
    }

    fn build(endpoint: &'static Endpoint, url: String) -> Self {
        Self {
            endpoint,
            url,
            params: Vec::new(),
            body: None,
            check_code: matches!(endpoint.response, ResponseKind::Json),
            referer: None,
            with_cookies: true,
        }
    }

    /// 追加一个查询参数。
    #[must_use]
    pub fn param(mut self, key: &str, value: impl Into<Param>) -> Self {
        self.params.push((key.to_owned(), value.into()));
        self
    }

    /// 设置 JSON 请求体。
    #[must_use]
    pub fn json(mut self, value: Value) -> Self {
        self.body = Some(Body::Json(value));
        self
    }

    /// 设置原样发送的请求体。
    #[must_use]
    pub fn raw_body(mut self, content_type: &str, data: Vec<u8>) -> Self {
        self.body = Some(Body::Raw {
            content_type: content_type.to_owned(),
            data,
        });
        self
    }

    /// 不检查业务码。
    #[must_use]
    pub fn no_code_check(mut self) -> Self {
        self.check_code = false;
        self
    }

    /// 覆盖 Referer。
    #[must_use]
    pub fn referer(mut self, referer: &str) -> Self {
        self.referer = Some(referer.to_owned());
        self
    }

    /// 不携带 Cookie。
    #[must_use]
    pub fn without_cookies(mut self) -> Self {
        self.with_cookies = false;
        self
    }

    /// POST 视为非幂等（不自动重试），GET 视为幂等。
    pub fn idempotent(&self) -> bool {
        self.endpoint.method == Method::Get
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::endpoints;

    #[test]
    fn builders() {
        let r = ApiRequest::new(&endpoints::VIEW)
            .param("bvid", "BV1")
            .param("n", 3);
        assert_eq!(r.url, "https://api.bilibili.com/x/web-interface/wbi/view");
        assert_eq!(r.params.len(), 2);
        assert!(r.check_code && r.with_cookies && r.idempotent());
        let r = r
            .no_code_check()
            .referer("https://x/")
            .without_cookies()
            .json(serde_json::json!({"a": 1}));
        assert!(!r.check_code && !r.with_cookies);
        assert_eq!(r.referer.as_deref(), Some("https://x/"));
        assert!(matches!(r.body, Some(Body::Json(_))));
        let r = ApiRequest::new(&endpoints::EX_CLIMB_WUZHI)
            .raw_body("application/json", b"{}".to_vec());
        assert!(!r.idempotent());
        assert!(matches!(r.body, Some(Body::Raw { .. })));
    }

    #[test]
    fn with_url_checks_endpoint() {
        let r = ApiRequest::with_url(&endpoints::SHORT_LINK, "https://b23.tv/abc?x=1").unwrap();
        assert_eq!(r.url, "https://b23.tv/abc");
        assert_eq!(r.params, vec![("x".to_owned(), Param::Text("1".into()))]);
        assert!(!r.check_code);
        assert!(ApiRequest::with_url(&endpoints::SHORT_LINK, "https://evil.com/abc").is_err());
        assert!(ApiRequest::with_url(&endpoints::SHORT_LINK, "not a url").is_err());
    }

    #[test]
    fn names() {
        assert_eq!(Method::Post.as_str(), "POST");
        assert_eq!(ResponseKind::RedirectUrl.as_str(), "REDIRECT_URL");
        assert_eq!(ResponseKind::Bytes.as_str(), "BYTES");
        assert_eq!(ResponseKind::Text.as_str(), "TEXT");
    }
}
