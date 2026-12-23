//! `CredentialVault` 的实现：登录凭据存进系统凭据库（P2 清单 Q1），条目名 `account:{uid}`。

use std::sync::Arc;

use bili23_api::auth::CredentialVault;
use bili23_api::net::{BoxFuture, Credentials};
use bili23_domain::{CoreError, ErrorCode};
use bili23_platform::secret::SecretStore;

/// 基于 `bili23-platform::secret` 的凭据库。
pub struct SecretVault {
    store: Arc<dyn SecretStore>,
}

impl std::fmt::Debug for SecretVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretVault")
    }
}

fn account(uid: &str) -> String {
    format!("account:{uid}")
}

impl SecretVault {
    /// 新建。
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store }
    }

    /// 直接读取一个条目（代理密码等）。
    ///
    /// # Errors
    ///
    /// 凭据库不可用。
    pub fn raw_get(&self, name: &str) -> Result<Option<String>, CoreError> {
        Ok(self.store.get(name)?)
    }

    /// 直接写入一个条目；`None` 或空串表示删除。
    ///
    /// # Errors
    ///
    /// 凭据库不可用。
    pub fn raw_set(&self, name: &str, secret: Option<&str>) -> Result<(), CoreError> {
        match secret {
            Some(s) if !s.is_empty() => Ok(self.store.set(name, s)?),
            _ => Ok(self.store.delete(name)?),
        }
    }

    /// 同步读取登录凭据（启动时使用）。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`）；内容损坏（`CFG_INVALID`）。
    pub fn get_sync(&self, uid: &str) -> Result<Option<Credentials>, CoreError> {
        match self.store.get(&account(uid))? {
            None => Ok(None),
            Some(text) => serde_json::from_str(&text).map(Some).map_err(|_| {
                CoreError::new(ErrorCode::CfgInvalid, "stored credentials are corrupted")
            }),
        }
    }
}

impl CredentialVault for SecretVault {
    fn get<'a>(&'a self, uid: &'a str) -> BoxFuture<'a, Result<Option<Credentials>, CoreError>> {
        let r = self.get_sync(uid);
        Box::pin(async move { r })
    }

    fn put<'a>(
        &'a self,
        uid: &'a str,
        creds: &'a Credentials,
    ) -> BoxFuture<'a, Result<(), CoreError>> {
        let r = serde_json::to_string(creds)
            .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))
            .and_then(|text| Ok(self.store.set(&account(uid), &text)?));
        Box::pin(async move { r })
    }

    fn delete<'a>(&'a self, uid: &'a str) -> BoxFuture<'a, Result<(), CoreError>> {
        let r = self.store.delete(&account(uid)).map_err(CoreError::from);
        Box::pin(async move { r })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_platform::secret::MemoryStore;

    #[tokio::test]
    async fn roundtrip() {
        let store = Arc::new(MemoryStore::default());
        let v = SecretVault::new(store.clone());
        let c = Credentials {
            sessdata: "s".into(),
            bili_jct: "j".into(),
            dede_user_id: "1".into(),
            dede_user_id_ckmd5: "m".into(),
        };
        assert_eq!(v.get("1").await.unwrap(), None);
        v.put("1", &c).await.unwrap();
        assert_eq!(v.get("1").await.unwrap(), Some(c));
        store.set("account:2", "garbage").unwrap();
        assert_eq!(v.get_sync("2").unwrap_err().code, ErrorCode::CfgInvalid);
        v.delete("1").await.unwrap();
        assert_eq!(v.get("1").await.unwrap(), None);
        assert_eq!(v.raw_get("proxy").unwrap(), None);
        assert_eq!(format!("{v:?}"), "SecretVault");
    }
}
