//! 开发用（feature `dev`，发布产物不开启，P2 清单 Q15）：回放传输层、测试身份、单链接解析、代理探测。
//! 供 `bili23 dev …` 与 `cargo xtask smoke --live` 使用。

use std::path::Path;
use std::sync::Arc;

use bili23_api::parse::{Outcome, ParseOptions};
use bili23_api::replay::ReplayTransport;
use bili23_domain::{CoreError, ErrorCode};
use serde_json::{Value, json};

use crate::App;

/// 打开回放目录（例如 `fixtures/api/anon`）。
///
/// # Errors
///
/// 目录不可读或录制文件损坏。
pub fn replay(dir: &Path) -> Result<Arc<ReplayTransport>, CoreError> {
    ReplayTransport::open(dir)
        .map(Arc::new)
        .map_err(|e| CoreError::new(ErrorCode::IoOther, e))
}

/// 读取 golden-export 录入的测试账号 Cookie（`normal` → `test-normal`，`vip` → `test-vip`）。
///
/// # Errors
///
/// 身份名无效，或凭据内容损坏。
pub fn identity_cookie(identity: &str) -> Result<Option<String>, CoreError> {
    let account = match identity {
        "anon" => return Ok(None),
        "normal" => "test-normal",
        "vip" => "test-vip",
        other => {
            return Err(CoreError::new(
                ErrorCode::ArgInvalid,
                format!("unknown identity {other}"),
            ));
        }
    };
    bili23_platform::dev::test_account_cookie(account)
        .map_err(|e| CoreError::new(ErrorCode::CfgInvalid, e))
}

impl App {
    /// 直接写入 Cookie（不校验、不存凭据库），用于测试身份。
    ///
    /// # Errors
    ///
    /// 文本中没有 `SESSDATA`。
    pub fn dev_set_cookies(&self, text: &str) -> Result<(), CoreError> {
        let creds = bili23_api::auth::parse_cookie_import(text)?;
        self.inner.api.cookies().set_credentials(&creds);
        Ok(())
    }

    /// 解析一条链接的第 `page` 页，返回 `{"ok": ParsedSource}`、`{"interactive": …}` 或 `{"error": CoreError}`
    /// （`bili23 dev parse --json` 的输出，由 `cargo xtask diff` 与 2.22 的结果比对）。
    pub async fn dev_parse(&self, url: &str, page: u32) -> Value {
        let opts = ParseOptions {
            page,
            ..ParseOptions::default()
        };
        match bili23_api::parse::parse(&self.inner.api, url, &opts).await {
            Ok(Outcome::Source(src)) => json!({"url": url, "ok": src}),
            Ok(Outcome::Interactive(i)) => {
                json!({"url": url, "interactive": {"aid": i.aid, "bvid": i.bvid, "cid": i.cid, "title": i.title}})
            }
            Ok(Outcome::Redirect(to)) => json!({"url": url, "redirect": to}),
            Err(e) => json!({"url": url, "error": e}),
        }
    }

    /// "跟随系统"模式下访问各接口主机时实际采用的代理（`bili23 dev net-probe`；ADR-003 的三平台实测）。
    pub fn dev_net_probe(&self) -> Value {
        let sys = bili23_api::net::SystemProxy::detect();
        let hosts = [
            bili23_api::endpoints::NAV.url(),
            bili23_api::endpoints::REFERER.to_owned(),
        ];
        let probes: Vec<Value> = hosts
            .iter()
            .map(|h| json!({"url": h, "proxy": sys.proxy_for(h)}))
            .collect();
        json!({"configured_mode": format!("{:?}", self.config().network.proxy.mode), "system": probes})
    }
}
