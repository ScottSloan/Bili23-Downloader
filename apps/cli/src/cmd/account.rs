//! `login` / `logout`（P4 清单 Q6）：扫码、导入 Cookie、状态。短信登录要在 `WebView` 中完成极验，留到 P5。

use std::time::Duration;

use bili23_app::Filter;
use bili23_domain::{AuthStatus, CoreError, ErrorCode, EventKind};
use serde_json::json;

use crate::cli::LoginCmd;
use crate::ctx::Ctx;
use crate::exit;

fn print_status(ctx: &Ctx, s: &AuthStatus) {
    ctx.result(s, |c| {
        if s.logged_in {
            c.out(&format!(
                "已登录：{}（uid {}）{}",
                s.uname.as_deref().unwrap_or(""),
                s.uid.map(|u| u.to_string()).unwrap_or_default(),
                if s.vip { "，大会员" } else { "" }
            ));
        } else {
            c.out("未登录");
        }
    });
}

pub async fn login(ctx: &mut Ctx, c: LoginCmd) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    match c {
        LoginCmd::Status => {
            let s = app.login_status().await?;
            print_status(ctx, &s);
            Ok(exit::OK)
        }
        LoginCmd::Cookie { file } => {
            let text = match file {
                Some(p) if p.as_os_str() != "-" => std::fs::read_to_string(&p).map_err(|e| {
                    CoreError::new(ErrorCode::IoNotFound, e.to_string())
                        .with("path", p.to_string_lossy().into_owned())
                })?,
                _ => ctx.stdin_text(),
            };
            let s = app.login_cookie_import(text.trim()).await?;
            print_status(ctx, &s);
            Ok(if s.logged_in { exit::OK } else { 4 })
        }
        LoginCmd::Qr => {
            if !ctx.interactive() {
                // 非交互时不等待扫码（Plan 9.3、W21-a：4 只用于登录类交互）
                return Err(CoreError::new(
                    ErrorCode::AuthRequired,
                    "qr login needs an interactive terminal",
                ));
            }
            let mut sub = app.subscribe(
                Filter {
                    kinds: vec![EventKind::LoginQrStateChanged],
                    ..Filter::default()
                },
                None,
            );
            let qr = app.login_qr_start().await?;
            match qrcode::QrCode::new(qr.url.as_bytes()) {
                Ok(code) => ctx.note(
                    &code
                        .render::<qrcode::render::unicode::Dense1x2>()
                        .quiet_zone(true)
                        .build(),
                ),
                Err(_) => ctx.note(&qr.url),
            }
            ctx.note("请用哔哩哔哩手机客户端扫描二维码并确认登录（Ctrl-C 取消）。");
            loop {
                let Ok(Some(e)) = tokio::time::timeout(Duration::from_secs(200), sub.recv()).await
                else {
                    app.login_qr_cancel(qr.login_id).await;
                    return Err(CoreError::new(
                        ErrorCode::AuthRequired,
                        "qr login timed out",
                    ));
                };
                if e.payload["login_id"] != json!(qr.login_id) {
                    continue;
                }
                match e.payload["state"].as_str().unwrap_or_default() {
                    "waiting_confirm" => ctx.note("已扫码，请在手机上确认。"),
                    "succeeded" => break,
                    "expired" => {
                        return Err(CoreError::new(ErrorCode::AuthRequired, "qr code expired")
                            .with("state", "expired"));
                    }
                    "failed" | "cancelled" => {
                        return Err(CoreError::new(ErrorCode::AuthRequired, "qr login failed"));
                    }
                    _ => {}
                }
            }
            // 登录完成后 core 会保存凭据并查询一次账号信息；这里再取一次状态
            let mut s = AuthStatus::default();
            for _ in 0..20 {
                s = app.login_status().await.unwrap_or_default();
                if s.logged_in {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            print_status(ctx, &s);
            Ok(exit::OK)
        }
    }
}

pub async fn logout(ctx: &mut Ctx) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    app.logout().await?;
    ctx.result(&json!({"logged_in": false}), |c| c.out("已退出登录"));
    Ok(exit::OK)
}
