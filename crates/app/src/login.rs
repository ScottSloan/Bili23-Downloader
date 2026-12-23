//! 登录与账号（ADR-006 `login.*`；R2 §2.2；P2 清单第 4 项、Q12）。
//!
//! 3.0 只有一个活跃账号（P2 清单 Q2）：凭据存在系统凭据库的 `account:{uid}`，当前 uid 记在 `device.json`。

use bili23_api::auth::{self, Captcha, CredentialVault as _, GeetestResult, NavInfo, QrState};
use bili23_domain::{AuthStatus, FolderEntry, FollowKind, FollowPage, QrStart, SmsSent};
use bili23_domain::{CoreError, ErrorCode, EventKind, LoginId, Scope};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{App, ids, persist};

fn auth_status(n: NavInfo) -> AuthStatus {
    AuthStatus {
        logged_in: n.is_login,
        uid: n.uid,
        uname: n.uname,
        face: n.face,
        vip: n.vip,
    }
}

/// 一次登录尝试。
pub(crate) struct LoginAttempt {
    cancel: CancellationToken,
    captcha: Option<Captcha>,
}

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl App {
    fn login_scope(id: Option<LoginId>) -> Scope {
        Scope {
            login_id: id,
            ..Scope::default()
        }
    }

    fn publish_auth(&self, status: &AuthStatus) {
        self.inner.events.publish(
            Self::login_scope(None),
            EventKind::AuthStateChanged,
            json!({"status": status}),
        );
    }

    /// 登录状态（`login.status`）：请求 nav（顺带更新 wbi 密钥）。
    ///
    /// # Errors
    ///
    /// 网络与风控错误（nav 遇到 412 不重试，ADR-003）。
    pub async fn login_status(&self) -> Result<AuthStatus, CoreError> {
        let (info, raw) = auth::nav(&self.inner.api).await?;
        self.inner.risk.absorb_nav(&self.inner.api, &raw);
        Ok(auth_status(info))
    }

    /// 登录账号自己的收藏夹与订阅的收藏夹、合集（`account.folders`；P11、P12）。只查询本人的 uid（ADR-000 R6）。
    /// 先列自己创建的收藏夹，再列订阅；订阅取不到时只返回收藏夹。
    ///
    /// # Errors
    ///
    /// 未登录（`AUTH_REQUIRED`）；取收藏夹列表时的网络与接口错误。
    pub async fn account_folders(&self) -> Result<Vec<FolderEntry>, CoreError> {
        let uid = self.own_uid()?;
        let api = &self.inner.api;
        let (created, collected) = tokio::join!(
            bili23_api::account::created_folders(api, uid),
            bili23_api::account::collected(api, uid)
        );
        let mut out = created?;
        match collected {
            Ok(c) => out.extend(c),
            Err(e) => tracing::warn!(code = %e.code, "订阅列表取不到：{}", e.dev_message),
        }
        Ok(out)
    }

    /// `account.follows`：登录账号自己的追番或追剧，按页取（`page` 从 1 开始）。
    ///
    /// # Errors
    ///
    /// 未登录（`AUTH_REQUIRED`）、接口错误。
    pub async fn account_follows(
        &self,
        kind: FollowKind,
        page: u32,
    ) -> Result<FollowPage, CoreError> {
        bili23_api::account::follows(&self.inner.api, self.own_uid()?, kind, page).await
    }

    /// 登录账号的 uid。
    fn own_uid(&self) -> Result<u64, CoreError> {
        self.inner
            .api
            .cookies()
            .credentials()
            .and_then(|c| c.dede_user_id.parse().ok())
            .ok_or_else(|| CoreError::new(ErrorCode::AuthRequired, "not logged in"))
    }

    /// 凭据已写进 Cookie 存储之后：存凭据库、记当前账号、取账号信息并发出 `auth.state_changed`。
    async fn finish_login(&self) -> Result<AuthStatus, CoreError> {
        let creds = self.inner.api.cookies().credentials().ok_or_else(|| {
            CoreError::new(ErrorCode::AuthRequired, "login returned no credentials")
        })?;
        self.inner.vault.put(&creds.dede_user_id, &creds).await?;
        persist::save_device(self);
        let status = self.login_status().await.unwrap_or(AuthStatus {
            logged_in: true,
            ..AuthStatus::default()
        });
        self.publish_auth(&status);
        Ok(status)
    }

    /// 开始扫码登录（`login.qr.start`）。之后 core 每秒轮询一次，**只在状态变化时**发出
    /// `login.qr_state_changed`；过期后停止轮询，前端再次调用本方法即可刷新二维码。
    ///
    /// # Errors
    ///
    /// 生成二维码失败（网络、风控）。
    pub async fn login_qr_start(&self) -> Result<QrStart, CoreError> {
        let ticket = auth::qr_generate(&self.inner.api).await?;
        let login_id = ids::login();
        let cancel = self.inner.shutdown.child_token();
        lock(&self.inner.logins).insert(
            login_id,
            LoginAttempt {
                cancel: cancel.clone(),
                captcha: None,
            },
        );
        let app = self.clone();
        let key = ticket.qrcode_key.clone();
        self.spawn(async move {
            let events = app.inner.events.clone();
            let end = auth::qr_poll(&app.inner.api, &key, &cancel, move |state: QrState| {
                events.publish(
                    App::login_scope(Some(login_id)),
                    EventKind::LoginQrStateChanged,
                    json!({"login_id": login_id, "state": state}),
                );
            })
            .await;
            if end == QrState::Succeeded {
                let _ = app.finish_login().await;
            }
            lock(&app.inner.logins).remove(&login_id);
        });
        Ok(QrStart {
            login_id,
            url: ticket.url,
        })
    }

    /// 取消扫码登录（`login.qr.cancel`）。
    pub async fn login_qr_cancel(&self, login_id: LoginId) {
        if let Some(a) = lock(&self.inner.logins).get(&login_id) {
            a.cancel.cancel();
        }
    }

    /// 获取极验参数（`login.captcha.start`，由 core 请求，geetest 由前端渲染）。
    ///
    /// # Errors
    ///
    /// 网络与风控错误。
    pub async fn login_captcha_start(&self) -> Result<(LoginId, Captcha), CoreError> {
        let captcha = auth::captcha(&self.inner.api).await?;
        let id = ids::login();
        lock(&self.inner.logins).insert(
            id,
            LoginAttempt {
                cancel: CancellationToken::new(),
                captcha: Some(captcha.clone()),
            },
        );
        Ok((id, captcha))
    }

    /// 发送短信验证码（`login.sms.send`）。
    ///
    /// # Errors
    ///
    /// 登录尝试不存在（`ARG_INVALID`）；网络、风控、业务错误。
    pub async fn login_sms_send(
        &self,
        login_id: LoginId,
        cid: u32,
        tel: &str,
        geetest: &GeetestResult,
    ) -> Result<SmsSent, CoreError> {
        let captcha = lock(&self.inner.logins)
            .get(&login_id)
            .and_then(|a| a.captcha.clone())
            .ok_or_else(|| CoreError::new(ErrorCode::ArgInvalid, "unknown login attempt"))?;
        let key = auth::sms_send(&self.inner.api, cid, tel, &captcha, geetest).await?;
        Ok(SmsSent {
            sms_ticket: key,
            resend_after_secs: 60,
        })
    }

    /// 短信登录（`login.sms.verify`）。
    ///
    /// # Errors
    ///
    /// 验证码错误等业务错误；写凭据库失败。
    pub async fn login_sms_verify(
        &self,
        login_id: LoginId,
        cid: u32,
        tel: &str,
        code: &str,
        sms_ticket: &str,
    ) -> Result<AuthStatus, CoreError> {
        auth::sms_login(&self.inner.api, cid, tel, code, sms_ticket).await?;
        lock(&self.inner.logins).remove(&login_id);
        self.finish_login().await
    }

    /// 导入 Cookie（`login.cookie.import`）：请求头形式或 Netscape `cookies.txt`，用 nav 校验。
    ///
    /// # Errors
    ///
    /// 文本无效（`ARG_INVALID`）、凭据无效（`AUTH_EXPIRED`）、网络错误。
    pub async fn login_cookie_import(&self, text: &str) -> Result<AuthStatus, CoreError> {
        auth::import_cookies(&self.inner.api, text).await?;
        self.finish_login().await
    }

    /// 退出登录（`login.logout`）：通知服务端后无论结果如何都清空本地凭据，并删除凭据库中的条目。
    ///
    /// # Errors
    ///
    /// 删除凭据库条目失败。服务端调用本身的失败只记录，不影响本地清空。
    pub async fn logout(&self) -> Result<(), CoreError> {
        let uid = self
            .inner
            .api
            .cookies()
            .credentials()
            .map(|c| c.dede_user_id);
        let _ = auth::logout(&self.inner.api).await;
        if let Some(uid) = uid.filter(|u| !u.is_empty()) {
            self.inner.vault.delete(&uid).await?;
        }
        persist::save_device(self);
        self.publish_auth(&AuthStatus::default());
        Ok(())
    }
}
