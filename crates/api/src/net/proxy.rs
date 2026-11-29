//! 代理设置（ADR-003 §2）：禁用 / 跟随系统 / 手动 HTTP 代理。不支持 SOCKS5，也不支持 PAC 脚本。

use bili23_domain::{CoreError, ErrorCode};
use hyper_util::client::proxy::matcher::Matcher;

use super::error::ProxyMode;

/// 代理设置。手动代理的密码由调用方从凭据库取出后传入（不进配置文件，ADR-002）。
#[derive(Clone, Default, PartialEq, Eq)]
pub enum ProxyConfig {
    /// 不使用任何代理（也忽略环境变量）
    Disabled,
    /// 跟随系统：环境变量（`HTTP(S)_PROXY`、`NO_PROXY`）、Windows 注册表、macOS 系统配置
    #[default]
    System,
    /// 手动 HTTP 代理（通过 CONNECT 访问 https）
    Manual {
        /// `http://主机:端口`
        url: String,
        /// 用户名
        username: Option<String>,
        /// 密码
        password: Option<String>,
    },
}

impl std::fmt::Debug for ProxyConfig {
    // 不输出用户名和密码
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disabled => f.write_str("Disabled"),
            Self::System => f.write_str("System"),
            Self::Manual { url, username, .. } => f
                .debug_struct("Manual")
                .field("url", url)
                .field("auth", &username.is_some())
                .finish(),
        }
    }
}

impl ProxyConfig {
    /// 模式。
    pub const fn mode(&self) -> ProxyMode {
        match self {
            Self::Disabled => ProxyMode::Disabled,
            Self::System => ProxyMode::System,
            Self::Manual { .. } => ProxyMode::Manual,
        }
    }

    /// 校验手动代理的地址：只接受 `http://主机:端口`。
    ///
    /// # Errors
    ///
    /// 地址不合法、不是 http 协议、缺少主机或端口时返回 `ARG_INVALID`。
    pub fn validate(&self) -> Result<(), CoreError> {
        let Self::Manual { url, .. } = self else {
            return Ok(());
        };
        let bad = |why: &str| {
            CoreError::new(ErrorCode::ArgInvalid, format!("invalid proxy url: {why}"))
                .with("field", "proxy.url")
        };
        let u = url::Url::parse(url).map_err(|_| bad("unparsable"))?;
        if u.scheme() != "http" {
            return Err(bad("only http:// proxies are supported"));
        }
        if u.host_str().is_none_or(str::is_empty) || u.port().is_none() {
            return Err(bad("host and port are required"));
        }
        if !u.username().is_empty() || u.password().is_some() {
            return Err(bad("credentials must not be embedded in the url"));
        }
        Ok(())
    }
}

/// "跟随系统"模式下的代理规则（与 reqwest 内部用的是同一套实现）。
pub struct SystemProxy {
    matcher: Matcher,
}

impl std::fmt::Debug for SystemProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SystemProxy")
    }
}

impl SystemProxy {
    /// 读取当前的系统代理设置。
    pub fn detect() -> Self {
        Self {
            matcher: Matcher::from_system(),
        }
    }

    /// 从给定的环境变量值构造（测试用，不读系统设置）。
    pub fn from_values(all: Option<&str>, no: Option<&str>) -> Self {
        let mut b = Matcher::builder();
        if let Some(a) = all {
            b = b.all(a.to_owned());
        }
        if let Some(n) = no {
            b = b.no(n.to_owned());
        }
        Self { matcher: b.build() }
    }

    /// 访问该地址时使用的代理（去掉其中的用户名与密码）；直连时返回 `None`。
    pub fn proxy_for(&self, url: &str) -> Option<String> {
        let uri: http::Uri = url.parse().ok()?;
        let hit = self.matcher.intercept(&uri)?;
        let p = hit.uri();
        Some(format!(
            "{}://{}",
            p.scheme_str().unwrap_or("http"),
            p.authority()
                .map_or("", |a| a.as_str().rsplit('@').next().unwrap_or(""))
        ))
    }
}

/// 某个地址的请求是否会经过代理。
pub fn routes_via_proxy(cfg: &ProxyConfig, system: Option<&SystemProxy>, url: &str) -> bool {
    match cfg {
        ProxyConfig::Disabled => false,
        ProxyConfig::Manual { .. } => true,
        ProxyConfig::System => system.is_some_and(|s| s.proxy_for(url).is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_validation() {
        let m = |u: &str| ProxyConfig::Manual {
            url: u.into(),
            username: None,
            password: None,
        };
        assert!(m("http://127.0.0.1:7890").validate().is_ok());
        assert!(m("socks5://127.0.0.1:7890").validate().is_err());
        assert!(m("http://127.0.0.1").validate().is_err());
        assert!(m("http://u:p@127.0.0.1:1").validate().is_err());
        assert!(m("::").validate().is_err());
        assert!(ProxyConfig::System.validate().is_ok());
        assert_eq!(ProxyConfig::default().mode(), ProxyMode::System);
        assert_eq!(ProxyConfig::Disabled.mode(), ProxyMode::Disabled);
        assert_eq!(m("http://h:1").mode(), ProxyMode::Manual);
    }

    #[test]
    fn debug_hides_credentials() {
        let c = ProxyConfig::Manual {
            url: "http://h:1".into(),
            username: Some("user".into()),
            password: Some("secret-pw".into()),
        };
        let s = format!("{c:?}");
        assert!(!s.contains("secret-pw") && !s.contains("user\""), "{s}");
        assert_eq!(format!("{:?}", ProxyConfig::System), "System");
        assert_eq!(format!("{:?}", ProxyConfig::Disabled), "Disabled");
    }

    #[test]
    fn system_rules() {
        let s = SystemProxy::from_values(
            Some("http://u:p@10.0.0.1:8080"),
            Some("localhost,.example.com"),
        );
        assert_eq!(
            s.proxy_for("https://api.bilibili.com/x").as_deref(),
            Some("http://10.0.0.1:8080")
        );
        assert_eq!(s.proxy_for("https://a.example.com/"), None);
        assert_eq!(s.proxy_for("not a uri"), None);
        assert!(routes_via_proxy(
            &ProxyConfig::System,
            Some(&s),
            "https://api.bilibili.com/"
        ));
        assert!(!routes_via_proxy(
            &ProxyConfig::System,
            None,
            "https://api.bilibili.com/"
        ));
        assert!(!routes_via_proxy(
            &ProxyConfig::Disabled,
            Some(&s),
            "https://api.bilibili.com/"
        ));
        let manual = ProxyConfig::Manual {
            url: "http://h:1".into(),
            username: None,
            password: None,
        };
        assert!(routes_via_proxy(&manual, None, "https://x/"));
        let none = SystemProxy::from_values(None, None);
        assert_eq!(none.proxy_for("https://api.bilibili.com/"), None);
        assert_eq!(format!("{none:?}"), "SystemProxy");
        let _ = SystemProxy::detect();
    }
}
