//! 网络错误的归类（P2 清单第 3 节"`NET_*` 的细分"；对应 2.x `util/network/error.py` 的 `NetworkErrorKind`）。
//!
//! 规则（沿用 2.x 的判断）：经代理发出的请求在连接层失败时，一律先归到代理上（`NET_PROXY_*`）。
//! 所有 `NET_*` 的 `context` 都带 `via_proxy` 与 `proxy_mode`，前端据此决定是否给出"打开代理设置"。

use bili23_domain::{CoreError, ErrorCode};
use serde_json::Value;

/// 代理模式（ADR-003 §2）。只用于错误的 `context`，不含地址与凭据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProxyMode {
    /// 禁用
    Disabled,
    /// 跟随系统
    #[default]
    System,
    /// 手动 HTTP 代理
    Manual,
}

impl ProxyMode {
    /// 稳定的字符串形式。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::System => "system",
            Self::Manual => "manual",
        }
    }
}

/// 传输层失败的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportErrorKind {
    /// 连接、读或整体超时
    Timeout,
    /// 直连时连接失败
    Connect,
    /// 域名解析失败
    Dns,
    /// 直连时 TLS 失败
    Tls,
    /// 连不上代理本身
    ProxyConnect,
    /// 代理要求认证（407）
    ProxyAuth,
    /// CONNECT 失败，或隧道建立后 TLS 握手失败、被掐断（#509）
    ProxyTunnel,
    /// 跳转目标不在允许的域名内
    RedirectBlocked,
    /// 响应无法解码（例如应为 JSON 却不是）
    Decode,
    /// 其他（请求构造失败等）
    Other,
}

/// 传输层错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?} (via_proxy={via_proxy}): {message}")]
pub struct TransportError {
    /// 种类
    pub kind: TransportErrorKind,
    /// 请求是否经过代理
    pub via_proxy: bool,
    /// 英文诊断信息（不含 Cookie、带签名的 URL）
    pub message: String,
}

impl TransportError {
    /// 新建。
    pub fn new(kind: TransportErrorKind, via_proxy: bool, message: impl Into<String>) -> Self {
        Self {
            kind,
            via_proxy,
            message: message.into(),
        }
    }

    /// 对应的错误码。
    pub const fn code(&self) -> ErrorCode {
        match self.kind {
            TransportErrorKind::Timeout => ErrorCode::NetTimeout,
            TransportErrorKind::Connect => ErrorCode::NetConnect,
            TransportErrorKind::Dns => ErrorCode::NetDns,
            TransportErrorKind::Tls => ErrorCode::NetTls,
            TransportErrorKind::ProxyConnect => ErrorCode::NetProxyConnect,
            TransportErrorKind::ProxyAuth => ErrorCode::NetProxyAuth,
            TransportErrorKind::ProxyTunnel => ErrorCode::NetProxyTunnel,
            TransportErrorKind::RedirectBlocked => ErrorCode::NetRedirectBlocked,
            TransportErrorKind::Decode => ErrorCode::ParseSchemaChanged,
            TransportErrorKind::Other => ErrorCode::Internal,
        }
    }

    /// 是否属于可以重试的连接层错误（ADR-003：只对连接错误重试，并且只对幂等请求重试）。
    pub const fn retryable(&self) -> bool {
        matches!(
            self.kind,
            TransportErrorKind::Timeout
                | TransportErrorKind::Connect
                | TransportErrorKind::ProxyTunnel
                | TransportErrorKind::Dns
        )
    }

    /// 转换为对外的错误。
    pub fn into_core(self, endpoint: &str, mode: ProxyMode) -> CoreError {
        let retryable = self.retryable();
        CoreError::new(self.code(), self.message)
            .with("endpoint", endpoint)
            .with("via_proxy", self.via_proxy)
            .with("proxy_mode", mode.as_str())
            .retryable(retryable)
    }
}

/// 业务码的处理方式（ADR-003 §2 的表；有意差异 D1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeAction {
    /// 成功
    Ok,
    /// 412 类：不重试，暂停会话并提示用户（ADR-003）
    Block(ErrorCode),
    /// `-352`：先刷新风控参数，再重试 1 次
    RefreshRisk,
    /// `-509`：退避 ≥ 10 秒后重试 1 次，并降速
    Throttle,
    /// `-500` / `-504`：按指数退避重试，最多 2 次
    ServerError,
    /// 其他失败：直接报给调用方
    Fail(ErrorCode),
}

/// 按业务码决定处理方式。未列出的码归为 `NET_API_CODE`，由 parser 视上下文再细化。
pub const fn classify_code(code: i64) -> CodeAction {
    match code {
        0 => CodeAction::Ok,
        -412 => CodeAction::Block(ErrorCode::Risk412),
        -352 => CodeAction::RefreshRisk,
        -509 | -799 => CodeAction::Throttle,
        -500 | -504 => CodeAction::ServerError,
        -101 => CodeAction::Fail(ErrorCode::AuthRequired),
        -111 => CodeAction::Fail(ErrorCode::AuthExpired),
        -403 => CodeAction::Fail(ErrorCode::AuthPermission),
        -404 | 62002 | 62004 | 62012 => CodeAction::Fail(ErrorCode::ResNotFound),
        -10403 => CodeAction::Fail(ErrorCode::ResRegionLocked),
        _ => CodeAction::Fail(ErrorCode::NetApiCode),
    }
}

/// 读取 JSON 响应中的业务码与提示（`code`、`message` / `msg`）。没有 `code` 字段时视为 0。
pub fn api_code(v: &Value) -> (i64, String) {
    let code = v.get("code").and_then(Value::as_i64).unwrap_or(0);
    let msg = v
        .get("message")
        .or_else(|| v.get("msg"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    (code, msg)
}

/// 响应中是否带有人机验证挑战（R5 §8.1 第 18 项：`v_voucher`）。
pub fn has_voucher(v: &Value) -> bool {
    v.get("data")
        .and_then(|d| d.get("v_voucher"))
        .is_some_and(|x| !x.is_null())
}

/// 业务码对应的错误。
pub fn api_error(code: ErrorCode, endpoint: &str, api_code: i64, message: &str) -> CoreError {
    CoreError::new(code, format!("api code {api_code}: {message}"))
        .with("endpoint", endpoint)
        .with("api_code", api_code)
        .with("api_message", message)
        .retryable(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn transport_error_mapping() {
        let cases = [
            (TransportErrorKind::Timeout, ErrorCode::NetTimeout, true),
            (TransportErrorKind::Connect, ErrorCode::NetConnect, true),
            (TransportErrorKind::Dns, ErrorCode::NetDns, true),
            (TransportErrorKind::Tls, ErrorCode::NetTls, false),
            (
                TransportErrorKind::ProxyConnect,
                ErrorCode::NetProxyConnect,
                false,
            ),
            (
                TransportErrorKind::ProxyAuth,
                ErrorCode::NetProxyAuth,
                false,
            ),
            (
                TransportErrorKind::ProxyTunnel,
                ErrorCode::NetProxyTunnel,
                true,
            ),
            (
                TransportErrorKind::RedirectBlocked,
                ErrorCode::NetRedirectBlocked,
                false,
            ),
            (
                TransportErrorKind::Decode,
                ErrorCode::ParseSchemaChanged,
                false,
            ),
            (TransportErrorKind::Other, ErrorCode::Internal, false),
        ];
        for (kind, code, retry) in cases {
            let e = TransportError::new(kind, true, "x");
            assert_eq!(e.code(), code);
            assert_eq!(e.retryable(), retry, "{kind:?}");
            let core = e.into_core("P01", ProxyMode::Manual);
            assert_eq!(core.code, code);
            assert_eq!(core.context["via_proxy"], true);
            assert_eq!(core.context["proxy_mode"], "manual");
            assert_eq!(core.context["endpoint"], "P01");
            assert_eq!(core.retryable, retry);
        }
        assert!(
            TransportError::new(TransportErrorKind::Dns, false, "m")
                .to_string()
                .contains("Dns")
        );
        assert_eq!(ProxyMode::Disabled.as_str(), "disabled");
        assert_eq!(ProxyMode::default().as_str(), "system");
    }

    #[test]
    fn code_classification() {
        assert_eq!(classify_code(0), CodeAction::Ok);
        assert_eq!(classify_code(-412), CodeAction::Block(ErrorCode::Risk412));
        assert_eq!(classify_code(-352), CodeAction::RefreshRisk);
        assert_eq!(classify_code(-509), CodeAction::Throttle);
        assert_eq!(classify_code(-799), CodeAction::Throttle);
        assert_eq!(classify_code(-500), CodeAction::ServerError);
        assert_eq!(classify_code(-504), CodeAction::ServerError);
        assert_eq!(
            classify_code(-101),
            CodeAction::Fail(ErrorCode::AuthRequired)
        );
        assert_eq!(
            classify_code(-111),
            CodeAction::Fail(ErrorCode::AuthExpired)
        );
        assert_eq!(
            classify_code(-403),
            CodeAction::Fail(ErrorCode::AuthPermission)
        );
        assert_eq!(
            classify_code(62002),
            CodeAction::Fail(ErrorCode::ResNotFound)
        );
        assert_eq!(
            classify_code(-10403),
            CodeAction::Fail(ErrorCode::ResRegionLocked)
        );
        assert_eq!(
            classify_code(12345),
            CodeAction::Fail(ErrorCode::NetApiCode)
        );
    }

    #[test]
    fn reading_codes() {
        assert_eq!(
            api_code(&json!({"code": -404, "message": "啥都木有"})),
            (-404, "啥都木有".into())
        );
        assert_eq!(api_code(&json!({"code": 1, "msg": "m"})), (1, "m".into()));
        assert_eq!(api_code(&json!({"data": {}})), (0, String::new()));
        assert!(has_voucher(
            &json!({"code": -352, "data": {"v_voucher": "voucher_x"}})
        ));
        assert!(!has_voucher(
            &json!({"code": -352, "data": {"v_voucher": null}})
        ));
        assert!(!has_voucher(&json!({"code": -352})));
        let e = api_error(ErrorCode::NetApiCode, "P01", 7, "m");
        assert_eq!(e.context["api_code"], 7);
        assert!(!e.retryable);
    }
}
