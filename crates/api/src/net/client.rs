//! API 客户端：签名、Cookie、全局并发上限、按错误码区分的重试（ADR-003 §2 的表；有意差异 D1）。
//!
//! | 情况 | 处理 |
//! |---|---|
//! | 连接层错误（超时、连接失败、DNS、代理隧道） | 只对幂等请求（GET）重试，最多 2 次，间隔 1 s、2 s |
//! | HTTP 412、业务码 `-412` | **不重试**，发出 [`RiskSignal::Blocked`]，由 app 暂停自动加载（P2 清单 Q5） |
//! | `-352` | 带 `v_voucher` 时报 `RISK_CAPTCHA_REQUIRED`；否则刷新风控参数（含 wbi 密钥）后重试 1 次，仍失败按 412 处理 |
//! | `-403` 且请求用了 wbi 签名 | 强制刷新 wbi 密钥后重试 1 次（R5 §8.1 第 2 项） |
//! | `-509` / `-799` | 退避 10 s 后重试 1 次，并发出 [`RiskSignal::Throttled`]，由 app 降低该会话的请求速率 |
//! | `-500` / `-504`、HTTP 5xx | 幂等请求按指数退避重试，最多 2 次（2 s、4 s） |

use std::sync::{Arc, RwLock};
use std::time::Duration;

use bili23_domain::{CoreError, ErrorCode};
use serde_json::Value;
use tokio::sync::Semaphore;

use super::cookie::CookieStore;
use super::error::{CodeAction, ProxyMode, api_code, api_error, classify_code, has_voucher};
use super::request::ApiRequest;
use super::transport::{BoxFuture, Payload, Transport, WireRequest, WireResponse};
use crate::endpoints::{self, Signing};
use crate::wbi::{self, Param};

/// 默认的全局并发上限（P2 清单 Q6）。
pub const DEFAULT_MAX_CONCURRENCY: usize = 4;

/// wbi 签名密钥。
#[derive(Clone, PartialEq, Eq)]
pub struct WbiKeys {
    /// `img_key`
    pub img: String,
    /// `sub_key`
    pub sub: String,
}

impl std::fmt::Debug for WbiKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WbiKeys(..)")
    }
}

/// 风控信号，由 app 转成会话状态与通知。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiskSignal {
    /// 请求被拦截（412 类）：暂停自动加载，提示用户稍后再试
    Blocked {
        /// 端点编号
        endpoint: &'static str,
        /// 错误码
        code: ErrorCode,
    },
    /// 请求过于频繁：降低请求速率
    Throttled {
        /// 端点编号
        endpoint: &'static str,
    },
}

/// 客户端需要的外部能力：wbi 密钥、风控参数刷新、风控信号的接收方。由 `crate::risk` 实现。
pub trait Hooks: Send + Sync {
    /// 取 wbi 密钥；`force` 为真时绕过缓存重新获取。
    fn wbi_keys<'a>(
        &'a self,
        api: &'a ApiClient,
        force: bool,
    ) -> BoxFuture<'a, Result<WbiKeys, CoreError>>;
    /// 刷新风控参数（`-352` 时调用）。
    fn refresh_risk<'a>(&'a self, api: &'a ApiClient) -> BoxFuture<'a, Result<(), CoreError>>;
    /// 收到风控信号。
    fn on_signal(&self, signal: &RiskSignal);
}

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// 一次 `send` 中各类重试已用掉的次数。
#[derive(Default)]
struct RetryState {
    conn: u32,
    server: u32,
    refreshed: bool,
    throttled: bool,
    force_keys: bool,
}

/// 一次响应之后的去向。
enum Next {
    Retry,
    Fail(CoreError),
    Accept,
}

fn system_clock() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// API 客户端。可以廉价克隆（内部都是 `Arc`）。
#[derive(Clone)]
pub struct ApiClient {
    transport: Arc<dyn Transport>,
    cookies: Arc<CookieStore>,
    limiter: Arc<Semaphore>,
    hooks: Arc<RwLock<Option<Arc<dyn Hooks>>>>,
    proxy_mode: ProxyMode,
    clock: Clock,
    slow: Arc<SlowMode>,
}

/// 降速窗口（`-509` / `-799` 之后由 app 开启，P4 清单 Q3）：窗口内请求串行，相邻请求的开始时间间隔不少于
/// [`SLOW_INTERVAL`]。只作用于本客户端（解析与取流），不影响 CDN 下载。
#[derive(Default)]
struct SlowMode {
    /// 窗口结束的时刻
    until: std::sync::Mutex<Option<tokio::time::Instant>>,
    /// 窗口内串行用的锁，内容是上一个请求开始的时刻
    serial: tokio::sync::Mutex<Option<tokio::time::Instant>>,
}

/// 降速窗口内相邻请求的最小间隔。
pub const SLOW_INTERVAL: Duration = Duration::from_secs(1);

impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("proxy_mode", &self.proxy_mode)
            .finish_non_exhaustive()
    }
}

/// 一次成功请求的结果。
#[derive(Debug, Clone, PartialEq)]
pub struct ApiResponse {
    /// 内容
    pub payload: Payload,
    /// 响应头
    pub headers: Vec<(String, String)>,
}

impl ApiResponse {
    /// JSON 内容。
    ///
    /// # Errors
    ///
    /// 内容不是 JSON 时返回 `PARSE_SCHEMA_CHANGED`。
    pub fn into_json(self) -> Result<Value, CoreError> {
        match self.payload {
            Payload::Json(v) => Ok(v),
            _ => Err(CoreError::new(
                ErrorCode::ParseSchemaChanged,
                "expected json payload",
            )),
        }
    }
}

impl ApiClient {
    /// 新建。`cookies` 与 app 共享，以便持久化。
    pub fn new(
        transport: Arc<dyn Transport>,
        cookies: Arc<CookieStore>,
        proxy_mode: ProxyMode,
    ) -> Self {
        Self {
            transport,
            cookies,
            limiter: Arc::new(Semaphore::new(DEFAULT_MAX_CONCURRENCY)),
            hooks: Arc::new(RwLock::new(None)),
            proxy_mode,
            clock: Arc::new(system_clock),
            slow: Arc::new(SlowMode::default()),
        }
    }

    /// 开启（或顺延）降速窗口：从现在起 `window` 内请求串行、间隔不少于 [`SLOW_INTERVAL`]（P4 清单 Q3）。
    pub fn slow_down(&self, window: Duration) {
        let until = tokio::time::Instant::now() + window;
        let mut g = self
            .slow
            .until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if g.is_none_or(|u| u < until) {
            *g = Some(until);
        }
    }

    /// 是否处于降速窗口内。
    pub fn slowed(&self) -> bool {
        self.slow
            .until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|u| tokio::time::Instant::now() < u)
    }

    /// 修改全局并发上限。
    #[must_use]
    pub fn with_max_concurrency(mut self, n: usize) -> Self {
        self.limiter = Arc::new(Semaphore::new(n.max(1)));
        self
    }

    /// 替换时钟（秒级 Unix 时间，测试用）。
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// 安装外部能力。
    pub fn set_hooks(&self, hooks: Arc<dyn Hooks>) {
        *self
            .hooks
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(hooks);
    }

    fn hooks(&self) -> Option<Arc<dyn Hooks>> {
        self.hooks
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 共享的 Cookie 存储。
    pub fn cookies(&self) -> &Arc<CookieStore> {
        &self.cookies
    }

    /// 当前时间（秒）。
    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    fn signal(&self, s: &RiskSignal) {
        tracing::info!(signal = ?s, "risk signal");
        if let Some(h) = self.hooks() {
            h.on_signal(s);
        }
    }

    async fn prepare(&self, req: &ApiRequest, force_keys: bool) -> Result<WireRequest, CoreError> {
        let query = if req.endpoint.signing == Signing::Wbi {
            let hooks = self.hooks().ok_or_else(|| {
                CoreError::new(
                    ErrorCode::NetSigningKeysUnavailable,
                    "no wbi key source installed",
                )
            })?;
            let keys = hooks.wbi_keys(self, force_keys).await?;
            wbi::signed_params(&req.params, self.now(), &keys.img, &keys.sub)
        } else {
            let mut seen: Vec<(String, String)> = Vec::with_capacity(req.params.len());
            for (k, v) in &req.params {
                let v = match v {
                    Param::Text(s) => s.clone(),
                    Param::Int(n) => n.to_string(),
                };
                // 同名键以最后一个为准（与 Python dict 一致）
                if let Some(slot) = seen.iter_mut().find(|(sk, _)| sk == k) {
                    slot.1 = v;
                } else {
                    seen.push((k.clone(), v));
                }
            }
            seen
        };
        let mut headers = vec![(
            "Referer".to_owned(),
            req.referer
                .clone()
                .unwrap_or_else(|| endpoints::REFERER.to_owned()),
        )];
        let host = url::Url::parse(&req.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned));
        if req.with_cookies
            && host
                .as_deref()
                .is_some_and(|h| endpoints::COOKIE_DOMAIN.matches(h))
            && let Some(c) = self.cookies.header_value()
        {
            headers.push(("Cookie".to_owned(), c));
        }
        Ok(WireRequest {
            endpoint: req.endpoint.id,
            method: req.endpoint.method,
            url: req.url.clone(),
            query,
            headers,
            body: req.body.clone(),
            response: req.endpoint.response,
        })
    }

    /// 发出请求，按 ADR-003 的策略重试。
    ///
    /// # Errors
    ///
    /// 见模块文档的表；所有错误都带 `context.endpoint`。
    pub async fn send(&self, req: &ApiRequest) -> Result<ApiResponse, CoreError> {
        let mut st = RetryState::default();
        loop {
            let wire = self.prepare(req, st.force_keys).await?;
            let result = {
                let _permit = self
                    .limiter
                    .acquire()
                    .await
                    .map_err(|_| CoreError::new(ErrorCode::Internal, "limiter closed"))?;
                // 降速窗口内：串行，并与上一个请求的开始时间至少间隔 SLOW_INTERVAL
                let _serial = if self.slowed() {
                    let mut g = self.slow.serial.lock().await;
                    if let Some(last) = *g {
                        tokio::time::sleep_until(last + SLOW_INTERVAL).await;
                    }
                    *g = Some(tokio::time::Instant::now());
                    Some(g)
                } else {
                    None
                };
                self.transport.execute(&wire).await
            };
            let resp: WireResponse = match result {
                Ok(r) => r,
                Err(te) => {
                    if te.retryable() && req.idempotent() && st.conn < 2 {
                        st.conn += 1;
                        tokio::time::sleep(Duration::from_secs(u64::from(st.conn))).await;
                        continue;
                    }
                    let err = te.into_core(req.endpoint.id, self.proxy_mode);
                    tracing::info!(endpoint = req.endpoint.id, code = %err.code, dev_message = %err.dev_message, "api request failed");
                    return Err(err);
                }
            };
            for sc in resp.headers_named("set-cookie") {
                self.cookies.absorb_set_cookie(sc);
            }
            let next = match &resp.payload {
                _ if !(200..300).contains(&resp.status) => {
                    self.status_step(req, resp.status, &mut st).await
                }
                Payload::Json(v) if req.check_code => self.code_step(req, v, &mut st).await,
                _ => Next::Accept,
            };
            match next {
                Next::Retry => {}
                Next::Fail(e) => {
                    tracing::info!(endpoint = req.endpoint.id, status = resp.status, code = %e.code, dev_message = %e.dev_message, "api request failed");
                    return Err(e);
                }
                Next::Accept => {
                    tracing::debug!(
                        endpoint = req.endpoint.id,
                        status = resp.status,
                        "api request ok"
                    );
                    return Ok(ApiResponse {
                        payload: resp.payload,
                        headers: resp.headers,
                    });
                }
            }
        }
    }

    /// 非 2xx 的处理。
    async fn status_step(&self, req: &ApiRequest, status: u16, st: &mut RetryState) -> Next {
        let id = req.endpoint.id;
        if status == 412 {
            self.signal(&RiskSignal::Blocked {
                endpoint: id,
                code: ErrorCode::Risk412,
            });
            return Next::Fail(
                CoreError::new(ErrorCode::Risk412, "http 412")
                    .with("endpoint", id)
                    .with("http_status", 412),
            );
        }
        if status >= 500 && req.idempotent() && st.server < 2 {
            st.server += 1;
            tokio::time::sleep(Duration::from_secs(1 << st.server)).await;
            return Next::Retry;
        }
        Next::Fail(
            CoreError::new(ErrorCode::NetHttpStatus, format!("http {status}"))
                .with("endpoint", id)
                .with("http_status", status)
                .retryable(status >= 500),
        )
    }

    /// 业务码的处理（模块文档中的表）。
    async fn code_step(&self, req: &ApiRequest, v: &Value, st: &mut RetryState) -> Next {
        let id = req.endpoint.id;
        let (code, msg) = api_code(v);
        let block = |c: ErrorCode| {
            self.signal(&RiskSignal::Blocked {
                endpoint: id,
                code: c,
            });
            Next::Fail(api_error(c, id, code, &msg))
        };
        match classify_code(code) {
            CodeAction::Ok => Next::Accept,
            CodeAction::Block(c) => block(c),
            CodeAction::RefreshRisk => {
                if has_voucher(v) {
                    return block(ErrorCode::RiskCaptchaRequired);
                }
                if !st.refreshed
                    && let Some(h) = self.hooks()
                {
                    st.refreshed = true;
                    st.force_keys = true;
                    return match h.refresh_risk(self).await {
                        Ok(()) => Next::Retry,
                        Err(e) => Next::Fail(e),
                    };
                }
                match block(ErrorCode::Risk352) {
                    Next::Fail(e) => Next::Fail(e.with("after_refresh", st.refreshed)),
                    other => other,
                }
            }
            CodeAction::Throttle => {
                self.signal(&RiskSignal::Throttled { endpoint: id });
                if st.throttled {
                    return Next::Fail(api_error(ErrorCode::Risk509, id, code, &msg));
                }
                st.throttled = true;
                tokio::time::sleep(Duration::from_secs(10)).await;
                Next::Retry
            }
            CodeAction::ServerError => {
                if req.idempotent() && st.server < 2 {
                    st.server += 1;
                    tokio::time::sleep(Duration::from_secs(1 << st.server)).await;
                    return Next::Retry;
                }
                Next::Fail(api_error(ErrorCode::NetApiCode, id, code, &msg).retryable(true))
            }
            CodeAction::Fail(c) => {
                if code == -403 && req.endpoint.signing == Signing::Wbi && !st.force_keys {
                    st.force_keys = true;
                    return Next::Retry;
                }
                Next::Fail(api_error(c, id, code, &msg))
            }
        }
    }

    /// 发出请求并取 JSON。
    ///
    /// # Errors
    ///
    /// 同 [`ApiClient::send`]；内容不是 JSON 时返回 `PARSE_SCHEMA_CHANGED`。
    pub async fn json(&self, req: &ApiRequest) -> Result<Value, CoreError> {
        self.send(req).await?.into_json()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::net::error::{TransportError, TransportErrorKind};
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 按顺序返回预设结果的假传输层，并记录收到的请求。
    #[derive(Default)]
    pub(crate) struct Scripted {
        pub replies: Mutex<Vec<Result<WireResponse, TransportError>>>,
        pub seen: Mutex<Vec<WireRequest>>,
    }

    impl Scripted {
        pub fn new(replies: Vec<Result<WireResponse, TransportError>>) -> Arc<Self> {
            let mut r = replies;
            r.reverse();
            Arc::new(Self {
                replies: Mutex::new(r),
                seen: Mutex::new(Vec::new()),
            })
        }
        pub fn count(&self) -> usize {
            self.seen.lock().unwrap().len()
        }
    }

    impl Transport for Scripted {
        fn execute<'a>(
            &'a self,
            req: &'a WireRequest,
        ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
            self.seen.lock().unwrap().push(req.clone());
            let next = self
                .replies
                .lock()
                .unwrap()
                .pop()
                .expect("no scripted reply left");
            Box::pin(async move { next })
        }
    }

    #[derive(Default)]
    pub(crate) struct FakeHooks {
        pub refreshes: AtomicUsize,
        pub forced: AtomicUsize,
        pub signals: Mutex<Vec<RiskSignal>>,
    }

    impl Hooks for FakeHooks {
        fn wbi_keys<'a>(
            &'a self,
            _: &'a ApiClient,
            force: bool,
        ) -> BoxFuture<'a, Result<WbiKeys, CoreError>> {
            if force {
                self.forced.fetch_add(1, Ordering::SeqCst);
            }
            Box::pin(async {
                Ok(WbiKeys {
                    img: "a".repeat(32),
                    sub: "b".repeat(32),
                })
            })
        }
        fn refresh_risk<'a>(&'a self, _: &'a ApiClient) -> BoxFuture<'a, Result<(), CoreError>> {
            self.refreshes.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }
        fn on_signal(&self, s: &RiskSignal) {
            self.signals.lock().unwrap().push(s.clone());
        }
    }

    #[allow(clippy::unnecessary_wraps)]
    fn json_ok(v: Value) -> Result<WireResponse, TransportError> {
        Ok(WireResponse::ok(Payload::Json(v)))
    }

    fn client(t: Arc<Scripted>) -> (ApiClient, Arc<FakeHooks>) {
        let c = ApiClient::new(t, Arc::new(CookieStore::new()), ProxyMode::Disabled)
            .with_clock(|| 1_700_000_000);
        let h = Arc::new(FakeHooks::default());
        c.set_hooks(h.clone());
        (c, h)
    }

    fn view() -> ApiRequest {
        ApiRequest::new(&endpoints::VIEW).param("bvid", "BV1")
    }

    fn nav() -> ApiRequest {
        ApiRequest::new(&endpoints::NAV)
    }

    #[tokio::test(start_paused = true)]
    async fn success_signs_and_sends_cookies() {
        let t = Scripted::new(vec![json_ok(json!({"code": 0, "data": {"x": 1}}))]);
        let (c, _) = client(t.clone());
        let v = c.json(&view()).await.unwrap();
        assert_eq!(v["data"]["x"], 1);
        let seen = t.seen.lock().unwrap();
        let q: Vec<&str> = seen[0].query.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(q, ["bvid", "wts", "w_rid"]);
        assert_eq!(seen[0].query[1].1, "1700000000");
        assert!(
            seen[0]
                .header("Cookie")
                .unwrap()
                .contains("CURRENT_FNVAL=4048")
        );
        assert_eq!(seen[0].header("Referer"), Some(endpoints::REFERER));
    }

    #[tokio::test(start_paused = true)]
    async fn no_cookie_outside_bilibili_and_duplicate_params() {
        let t = Scripted::new(vec![Ok(WireResponse::ok(Payload::Redirect(
            "https://www.bilibili.com/video/BV1".into(),
        )))]);
        let (c, _) = client(t.clone());
        let req = ApiRequest::with_url(&endpoints::SHORT_LINK, "https://b23.tv/x?a=1&a=2").unwrap();
        let r = c.send(&req).await.unwrap();
        assert!(matches!(r.payload, Payload::Redirect(_)));
        assert!(r.into_json().is_err());
        let seen = t.seen.lock().unwrap();
        assert!(seen[0].header("Cookie").is_none());
        assert_eq!(seen[0].query, vec![("a".to_owned(), "2".to_owned())]);
    }

    #[tokio::test(start_paused = true)]
    async fn http_412_is_not_retried() {
        let t = Scripted::new(vec![Ok(WireResponse {
            status: 412,
            headers: vec![],
            payload: Payload::Text("x".into()),
        })]);
        let (c, h) = client(t.clone());
        let e = c.json(&nav()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::Risk412);
        assert_eq!(t.count(), 1);
        assert_eq!(
            h.signals.lock().unwrap()[0],
            RiskSignal::Blocked {
                endpoint: "L01",
                code: ErrorCode::Risk412
            }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn code_412_is_not_retried() {
        let t = Scripted::new(vec![json_ok(
            json!({"code": -412, "message": "请求被拦截"}),
        )]);
        let (c, h) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::Risk412);
        assert_eq!(e.context["api_code"], -412);
        assert_eq!(t.count(), 1);
        assert_eq!(h.signals.lock().unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn code_352_refreshes_once_then_blocks() {
        let t = Scripted::new(vec![
            json_ok(json!({"code": -352})),
            json_ok(json!({"code": 0})),
        ]);
        let (c, h) = client(t.clone());
        assert!(c.json(&view()).await.is_ok());
        assert_eq!(h.refreshes.load(Ordering::SeqCst), 1);
        assert_eq!(h.forced.load(Ordering::SeqCst), 1);

        let t = Scripted::new(vec![
            json_ok(json!({"code": -352})),
            json_ok(json!({"code": -352})),
        ]);
        let (c, h) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::Risk352);
        assert_eq!(e.context["after_refresh"], true);
        assert_eq!(t.count(), 2);
        assert!(matches!(
            h.signals.lock().unwrap()[0],
            RiskSignal::Blocked {
                code: ErrorCode::Risk352,
                ..
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn code_352_with_voucher_is_captcha() {
        let t = Scripted::new(vec![json_ok(
            json!({"code": -352, "data": {"v_voucher": "v"}}),
        )]);
        let (c, h) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::RiskCaptchaRequired);
        assert_eq!(h.refreshes.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn code_352_without_hooks() {
        let t = Scripted::new(vec![json_ok(json!({"code": -352}))]);
        let c = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled);
        let e = c.json(&nav()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::Risk352);
        assert_eq!(e.context["after_refresh"], false);
        // 没有 hooks 时，wbi 请求无法签名
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NetSigningKeysUnavailable);
    }

    #[tokio::test(start_paused = true)]
    async fn code_509_backs_off_once() {
        let t = Scripted::new(vec![
            json_ok(json!({"code": -509})),
            json_ok(json!({"code": 0})),
        ]);
        let (c, h) = client(t.clone());
        let start = tokio::time::Instant::now();
        assert!(c.json(&view()).await.is_ok());
        assert!(start.elapsed() >= Duration::from_secs(10));
        assert_eq!(
            h.signals.lock().unwrap()[0],
            RiskSignal::Throttled { endpoint: "P01" }
        );

        let t = Scripted::new(vec![
            json_ok(json!({"code": -509})),
            json_ok(json!({"code": -509})),
        ]);
        let (c, _) = client(t.clone());
        assert_eq!(c.json(&view()).await.unwrap_err().code, ErrorCode::Risk509);
        assert_eq!(t.count(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn server_errors_retry_twice() {
        let t = Scripted::new(vec![
            json_ok(json!({"code": -500})),
            json_ok(json!({"code": -504})),
            json_ok(json!({"code": -500, "message": "服务器错误"})),
        ]);
        let (c, _) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NetApiCode);
        assert!(e.retryable);
        assert_eq!(t.count(), 3);

        let t = Scripted::new(vec![
            Ok(WireResponse {
                status: 503,
                headers: vec![],
                payload: Payload::Text(String::new()),
            }),
            json_ok(json!({"code": 0})),
        ]);
        let (c, _) = client(t.clone());
        assert!(c.json(&view()).await.is_ok());

        let t = Scripted::new(vec![Ok(WireResponse {
            status: 404,
            headers: vec![],
            payload: Payload::Text(String::new()),
        })]);
        let (c, _) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NetHttpStatus);
        assert_eq!(e.context["http_status"], 404);
        assert!(!e.retryable);
    }

    #[tokio::test(start_paused = true)]
    async fn post_is_not_retried() {
        let t = Scripted::new(vec![json_ok(json!({"code": -500}))]);
        let (c, _) = client(t.clone());
        let req = ApiRequest::new(&endpoints::GEN_WEB_TICKET);
        assert_eq!(c.json(&req).await.unwrap_err().code, ErrorCode::NetApiCode);
        assert_eq!(t.count(), 1);

        let t = Scripted::new(vec![Err(TransportError::new(
            TransportErrorKind::Timeout,
            false,
            "t",
        ))]);
        let (c, _) = client(t.clone());
        assert_eq!(c.json(&req).await.unwrap_err().code, ErrorCode::NetTimeout);
        assert_eq!(t.count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn connection_errors_retry_for_get() {
        let te = |k| Err(TransportError::new(k, true, "x"));
        let t = Scripted::new(vec![
            te(TransportErrorKind::ProxyTunnel),
            te(TransportErrorKind::Timeout),
            json_ok(json!({"code": 0})),
        ]);
        let (c, _) = client(t.clone());
        assert!(c.json(&nav()).await.is_ok());
        assert_eq!(t.count(), 3);

        let t = Scripted::new(vec![te(TransportErrorKind::ProxyConnect)]);
        let (c, _) = client(t.clone());
        let e = c.json(&nav()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NetProxyConnect);
        assert_eq!(e.context["via_proxy"], true);
        assert_eq!(t.count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn wbi_403_forces_key_refresh_once() {
        let t = Scripted::new(vec![
            json_ok(json!({"code": -403})),
            json_ok(json!({"code": -403})),
        ]);
        let (c, h) = client(t.clone());
        let e = c.json(&view()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::AuthPermission);
        assert_eq!(t.count(), 2);
        assert_eq!(h.forced.load(Ordering::SeqCst), 1);

        // 非 wbi 请求不重试
        let t = Scripted::new(vec![json_ok(json!({"code": -404}))]);
        let (c, _) = client(t.clone());
        assert_eq!(
            c.json(&nav()).await.unwrap_err().code,
            ErrorCode::ResNotFound
        );
        assert_eq!(t.count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn set_cookie_is_absorbed_and_code_check_optional() {
        let t = Scripted::new(vec![Ok(WireResponse {
            status: 200,
            headers: vec![(
                "Set-Cookie".into(),
                "SESSDATA=s; Domain=.bilibili.com".into(),
            )],
            payload: Payload::Json(json!({"code": 86101})),
        })]);
        let (c, _) = client(t.clone());
        let v = c.json(&nav().no_code_check()).await.unwrap();
        assert_eq!(v["code"], 86101);
        assert_eq!(c.cookies().get("SESSDATA").as_deref(), Some("s"));
        assert!(format!("{c:?}").contains("Disabled"));
        assert_eq!(
            format!(
                "{:?}",
                WbiKeys {
                    img: "x".into(),
                    sub: "y".into()
                }
            ),
            "WbiKeys(..)"
        );
        assert!(c.now() > 0);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrency_limit() {
        struct Slow(AtomicUsize, AtomicUsize);
        impl Transport for Slow {
            fn execute<'a>(
                &'a self,
                _: &'a WireRequest,
            ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
                Box::pin(async move {
                    let now = self.0.fetch_add(1, Ordering::SeqCst) + 1;
                    self.1.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    self.0.fetch_sub(1, Ordering::SeqCst);
                    Ok(WireResponse::ok(Payload::Json(json!({"code": 0}))))
                })
            }
        }
        let t = Arc::new(Slow(AtomicUsize::new(0), AtomicUsize::new(0)));
        let c = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled)
            .with_max_concurrency(2);
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let c = c.clone();
            set.spawn(async move { c.json(&ApiRequest::new(&endpoints::NAV)).await });
        }
        while let Some(r) = set.join_next().await {
            assert!(r.unwrap().is_ok());
        }
        assert_eq!(t.1.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn slow_mode_serializes_and_spaces_requests() {
        struct Rec(std::sync::Mutex<Vec<tokio::time::Instant>>);
        impl Transport for Rec {
            fn execute<'a>(
                &'a self,
                _: &'a WireRequest,
            ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
                Box::pin(async move {
                    self.0.lock().unwrap().push(tokio::time::Instant::now());
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    Ok(WireResponse::ok(Payload::Json(json!({"code": 0}))))
                })
            }
        }
        let t = Arc::new(Rec(std::sync::Mutex::new(Vec::new())));
        let c = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled)
            .with_max_concurrency(4);
        assert!(!c.slowed());
        c.slow_down(Duration::from_secs(60));
        c.slow_down(Duration::from_secs(5)); // 不会缩短窗口
        assert!(c.slowed());
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..4 {
            let c = c.clone();
            set.spawn(async move { c.json(&ApiRequest::new(&endpoints::NAV)).await });
        }
        while let Some(r) = set.join_next().await {
            assert!(r.unwrap().is_ok());
        }
        let starts = t.0.lock().unwrap().clone();
        assert_eq!(starts.len(), 4);
        for w in starts.windows(2) {
            assert!(w[1] - w[0] >= SLOW_INTERVAL, "{:?}", w[1] - w[0]);
        }
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(!c.slowed());
    }
}
