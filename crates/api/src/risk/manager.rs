//! 风控参数的管理：启动顺序、有效期、wbi 密钥的获取与刷新（P2 清单第 3 项、Q11）。
//!
//! 实现 [`Hooks`]，安装到 [`ApiClient`] 上：
//! - wbi 密钥只放内存，不落盘；超过 6 小时，或者请求返回 `-352` / `-403` 时重新获取；
//!   强制刷新有 30 秒节流，同一时间只发一个请求（2.x `parse/parser/base.py:43-118`）；
//!   nav 拿不到时用 GenWebTicket 响应中附带的密钥兜底。
//! - 启动顺序：spi（buvid 在有效期内则跳过）→ GenWebTicket（在有效期内则跳过）→ ExClimbWuzhi。
//!   **只在拿到 buvid3 之后才调用 ExClimbWuzhi**：2.x 首次启动时会先在 buvid3 到手前调一次（R5 第 6 组"启动顺序"，
//!   那一次很可能无效），3.x 不再这样做（有意差异 D10）。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bili23_domain::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{exclimbwuzhi, fingerprint, ids, ticket};
use crate::endpoints;
use crate::net::{ApiClient, ApiRequest, BoxFuture, Hooks, RiskSignal, WbiKeys};

/// wbi 密钥的最长使用时间（秒）。
pub const WBI_KEY_MAX_AGE_SECS: i64 = 6 * 3600;
/// 强制刷新 wbi 密钥的最小间隔（秒）。
pub const WBI_FORCE_THROTTLE_SECS: i64 = 30;

/// 需要持久化的设备状态（由 app 写入数据目录，P2 清单 Q1）。不含登录凭据。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceState {
    /// 非凭据类 Cookie（buvid3/4、`_uuid`、`b_lsid`、`b_nut`、`buvid_fp`、`bili_ticket` 等）
    pub cookies: BTreeMap<String, String>,
    /// buvid 的到期时间（秒）
    pub buvid_expires: i64,
}

/// 一次启动流程的结果（各步骤互不阻塞，失败只记录）。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct BootstrapReport {
    /// spi 是否请求并成功（`None` 表示在有效期内跳过）
    pub spi: Option<Result<(), ErrorCode>>,
    /// GenWebTicket（同上）
    pub ticket: Option<Result<(), ErrorCode>>,
    /// ExClimbWuzhi（`None` 表示没有 buvid3，未调用）
    pub exclimbwuzhi: Option<Result<(), ErrorCode>>,
}

type NextDay = Arc<dyn Fn(i64) -> i64 + Send + Sync>;
type Sink = Arc<dyn Fn(&RiskSignal) + Send + Sync>;

#[derive(Default)]
struct Keys {
    current: Option<WbiKeys>,
    fetched_at: i64,
    last_forced: Option<i64>,
    from_ticket: Option<WbiKeys>,
}

/// 风控参数管理器。
pub struct RiskManager {
    user_agent: String,
    buvid_expires: Mutex<i64>,
    keys: Mutex<Keys>,
    fetch_lock: tokio::sync::Mutex<()>,
    /// 正在刷新时，刷新流程自己的请求再遇到 `-352` 不再递归刷新
    refreshing: AtomicBool,
    next_day: NextDay,
    sink: Mutex<Option<Sink>>,
}

impl std::fmt::Debug for RiskManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RiskManager").finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 下一个 UTC 零点（默认的"次日"，app 会换成本地时区的版本，与 2.x 的 `get_timestamp_next_day` 一致）。
pub fn next_utc_midnight(now: i64) -> i64 {
    (now.div_euclid(86_400) + 1) * 86_400
}

/// 从 nav 响应中取 wbi 密钥：`wbi_img.img_url` / `sub_url` 的文件名（去掉扩展名，2.x `auth/base.py:12-40`）。
pub fn keys_from_nav(v: &Value) -> Option<WbiKeys> {
    let img = v.get("data")?.get("wbi_img")?;
    let stem = |k: &str| -> Option<String> {
        let url = img.get(k)?.as_str()?;
        let name = url.rsplit('/').next()?;
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        (!stem.is_empty()).then(|| stem.to_owned())
    };
    Some(WbiKeys {
        img: stem("img_url")?,
        sub: stem("sub_url")?,
    })
}

impl RiskManager {
    /// 新建。`user_agent` 必须与 HTTP 客户端使用的一致（`buvid_fp` 由它计算）。
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
            buvid_expires: Mutex::new(0),
            keys: Mutex::new(Keys::default()),
            fetch_lock: tokio::sync::Mutex::new(()),
            refreshing: AtomicBool::new(false),
            next_day: Arc::new(next_utc_midnight),
            sink: Mutex::new(None),
        }
    }

    /// 替换"次日零点"的计算（app 传入本地时区的版本）。
    #[must_use]
    pub fn with_next_day(mut self, f: impl Fn(i64) -> i64 + Send + Sync + 'static) -> Self {
        self.next_day = Arc::new(f);
        self
    }

    /// 设置风控信号的接收方。
    pub fn set_sink(&self, sink: impl Fn(&RiskSignal) + Send + Sync + 'static) {
        *lock(&self.sink) = Some(Arc::new(sink));
    }

    /// 导出设备状态。
    pub fn snapshot(&self, api: &ApiClient) -> DeviceState {
        DeviceState {
            cookies: api.cookies().device_snapshot(),
            buvid_expires: *lock(&self.buvid_expires),
        }
    }

    /// 导入设备状态。
    pub fn restore(&self, api: &ApiClient, state: &DeviceState) {
        api.cookies().restore_device(&state.cookies);
        *lock(&self.buvid_expires) = state.buvid_expires;
    }

    /// 记下任意一次 nav 响应中的 wbi 密钥（2.x：每一处拿到 nav 响应的地方都顺手回写一次）。
    pub fn absorb_nav(&self, api: &ApiClient, v: &Value) {
        if let Some(k) = keys_from_nav(v) {
            let mut keys = lock(&self.keys);
            keys.current = Some(k);
            keys.fetched_at = api.now();
        }
    }

    /// 启动流程。`force` 为真时不看有效期（`-352` 后刷新时使用）。
    pub async fn bootstrap(&self, api: &ApiClient, force: bool) -> BootstrapReport {
        let now = api.now();
        let mut report = BootstrapReport::default();
        let cookies = api.cookies();
        if force || now >= *lock(&self.buvid_expires) || cookies.get("buvid3").is_none() {
            let r = api.json(&ApiRequest::new(&endpoints::FINGER_SPI)).await;
            report.spi = Some(match r {
                Ok(v) => match (v["data"]["b_3"].as_str(), v["data"]["b_4"].as_str()) {
                    (Some(b3), Some(b4)) => {
                        cookies.set("buvid3", b3);
                        cookies.set("buvid4", b4);
                        *lock(&self.buvid_expires) = (self.next_day)(now);
                        let mut rng = rand::rng();
                        cookies.set("_uuid", &ids::uuid(now, &mut rng));
                        cookies.set("b_lsid", &ids::b_lsid(now, &mut rng));
                        cookies.set("b_nut", &ids::b_nut(now));
                        if let Ok(fp) =
                            fingerprint::buvid_fp(&self.user_agent, fingerprint::BUVID_FP_SEED)
                        {
                            cookies.set("buvid_fp", &fp);
                        }
                        Ok(())
                    }
                    _ => Err(ErrorCode::ParseSchemaChanged),
                },
                Err(e) => Err(e.code),
            });
        }
        let ticket_expires = cookies
            .get("bili_ticket_expires")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if force || now >= ticket_expires || cookies.get("bili_ticket").is_none() {
            let csrf = cookies.get("bili_jct").unwrap_or_default();
            let r = api.json(&ticket::request(now, &csrf)).await;
            report.ticket = Some(match r {
                Ok(v) => {
                    if let Some(k) = ticket::wbi_keys(&v) {
                        lock(&self.keys).from_ticket = Some(WbiKeys { img: k.0, sub: k.1 });
                    }
                    match ticket::parse(&v, now) {
                        Some((t, exp)) => {
                            cookies.set("bili_ticket", &t);
                            cookies.set("bili_ticket_expires", &exp.to_string());
                            Ok(())
                        }
                        None => Err(ErrorCode::ParseSchemaChanged),
                    }
                }
                Err(e) => Err(e.code),
            });
        }
        if cookies.get("buvid3").is_some() {
            let uuid = cookies.get("_uuid").unwrap_or_default();
            let body = exclimbwuzhi::payload(now * 1000, &self.user_agent, &uuid);
            let req = ApiRequest::new(&endpoints::EX_CLIMB_WUZHI)
                .raw_body("application/json", body.into_bytes());
            report.exclimbwuzhi = Some(api.json(&req).await.map(|_| ()).map_err(|e| e.code));
        }
        report
    }

    async fn fetch_keys(&self, api: &ApiClient, force: bool) -> Result<WbiKeys, CoreError> {
        let fresh = |k: &Keys, now: i64| {
            k.current
                .clone()
                .filter(|_| now - k.fetched_at < WBI_KEY_MAX_AGE_SECS)
        };
        if !force && let Some(k) = fresh(&lock(&self.keys), api.now()) {
            return Ok(k);
        }
        let _guard = self.fetch_lock.lock().await;
        let now = api.now();
        {
            let mut keys = lock(&self.keys);
            if force {
                // 节流：30 秒内只强制刷新一次；有可用的密钥时直接用它
                if keys
                    .last_forced
                    .is_some_and(|t| now - t < WBI_FORCE_THROTTLE_SECS)
                    && let Some(k) = keys.current.clone()
                {
                    return Ok(k);
                }
                keys.last_forced = Some(now);
            } else if let Some(k) = fresh(&keys, now) {
                // 等锁期间别的请求已经取到
                return Ok(k);
            }
        }
        let nav = api
            .json(&ApiRequest::new(&endpoints::NAV).no_code_check())
            .await;
        let mut keys = lock(&self.keys);
        if let Ok(v) = &nav
            && let Some(k) = keys_from_nav(v)
        {
            keys.current = Some(k.clone());
            keys.fetched_at = now;
            return Ok(k);
        }
        if let Some(k) = keys.from_ticket.clone().or_else(|| keys.current.clone()) {
            return Ok(k);
        }
        let mut e = CoreError::new(ErrorCode::NetSigningKeysUnavailable, "wbi keys unavailable");
        if let Err(cause) = nav {
            e = e.with("cause", cause.code.as_str());
        }
        Err(e)
    }
}

impl Hooks for RiskManager {
    fn wbi_keys<'a>(
        &'a self,
        api: &'a ApiClient,
        force: bool,
    ) -> BoxFuture<'a, Result<WbiKeys, CoreError>> {
        Box::pin(self.fetch_keys(api, force))
    }

    fn refresh_risk<'a>(&'a self, api: &'a ApiClient) -> BoxFuture<'a, Result<(), CoreError>> {
        Box::pin(async move {
            if self.refreshing.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            self.bootstrap(api, true).await;
            self.refreshing.store(false, Ordering::SeqCst);
            Ok(())
        })
    }

    fn on_signal(&self, signal: &RiskSignal) {
        let sink = lock(&self.sink).clone();
        if let Some(s) = sink {
            s(signal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::client::tests::Scripted;
    use crate::net::{
        CookieStore, Payload, ProxyMode, TransportError, TransportErrorKind, WireResponse,
    };
    use serde_json::json;
    use std::sync::atomic::AtomicI64;

    type Reply = Result<WireResponse, TransportError>;

    #[allow(clippy::unnecessary_wraps)]
    fn ok(v: Value) -> Reply {
        Ok(WireResponse::ok(Payload::Json(v)))
    }

    fn nav_keys(img: &str, sub: &str) -> Value {
        json!({"code": -101, "data": {"isLogin": false, "wbi_img": {
            "img_url": format!("https://i0.hdslb.com/bfs/wbi/{img}.png"),
            "sub_url": format!("https://i0.hdslb.com/bfs/wbi/{sub}.png")}}})
    }

    fn setup(t: Arc<Scripted>, now: &Arc<AtomicI64>) -> (ApiClient, Arc<RiskManager>) {
        let n = now.clone();
        let api = ApiClient::new(t, Arc::new(CookieStore::new()), ProxyMode::Disabled)
            .with_clock(move || n.load(Ordering::SeqCst));
        let mgr = Arc::new(RiskManager::new("Mozilla/5.0 test").with_next_day(|t| t + 1000));
        api.set_hooks(mgr.clone());
        (api, mgr)
    }

    fn spi() -> Reply {
        ok(json!({"code": 0, "data": {"b_3": "B3", "b_4": "B4"}}))
    }

    fn ticket_ok() -> Reply {
        ok(
            json!({"code": 0, "data": {"ticket": "T", "created_at": 100, "ttl": 50,
            "nav": {"img": "c".repeat(32), "sub": "d".repeat(32)}}}),
        )
    }

    #[tokio::test]
    async fn bootstrap_fresh_then_cached() {
        let t = Scripted::new(vec![spi(), ticket_ok(), ok(json!({"code": 0}))]);
        let now = Arc::new(AtomicI64::new(100));
        let (api, mgr) = setup(t.clone(), &now);
        let r = mgr.bootstrap(&api, false).await;
        assert_eq!(r.spi, Some(Ok(())));
        assert_eq!(r.ticket, Some(Ok(())));
        assert_eq!(r.exclimbwuzhi, Some(Ok(())));
        let c = api.cookies();
        assert_eq!(c.get("buvid3").as_deref(), Some("B3"));
        assert_eq!(c.get("bili_ticket_expires").as_deref(), Some("150"));
        assert!(c.get("_uuid").unwrap().ends_with("infoc"));
        assert!(
            c.get("buvid_fp").is_some() && c.get("b_lsid").is_some() && c.get("b_nut").is_some()
        );
        {
            let seen = t.seen.lock().unwrap();
            assert_eq!(
                seen.iter().map(|r| r.endpoint).collect::<Vec<_>>(),
                ["R01", "R02", "R03"]
            );
            assert!(matches!(&seen[2].body,
                Some(crate::net::Body::Raw { content_type, .. }) if content_type == "application/json"));
            let csrf = seen[1]
                .query
                .iter()
                .find(|(k, _)| k == "csrf")
                .map(|(_, v)| v.as_str());
            assert_eq!(csrf, Some(""));
        }
        let snap = mgr.snapshot(&api);
        assert_eq!(snap.buvid_expires, 1100);

        // 有效期内：只调用 ExClimbWuzhi
        let t2 = Scripted::new(vec![ok(json!({"code": 0}))]);
        let (api2, mgr2) = setup(t2.clone(), &now);
        mgr2.restore(&api2, &snap);
        let r = mgr2.bootstrap(&api2, false).await;
        assert_eq!((r.spi, r.ticket), (None, None));
        assert_eq!(t2.count(), 1);
    }

    #[tokio::test]
    async fn spi_failure_skips_exclimbwuzhi() {
        let now = Arc::new(AtomicI64::new(1));
        let t = Scripted::new(vec![
            ok(json!({"code": -412})),
            ok(json!({"code": 0, "data": {}})),
        ]);
        let (api, mgr) = setup(t, &now);
        let r = mgr.bootstrap(&api, false).await;
        assert_eq!(r.spi, Some(Err(ErrorCode::Risk412)));
        assert_eq!(r.ticket, Some(Err(ErrorCode::ParseSchemaChanged)));
        assert_eq!(r.exclimbwuzhi, None);

        let t = Scripted::new(vec![
            ok(json!({"code": 0, "data": {}})),
            ok(json!({"code": -500})),
        ]);
        let (api, mgr) = setup(t, &now);
        let r = mgr.bootstrap(&api, false).await;
        assert_eq!(r.spi, Some(Err(ErrorCode::ParseSchemaChanged)));
        assert_eq!(r.ticket, Some(Err(ErrorCode::NetApiCode)));
    }

    #[tokio::test]
    async fn wbi_keys_cache_age_and_throttle() {
        let t = Scripted::new(vec![
            ok(nav_keys(&"a".repeat(32), &"b".repeat(32))),
            ok(nav_keys(&"e".repeat(32), &"f".repeat(32))),
            ok(nav_keys(&"g".repeat(32), &"h".repeat(32))),
        ]);
        let now = Arc::new(AtomicI64::new(1_000));
        let (api, mgr) = setup(t.clone(), &now);
        let k = mgr.wbi_keys(&api, false).await.unwrap();
        assert_eq!(k.img, "a".repeat(32));
        // 缓存命中
        assert_eq!(mgr.wbi_keys(&api, false).await.unwrap(), k);
        assert_eq!(t.count(), 1);
        // 超过 6 小时重新获取
        now.fetch_add(WBI_KEY_MAX_AGE_SECS, Ordering::SeqCst);
        assert_eq!(mgr.wbi_keys(&api, false).await.unwrap().img, "e".repeat(32));
        // 强制刷新：第一次请求，30 秒内第二次直接用现有的
        assert_eq!(mgr.wbi_keys(&api, true).await.unwrap().img, "g".repeat(32));
        assert_eq!(mgr.wbi_keys(&api, true).await.unwrap().img, "g".repeat(32));
        assert_eq!(t.count(), 3);
    }

    #[tokio::test]
    async fn wbi_keys_single_flight() {
        let t = Scripted::new(vec![ok(nav_keys(&"a".repeat(32), &"b".repeat(32)))]);
        let (api, mgr) = setup(t.clone(), &Arc::new(AtomicI64::new(5)));
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..10 {
            let (api, mgr) = (api.clone(), mgr.clone());
            set.spawn(async move { mgr.wbi_keys(&api, false).await });
        }
        while let Some(r) = set.join_next().await {
            assert!(r.unwrap().is_ok());
        }
        assert_eq!(t.count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn wbi_keys_fallbacks() {
        let now = Arc::new(AtomicI64::new(5));
        // nav 拿不到时用 ticket 附带的密钥
        let t = Scripted::new(vec![
            spi(),
            ticket_ok(),
            ok(json!({"code": 0})),
            ok(json!({"code": 0, "data": {}})),
        ]);
        let (api, mgr) = setup(t, &now);
        mgr.bootstrap(&api, false).await;
        assert_eq!(mgr.wbi_keys(&api, false).await.unwrap().img, "c".repeat(32));

        // 都没有
        let fail = || Err(TransportError::new(TransportErrorKind::Connect, false, "x"));
        let t = Scripted::new(vec![fail(), fail(), fail()]);
        let (api, mgr) = setup(t, &now);
        let e = mgr.wbi_keys(&api, false).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NetSigningKeysUnavailable);
        assert_eq!(e.context["cause"], "NET_CONNECT");
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_on_352_and_signals() {
        // P01 返回 -352 → 刷新（spi、ticket、ExClimbWuzhi）→ 强制取密钥 → 重试成功
        let t = Scripted::new(vec![
            ok(nav_keys(&"a".repeat(32), &"b".repeat(32))),
            ok(json!({"code": -352})),
            spi(),
            ticket_ok(),
            ok(json!({"code": 0})),
            ok(nav_keys(&"e".repeat(32), &"f".repeat(32))),
            ok(json!({"code": 0, "data": {"bvid": "BV1"}})),
        ]);
        let now = Arc::new(AtomicI64::new(5));
        let (api, mgr) = setup(t.clone(), &now);
        let v = api
            .json(&ApiRequest::new(&endpoints::VIEW).param("bvid", "BV1"))
            .await
            .unwrap();
        assert_eq!(v["data"]["bvid"], "BV1");
        assert_eq!(t.count(), 7);

        // 412 信号转给 sink
        let signals = Arc::new(Mutex::new(Vec::new()));
        let t = Scripted::new(vec![ok(json!({"code": -412}))]);
        let (api, mgr2) = setup(t, &now);
        let s = signals.clone();
        mgr2.set_sink(move |sig| s.lock().unwrap().push(sig.clone()));
        assert!(api.json(&ApiRequest::new(&endpoints::NAV)).await.is_err());
        assert_eq!(signals.lock().unwrap().len(), 1);

        // 正在刷新时不递归
        mgr.refreshing.store(true, Ordering::SeqCst);
        assert!(mgr.refresh_risk(&api).await.is_ok());
        assert!(format!("{mgr:?}").contains("RiskManager"));
    }

    #[test]
    fn nav_parsing_and_midnight() {
        let k = keys_from_nav(&nav_keys("aa", "bb")).unwrap();
        assert_eq!((k.img.as_str(), k.sub.as_str()), ("aa", "bb"));
        assert!(keys_from_nav(&json!({"data": {}})).is_none());
        let v =
            json!({"data": {"wbi_img": {"img_url": "https://x/noext", "sub_url": "https://x/"}}});
        assert!(keys_from_nav(&v).is_none());
        assert_eq!(next_utc_midnight(1), 86_400);
        assert_eq!(next_utc_midnight(86_400), 172_800);
        let (api, mgr) = setup(Scripted::new(vec![]), &Arc::new(AtomicI64::new(7)));
        mgr.absorb_nav(&api, &nav_keys("x", "y"));
        mgr.absorb_nav(&api, &json!({}));
        assert_eq!(lock(&mgr.keys).current.as_ref().unwrap().img, "x");
        assert_eq!(RiskManager::new("u").snapshot(&api).buvid_expires, 0);
    }
}
