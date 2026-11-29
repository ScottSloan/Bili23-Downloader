//! 登录与账号（R5 第 5 组；R2 §2.2；ADR-006 `login.*`；P2 清单第 4 项）。
//!
//! 这里只提供与 B 站交互的原语；登录会话的状态、事件、凭据持久化由 `bili23-app` 编排。
//! 凭据经 [`CredentialVault`]（端口，P2 清单 Q1）存进系统凭据库：api 不依赖 `bili23-platform`。
//!
//! 测试只用模拟服务器（P2 清单 Q12）：短信会触发真实短信，登出会作废测试账号的凭据，永远不对测试账号真实调用。

use std::time::Duration;

use bili23_domain::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::endpoints;
use crate::net::cookie::{self, Credentials};
use crate::net::{ApiClient, ApiRequest, BoxFuture};

/// 登录凭据的存取（端口）。由 app 用系统凭据库实现，条目名 `account:{uid}`。
pub trait CredentialVault: Send + Sync {
    /// 读取。
    fn get<'a>(&'a self, uid: &'a str) -> BoxFuture<'a, Result<Option<Credentials>, CoreError>>;
    /// 写入。
    fn put<'a>(
        &'a self,
        uid: &'a str,
        creds: &'a Credentials,
    ) -> BoxFuture<'a, Result<(), CoreError>>;
    /// 删除。
    fn delete<'a>(&'a self, uid: &'a str) -> BoxFuture<'a, Result<(), CoreError>>;
}

/// nav 返回的账号信息（L01；字段只取 3.x 用得到的）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavInfo {
    /// 是否已登录
    pub is_login: bool,
    /// uid
    pub uid: Option<u64>,
    /// 用户名
    pub uname: Option<String>,
    /// 头像地址
    pub face: Option<String>,
    /// 是否为有效的大会员（`vipStatus == 1`）
    pub vip: bool,
}

impl NavInfo {
    /// 从 nav 响应解析。未登录时 nav 返回 `code = -101`，`data.isLogin = false`。
    pub fn from_json(v: &Value) -> Self {
        let d = &v["data"];
        let is_login = d["isLogin"].as_bool().unwrap_or(false);
        Self {
            is_login,
            uid: d["mid"].as_u64().filter(|_| is_login),
            uname: d["uname"].as_str().filter(|_| is_login).map(str::to_owned),
            face: d["face"].as_str().filter(|_| is_login).map(str::to_owned),
            vip: is_login && d["vipStatus"].as_i64() == Some(1),
        }
    }
}

/// 请求 nav（不检查业务码：未登录时是 `-101`，响应里仍有 wbi 密钥）。
///
/// # Errors
///
/// 网络与风控错误（HTTP 412 不重试，ADR-003）。
pub async fn nav(api: &ApiClient) -> Result<(NavInfo, Value), CoreError> {
    let v = api
        .json(&ApiRequest::new(&endpoints::NAV).no_code_check())
        .await?;
    Ok((NavInfo::from_json(&v), v))
}

/// 扫码登录的状态（R2 §2.2 `LoginQrStateChanged`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QrState {
    /// 等待扫码（86101）
    WaitingScan,
    /// 已扫码，等待确认（86090）
    WaitingConfirm,
    /// 登录成功（0）
    Succeeded,
    /// 二维码已失效（86038）
    Expired,
    /// 其他失败
    Failed,
    /// 已取消
    Cancelled,
}

impl QrState {
    /// 是否为终态。
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Expired | Self::Failed | Self::Cancelled
        )
    }

    /// 由轮询接口的 `data.code` 得到状态。
    pub const fn from_code(code: i64) -> Self {
        match code {
            0 => Self::Succeeded,
            86101 => Self::WaitingScan,
            86090 => Self::WaitingConfirm,
            86038 => Self::Expired,
            _ => Self::Failed,
        }
    }
}

/// 生成的二维码。二维码图片由前端用 `url` 渲染。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrTicket {
    /// 二维码内容
    pub url: String,
    /// 轮询用的 key
    pub qrcode_key: String,
}

/// 生成二维码（L02）。
///
/// # Errors
///
/// 网络与风控错误；响应缺字段时返回 `PARSE_SCHEMA_CHANGED`。
pub async fn qr_generate(api: &ApiClient) -> Result<QrTicket, CoreError> {
    let req = ApiRequest::new(&endpoints::QR_GENERATE)
        .param("source", "main-fe-header")
        .param("go_url", endpoints::GO_URL)
        .param("web_location", "333.1007");
    let v = api.json(&req).await?;
    match (v["data"]["url"].as_str(), v["data"]["qrcode_key"].as_str()) {
        (Some(url), Some(key)) => Ok(QrTicket {
            url: url.to_owned(),
            qrcode_key: key.to_owned(),
        }),
        _ => Err(CoreError::new(
            ErrorCode::ParseSchemaChanged,
            "qrcode/generate: missing fields",
        )),
    }
}

/// 轮询一次（L03）。成功时服务端用 `Set-Cookie` 下发凭据，`ApiClient` 会写进 Cookie 存储。
///
/// # Errors
///
/// 网络与风控错误。
pub async fn qr_poll_once(api: &ApiClient, key: &str) -> Result<QrState, CoreError> {
    let v = api
        .json(&ApiRequest::new(&endpoints::QR_POLL).param("qrcode_key", key))
        .await?;
    Ok(QrState::from_code(v["data"]["code"].as_i64().unwrap_or(-1)))
}

/// 每秒轮询一次（沿用 2.x 的频率），**只在状态变化时**调用 `on_change`；到达终态或被取消时返回最终状态。
/// 网络错误不中断轮询（下一秒再试），连续失败 5 次后返回 `Failed`。
pub async fn qr_poll(
    api: &ApiClient,
    key: &str,
    cancel: &CancellationToken,
    mut on_change: impl FnMut(QrState) + Send,
) -> QrState {
    let mut last = None;
    let mut failures = 0u32;
    loop {
        let state = tokio::select! {
            () = cancel.cancelled() => QrState::Cancelled,
            r = qr_poll_once(api, key) => if let Ok(s) = r {
                failures = 0;
                s
            } else {
                failures += 1;
                if failures >= 5 { QrState::Failed } else { last.unwrap_or(QrState::WaitingScan) }
            },
        };
        if last != Some(state) {
            on_change(state);
            last = Some(state);
        }
        if state.is_terminal() {
            return state;
        }
        tokio::select! {
            () = cancel.cancelled() => {
                on_change(QrState::Cancelled);
                return QrState::Cancelled;
            }
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
    }
}

/// 极验参数（L04）。geetest 由前端渲染（ADR-006）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Captcha {
    /// 登录流程的 token
    pub token: String,
    /// geetest 的 gt
    pub gt: String,
    /// geetest 的 challenge
    pub challenge: String,
}

/// 获取极验参数（`login.captcha.start`，由 core 请求）。
///
/// # Errors
///
/// 网络与风控错误；响应缺字段时返回 `PARSE_SCHEMA_CHANGED`。
pub async fn captcha(api: &ApiClient) -> Result<Captcha, CoreError> {
    // `t` 是 2.x 写死的常量（`auth/captcha.py:58`）
    let req = ApiRequest::new(&endpoints::CAPTCHA)
        .param("source", "main-fe-header")
        .param("t", "0.1867987009754133");
    let v = api.json(&req).await?;
    let d = &v["data"];
    match (
        d["token"].as_str(),
        d["geetest"]["gt"].as_str(),
        d["geetest"]["challenge"].as_str(),
    ) {
        (Some(token), Some(gt), Some(challenge)) => Ok(Captcha {
            token: token.to_owned(),
            gt: gt.to_owned(),
            challenge: challenge.to_owned(),
        }),
        _ => Err(CoreError::new(
            ErrorCode::ParseSchemaChanged,
            "captcha: missing fields",
        )),
    }
}

/// geetest 完成后的结果（前端回传）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeetestResult {
    /// validate
    pub validate: String,
    /// seccode
    pub seccode: String,
}

/// 发送短信验证码（L05），返回 `captcha_key`。
///
/// # Errors
///
/// 网络与风控错误、业务错误（例如手机号格式不对）。
pub async fn sms_send(
    api: &ApiClient,
    cid: u32,
    tel: &str,
    captcha: &Captcha,
    geetest: &GeetestResult,
) -> Result<String, CoreError> {
    let req = ApiRequest::new(&endpoints::SMS_SEND)
        .param("cid", i64::from(cid))
        .param("tel", tel)
        .param("source", "main-fe-header")
        .param("token", captcha.token.as_str())
        .param("challenge", captcha.challenge.as_str())
        .param("validate", geetest.validate.as_str())
        .param("seccode", geetest.seccode.as_str());
    let v = api.json(&req).await?;
    v["data"]["captcha_key"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::ParseSchemaChanged,
                "sms/send: missing captcha_key",
            )
        })
}

/// 短信登录（L06）。成功时凭据经 `Set-Cookie` 写进 Cookie 存储。
///
/// # Errors
///
/// 验证码错误等业务错误；登录后取不到凭据时返回 `AUTH_REQUIRED`。
pub async fn sms_login(
    api: &ApiClient,
    cid: u32,
    tel: &str,
    code: &str,
    captcha_key: &str,
) -> Result<Credentials, CoreError> {
    let req = ApiRequest::new(&endpoints::SMS_LOGIN)
        .param("cid", i64::from(cid))
        .param("tel", tel)
        .param("code", code)
        .param("source", "main-fe-header")
        .param("captcha_key", captcha_key)
        .param("go_url", endpoints::GO_URL);
    api.json(&req).await?;
    api.cookies()
        .credentials()
        .ok_or_else(|| CoreError::new(ErrorCode::AuthRequired, "sms login returned no credentials"))
}

/// 解析导入的 Cookie 文本：请求头形式（`a=1; b=2`）或 Netscape `cookies.txt`（P2 清单 Q12）。
///
/// # Errors
///
/// 两种格式都解析不出 `SESSDATA` 时返回 `ARG_INVALID`（`context.reason = "missing_sessdata"`）。
pub fn parse_cookie_import(text: &str) -> Result<Credentials, CoreError> {
    let pairs = if text.contains('\t') {
        cookie::parse_netscape(text)
    } else {
        cookie::parse_header(text)
    };
    Credentials::from_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str()))).ok_or_else(|| {
        CoreError::new(ErrorCode::ArgInvalid, "cookie text has no SESSDATA")
            .with("reason", "missing_sessdata")
    })
}

/// 导入 Cookie 并用 nav 校验（`login.cookie.import`）。校验不通过时恢复原来的凭据。
///
/// # Errors
///
/// 文本无效（`ARG_INVALID`）；凭据无效或已过期（`AUTH_EXPIRED`）；网络与风控错误。
pub async fn import_cookies(
    api: &ApiClient,
    text: &str,
) -> Result<(Credentials, NavInfo), CoreError> {
    let creds = parse_cookie_import(text)?;
    let previous = api.cookies().credentials();
    api.cookies().set_credentials(&creds);
    let restore = || match &previous {
        Some(p) => api.cookies().set_credentials(p),
        None => api.cookies().clear_credentials(),
    };
    match nav(api).await {
        Ok((info, _)) if info.is_login => Ok((creds, info)),
        Ok(_) => {
            restore();
            Err(CoreError::new(
                ErrorCode::AuthExpired,
                "imported cookies are not logged in",
            ))
        }
        Err(e) => {
            restore();
            Err(e)
        }
    }
}

/// 退出登录（L07）：通知服务端后**无论结果如何**都清空本地凭据（与 2.x 一致，`auth/user.py:165-172`）。
///
/// # Errors
///
/// 返回服务端调用本身的错误（网络错误等），供 app 记录日志；此时本地凭据同样已清空。
pub async fn logout(api: &ApiClient) -> Result<(), CoreError> {
    let csrf = api.cookies().get("bili_jct").unwrap_or_default();
    let r = api
        .json(
            &ApiRequest::new(&endpoints::LOGOUT)
                .param("biliCSRF", csrf)
                .no_code_check(),
        )
        .await;
    api.cookies().clear_credentials();
    r.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::client::tests::Scripted;
    use crate::net::{
        CookieStore, Payload, ProxyMode, TransportError, TransportErrorKind, WireResponse,
    };
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    type Reply = Result<WireResponse, TransportError>;

    #[allow(clippy::unnecessary_wraps)]
    fn ok(v: Value) -> Reply {
        Ok(WireResponse::ok(Payload::Json(v)))
    }

    #[allow(clippy::unnecessary_wraps)]
    fn with_cookies(v: Value, cookies: &[&str]) -> Reply {
        Ok(WireResponse {
            status: 200,
            headers: cookies
                .iter()
                .map(|c| ("Set-Cookie".to_owned(), (*c).to_owned()))
                .collect(),
            payload: Payload::Json(v),
        })
    }

    fn api(t: Arc<Scripted>) -> ApiClient {
        ApiClient::new(t, Arc::new(CookieStore::new()), ProxyMode::Disabled)
    }

    const LOGIN_COOKIES: [&str; 4] = [
        "SESSDATA=s1; Domain=.bilibili.com; Path=/; HttpOnly",
        "bili_jct=j1; Domain=.bilibili.com; Path=/",
        "DedeUserID=42; Domain=.bilibili.com; Path=/",
        "DedeUserID__ckMd5=m1; Domain=.bilibili.com; Path=/",
    ];

    fn logged_in_nav() -> Value {
        json!({"code": 0, "data": {"isLogin": true, "mid": 42, "uname": "测试", "face": "https://i0.hdslb.com/f.jpg", "vipStatus": 1,
            "wbi_img": {"img_url": "https://i0.hdslb.com/bfs/wbi/a.png", "sub_url": "https://i0.hdslb.com/bfs/wbi/b.png"}}})
    }

    #[tokio::test(start_paused = true)]
    async fn qr_flow_emits_only_changes() {
        let poll = |c: i64| ok(json!({"code": 0, "data": {"code": c}}));
        let t = Scripted::new(vec![
            ok(
                json!({"code": 0, "data": {"url": "https://passport.bilibili.com/h5-app/passport/login/scan?x", "qrcode_key": "K"}}),
            ),
            poll(86101),
            poll(86101),
            poll(86090),
            poll(86090),
            with_cookies(json!({"code": 0, "data": {"code": 0}}), &LOGIN_COOKIES),
        ]);
        let a = api(t.clone());
        let ticket = qr_generate(&a).await.unwrap();
        assert_eq!(ticket.qrcode_key, "K");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let end = qr_poll(
            &a,
            &ticket.qrcode_key,
            &CancellationToken::new(),
            move |st| s.lock().unwrap().push(st),
        )
        .await;
        assert_eq!(end, QrState::Succeeded);
        assert_eq!(
            *seen.lock().unwrap(),
            [
                QrState::WaitingScan,
                QrState::WaitingConfirm,
                QrState::Succeeded
            ]
        );
        let c = a.cookies().credentials().unwrap();
        assert_eq!(c.dede_user_id, "42");
        assert_eq!(t.count(), 6);
    }

    #[tokio::test(start_paused = true)]
    async fn qr_expired_and_cancelled() {
        let t = Scripted::new(vec![ok(json!({"code": 0, "data": {"code": 86038}}))]);
        let a = api(t.clone());
        let end = qr_poll(&a, "K", &CancellationToken::new(), |_| {}).await;
        assert_eq!(end, QrState::Expired);
        assert_eq!(t.count(), 1);

        let t = Scripted::new(vec![ok(json!({"code": 0, "data": {"code": 86101}}))]);
        let a = api(t.clone());
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let h = tokio::spawn(async move {
            qr_poll(&a, "K", &c2, move |st| s.lock().unwrap().push(st)).await
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        cancel.cancel();
        assert_eq!(h.await.unwrap(), QrState::Cancelled);
        assert_eq!(
            *seen.lock().unwrap(),
            [QrState::WaitingScan, QrState::Cancelled]
        );

        // 已取消的令牌：第一次就返回
        let t = Scripted::new(vec![ok(json!({"code": 0, "data": {"code": 86101}}))]);
        let a = api(t);
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(qr_poll(&a, "K", &cancel, |_| {}).await, QrState::Cancelled);
    }

    #[tokio::test(start_paused = true)]
    async fn qr_network_failures() {
        let fail = || Err(TransportError::new(TransportErrorKind::Tls, false, "x"));
        let t = Scripted::new(vec![fail(), fail(), fail(), fail(), fail()]);
        let a = api(t);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        assert_eq!(
            qr_poll(&a, "K", &CancellationToken::new(), move |st| s
                .lock()
                .unwrap()
                .push(st))
            .await,
            QrState::Failed
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [QrState::WaitingScan, QrState::Failed]
        );
        assert_eq!(QrState::from_code(1), QrState::Failed);

        let t = Scripted::new(vec![ok(json!({"code": 0, "data": {}}))]);
        assert_eq!(
            qr_generate(&api(t)).await.unwrap_err().code,
            ErrorCode::ParseSchemaChanged
        );
    }

    #[tokio::test(start_paused = true)]
    async fn sms_flow() {
        let t = Scripted::new(vec![
            ok(
                json!({"code": 0, "data": {"token": "tk", "geetest": {"gt": "g", "challenge": "c"}}}),
            ),
            ok(json!({"code": 0, "data": {"captcha_key": "ck"}})),
            with_cookies(json!({"code": 0, "data": {}}), &LOGIN_COOKIES),
        ]);
        let a = api(t.clone());
        let cap = captcha(&a).await.unwrap();
        assert_eq!(cap.challenge, "c");
        let gt = GeetestResult {
            validate: "v".into(),
            seccode: "s".into(),
        };
        let key = sms_send(&a, 86, "13800000000", &cap, &gt).await.unwrap();
        assert_eq!(key, "ck");
        let creds = sms_login(&a, 86, "13800000000", "123456", &key)
            .await
            .unwrap();
        assert_eq!(creds.sessdata, "s1");
        let validate = t.seen.lock().unwrap()[1]
            .query
            .iter()
            .find(|(k, _)| k == "validate")
            .map(|(_, v)| v.clone());
        assert_eq!(validate.as_deref(), Some("v"));

        // 验证码错误（业务码）、缺字段
        let t = Scripted::new(vec![
            ok(json!({"code": 1006, "message": "验证码错误"})),
            ok(json!({"code": 0, "data": {}})),
            ok(json!({"code": 0, "data": {}})),
            ok(json!({"code": 0, "data": {}})),
        ]);
        let a = api(t);
        assert_eq!(
            sms_login(&a, 86, "1", "0", "k").await.unwrap_err().code,
            ErrorCode::NetApiCode
        );
        assert_eq!(
            sms_send(&a, 86, "1", &cap, &gt).await.unwrap_err().code,
            ErrorCode::ParseSchemaChanged
        );
        assert_eq!(
            captcha(&a).await.unwrap_err().code,
            ErrorCode::ParseSchemaChanged
        );
        assert_eq!(
            sms_login(&a, 86, "1", "0", "k").await.unwrap_err().code,
            ErrorCode::AuthRequired
        );
    }

    #[tokio::test(start_paused = true)]
    async fn cookie_import_and_logout() {
        let text = "SESSDATA=s2; bili_jct=j2; DedeUserID=7; DedeUserID__ckMd5=m2";
        let t = Scripted::new(vec![ok(logged_in_nav())]);
        let a = api(t.clone());
        let (creds, info) = import_cookies(&a, text).await.unwrap();
        assert_eq!(creds.bili_jct, "j2");
        assert_eq!(
            (info.uid, info.vip, info.uname.as_deref()),
            (Some(42), true, Some("测试"))
        );
        assert!(
            t.seen.lock().unwrap()[0]
                .header("Cookie")
                .unwrap()
                .contains("SESSDATA=s2")
        );

        // 校验失败：恢复原来的凭据
        let t = Scripted::new(vec![ok(json!({"code": -101, "data": {"isLogin": false}}))]);
        let a2 = api(t);
        a2.cookies().set_credentials(&creds);
        let e = import_cookies(&a2, "SESSDATA=bad").await.unwrap_err();
        assert_eq!(e.code, ErrorCode::AuthExpired);
        assert_eq!(a2.cookies().credentials().unwrap().sessdata, "s2");
        let t = Scripted::new(vec![Err(TransportError::new(
            TransportErrorKind::Tls,
            false,
            "x",
        ))]);
        let a3 = api(t);
        assert_eq!(
            import_cookies(&a3, "SESSDATA=x").await.unwrap_err().code,
            ErrorCode::NetTls
        );
        assert!(a3.cookies().credentials().is_none());
        assert_eq!(
            parse_cookie_import("bili_jct=x").unwrap_err().context["reason"],
            "missing_sessdata"
        );
        let netscape = ".bilibili.com\tTRUE\t/\tTRUE\t0\tSESSDATA\tv1\n";
        assert_eq!(parse_cookie_import(netscape).unwrap().sessdata, "v1");

        // 登出：服务端失败也清空本地凭据
        let t = Scripted::new(vec![Err(TransportError::new(
            TransportErrorKind::Tls,
            false,
            "x",
        ))]);
        let a4 = api(t.clone());
        a4.cookies().set_credentials(&creds);
        assert!(logout(&a4).await.is_err());
        assert!(a4.cookies().credentials().is_none());
        assert_eq!(
            t.seen.lock().unwrap()[0].query,
            vec![("biliCSRF".to_owned(), "j2".to_owned())]
        );
        let t = Scripted::new(vec![ok(json!({"code": 2202, "message": "csrf 请求非法"}))]);
        let a5 = api(t);
        assert!(logout(&a5).await.is_ok());
    }

    #[test]
    fn nav_info() {
        let i = NavInfo::from_json(&json!({"code": -101, "data": {"isLogin": false, "mid": 0}}));
        assert_eq!(i, NavInfo::default());
        assert!(QrState::Cancelled.is_terminal() && !QrState::WaitingConfirm.is_terminal());
    }

    #[tokio::test(start_paused = true)]
    async fn nav_request() {
        let t = Scripted::new(vec![ok(logged_in_nav())]);
        let (info, raw) = nav(&api(t)).await.unwrap();
        assert!(info.is_login);
        assert_eq!(raw["code"], 0);
    }
}
