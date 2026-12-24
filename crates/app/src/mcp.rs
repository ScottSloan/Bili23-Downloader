//! 界面内 MCP 端点（ADR-010 §3、§6）的令牌、设置与登记。协议与 HTTP 在 `bili23-rpc` 中。
//!
//! - **令牌**是 32 字节随机数的十六进制写法，只存凭据库（条目 [`TOKEN_SECRET`]），不进配置、日志和诊断包；
//! - **登记**：端点打开之后把进程编号与端口写进数据目录的 `mcp.endpoint`（不含令牌）。`bili23 mcp` 只在引擎锁由界面
//!   持有、登记的又是同一个进程时才去连接（[`App::gui_mcp_port`]）；
//! - **证明**：连上之后，端点先用令牌对一次性的随机数算出 [`proof`]，`bili23 mcp` 核对无误才发送令牌。
//!   碰巧占用这个端口的其他程序算不出来，也就拿不到令牌。

use std::path::PathBuf;

use bili23_domain::{CoreError, ErrorCode};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::App;
use crate::config_ops::blocking;
use crate::handoff::GUI_PROGRAM;

/// 令牌在凭据库中的条目名。
pub const TOKEN_SECRET: &str = "mcp";

/// 登记端点的文件名，在数据目录中。
pub const ENDPOINT_FILE: &str = "mcp.endpoint";

/// 配置 `mcp.*` 中与端点有关的部分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointSettings {
    /// 是否开放
    pub enabled: bool,
    /// 端口
    pub port: u16,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// 32 字节随机数的十六进制写法：令牌、证明用的一次性随机数。
pub fn random_hex() -> String {
    hex(&rand::random::<[u8; 32]>())
}

fn mac(token: &str, message: &str) -> Hmac<Sha256> {
    let mut m = Hmac::<Sha256>::new_from_slice(token.as_bytes())
        .unwrap_or_else(|_| unreachable!("HMAC 接受任意长度的密钥"));
    m.update(message.as_bytes());
    m
}

/// 端点对 `nonce` 的证明：知道令牌才算得出来，从它反推不出令牌。
pub fn proof(token: &str, port: u16, nonce: &str) -> String {
    let message = format!("bili23-mcp-endpoint\n{port}\n{nonce}");
    hex(&mac(token, &message).finalize().into_bytes())
}

/// 两个字符串是否相同。用时与从哪里开始不同无关（先各算一次摘要，再定长比较）。
pub fn same_secret(a: &str, b: &str) -> bool {
    let expected = mac(b, "compare").finalize().into_bytes();
    mac(a, "compare").verify_slice(&expected).is_ok()
}

impl App {
    /// 端点的设置，按内存中的配置。
    pub fn mcp_endpoint_settings(&self) -> EndpointSettings {
        let c = self.saved_config();
        EndpointSettings {
            enabled: c.mcp.enabled,
            port: c.mcp.port,
        }
    }

    /// 凭据库中的令牌；还没有生成过时为 `None`。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`）。
    pub async fn mcp_token(&self) -> Result<Option<String>, CoreError> {
        let vault = self.inner.vault.clone();
        blocking(move || vault.raw_get(TOKEN_SECRET)).await
    }

    /// 生成新的令牌并存进凭据库，换掉原来的。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`），原来的令牌不变。
    pub async fn mcp_new_token(&self) -> Result<String, CoreError> {
        let vault = self.inner.vault.clone();
        blocking(move || {
            let token = random_hex();
            vault.raw_set(TOKEN_SECRET, Some(&token))?;
            Ok(token)
        })
        .await
    }

    fn endpoint_file(&self) -> PathBuf {
        self.inner.paths.data.join(ENDPOINT_FILE)
    }

    /// 登记本进程打开的端点。
    ///
    /// # Errors
    ///
    /// 写不了文件（`IO_OTHER`）。
    pub fn register_mcp_endpoint(&self, port: u16) -> Result<(), CoreError> {
        let path = self.endpoint_file();
        std::fs::create_dir_all(&self.inner.paths.data)
            .and_then(|()| std::fs::write(&path, format!("{} {port}", std::process::id())))
            .map_err(|e| {
                CoreError::new(ErrorCode::IoOther, e.to_string())
                    .with("path", path.to_string_lossy().into_owned())
            })?;
        bili23_platform::perm::harden_file(&path);
        Ok(())
    }

    fn registered_endpoint(&self) -> Option<(u32, u16)> {
        let text = std::fs::read_to_string(self.endpoint_file()).ok()?;
        let (pid, port) = text.trim().split_once(' ')?;
        Some((pid.parse().ok()?, port.parse().ok()?))
    }

    /// 撤销本进程的登记。
    pub fn unregister_mcp_endpoint(&self) {
        if self
            .registered_endpoint()
            .is_some_and(|(pid, _)| pid == std::process::id())
        {
            let _ = std::fs::remove_file(self.endpoint_file());
        }
    }

    /// 界面持有引擎锁、并且开放了端点时，端点的端口。登记的进程与锁的持有者不是同一个时（例如界面被强行结束后留下的）
    /// 不算。
    pub fn gui_mcp_port(&self) -> Option<u16> {
        let (holder, program, _) = self.engine_holder()?;
        let (pid, port) = self.registered_endpoint()?;
        (program == GUI_PROGRAM && pid == holder).then_some(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proofs_depend_on_every_part() {
        let (t, n) = (random_hex(), random_hex());
        assert_eq!(t.len(), 64);
        assert_ne!(t, n);
        let p = proof(&t, 23360, &n);
        assert_eq!(p, proof(&t, 23360, &n));
        assert_eq!(p.len(), 64);
        for other in [
            proof(&n, 23360, &n),
            proof(&t, 23361, &n),
            proof(&t, 23360, &t),
        ] {
            assert_ne!(p, other);
        }
        assert!(same_secret(&t, &t.clone()));
        for wrong in ["", &t[1..], &n, &format!("{t}0")] {
            assert!(!same_secret(&t, wrong));
        }
    }
}
