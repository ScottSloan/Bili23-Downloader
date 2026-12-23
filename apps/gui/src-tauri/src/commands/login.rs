//! `login.*`：扫码、短信（极验在 `WebView` 中完成）、导入 Cookie、退出。扫码的状态经 `login.qr_state_changed` 事件推送。

use bili23_app::{AuthStatus, Captcha, GeetestResult, QrStart, SmsSent};
use bili23_domain::{FolderEntry, FollowKind, FollowPage, LoginId};
use serde::Serialize;
use tauri::State;

use super::CmdResult;
use crate::state::Core;

/// `login.captcha_start` 的结果。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct CaptchaStart {
    pub login_id: LoginId,
    pub captcha: Captcha,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_status(core: State<'_, Core>) -> CmdResult<AuthStatus> {
    core.app()?.login_status().await
}

/// `account.folders`：登录账号自己的收藏夹与订阅。
#[tauri::command(rename_all = "snake_case")]
pub async fn account_folders(core: State<'_, Core>) -> CmdResult<Vec<FolderEntry>> {
    core.app()?.account_folders().await
}

/// `account.follows`：登录账号自己的追番或追剧（按页）。
#[tauri::command(rename_all = "snake_case")]
pub async fn account_follows(
    core: State<'_, Core>,
    kind: FollowKind,
    page: u32,
) -> CmdResult<FollowPage> {
    core.app()?.account_follows(kind, page).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_qr_start(core: State<'_, Core>) -> CmdResult<QrStart> {
    core.app()?.login_qr_start().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_qr_cancel(core: State<'_, Core>, login_id: LoginId) -> CmdResult<()> {
    core.app()?.login_qr_cancel(login_id).await;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_captcha_start(core: State<'_, Core>) -> CmdResult<CaptchaStart> {
    let (login_id, captcha) = core.app()?.login_captcha_start().await?;
    Ok(CaptchaStart { login_id, captcha })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_sms_send(
    core: State<'_, Core>,
    login_id: LoginId,
    cid: u32,
    tel: String,
    geetest: GeetestResult,
) -> CmdResult<SmsSent> {
    core.app()?
        .login_sms_send(login_id, cid, &tel, &geetest)
        .await
}

#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::similar_names)] // `cid`（国家码）与 `code`（验证码）是接口的参数名
pub async fn login_sms_verify(
    core: State<'_, Core>,
    login_id: LoginId,
    cid: u32,
    tel: String,
    code: String,
    sms_ticket: String,
) -> CmdResult<AuthStatus> {
    core.app()?
        .login_sms_verify(login_id, cid, &tel, &code, &sms_ticket)
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn login_cookie_import(core: State<'_, Core>, text: String) -> CmdResult<AuthStatus> {
    core.app()?.login_cookie_import(&text).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn logout(core: State<'_, Core>) -> CmdResult<()> {
    core.app()?.logout().await
}
