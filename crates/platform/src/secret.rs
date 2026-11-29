//! 凭据存储（ADR-002 §1、§6；P1 执行清单 Q7）。
//!
//! - 服务名固定为 [`SERVICE`]（`com.scottsloan.bili23.next`），**不读取、不修改** 1.x / 2.x 的条目
//!   （服务名 `Bili23 Downloader`），也不触碰开发用的 `bili23-next-dev:*` 条目；
//! - 系统凭据库：Windows 凭据管理器、macOS 钥匙串、Linux Secret Service（纯 Rust 的 zbus 实现，保证静态 musl 构建）。
//!   系统没有 Secret Service 时明确报 [`SecretError::Unavailable`]，**不回落到明文文件**；
//! - Windows 便携模式：不写凭据管理器，改为用 DPAPI 加密后存进数据目录中的文件（与当前 Windows 用户绑定）。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bili23_domain::{CoreError, ErrorCode};

/// 3.x 的凭据服务名（ADR-002 §1）。
pub const SERVICE: &str = "com.scottsloan.bili23.next";

/// 凭据操作失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// 系统凭据库不可用（例如 Linux 上没有 Secret Service）
    #[error("系统凭据库不可用：{0}")]
    Unavailable(String),
    /// 账号键不合法（为空，或含有制表符、换行）
    #[error("账号键不合法：{0:?}")]
    InvalidAccount(String),
    /// 其他错误
    #[error("凭据操作失败：{0}")]
    Other(String),
}

impl From<SecretError> for CoreError {
    fn from(e: SecretError) -> Self {
        let code = match &e {
            SecretError::Unavailable(_) => ErrorCode::IoSecretUnavailable,
            SecretError::InvalidAccount(_) => ErrorCode::ArgInvalid,
            SecretError::Other(_) => ErrorCode::IoOther,
        };
        // dev_message 只含错误描述，不含任何凭据内容
        Self::new(code, e.to_string())
    }
}

/// 凭据存储。`account` 区分不同的条目（例如 `cookie:<mid>`、`proxy`）。
pub trait SecretStore: Send + Sync {
    /// 读取；不存在时返回 `None`。
    ///
    /// # Errors
    ///
    /// 账号键不合法时返回 [`SecretError::InvalidAccount`]；凭据库不可用或操作失败时返回其他 [`SecretError`]。
    fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
    /// 写入（覆盖）。
    ///
    /// # Errors
    ///
    /// 同 [`SecretStore::get`]。
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError>;
    /// 删除；不存在时也返回成功。
    ///
    /// # Errors
    ///
    /// 同 [`SecretStore::get`]。
    fn delete(&self, account: &str) -> Result<(), SecretError>;
}

fn check_account(account: &str) -> Result<(), SecretError> {
    if account.is_empty() || account.contains(['\t', '\n', '\r']) {
        Err(SecretError::InvalidAccount(account.to_owned()))
    } else {
        Ok(())
    }
}

/// 内存实现（测试用）。
#[derive(Debug, Default)]
pub struct MemoryStore {
    map: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        check_account(account)?;
        Ok(self.map.lock().expect("锁未中毒").get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        check_account(account)?;
        self.map
            .lock()
            .expect("锁未中毒")
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        check_account(account)?;
        self.map.lock().expect("锁未中毒").remove(account);
        Ok(())
    }
}

/// 系统凭据库。
pub struct KeyringStore {
    service: String,
    store: Arc<keyring_core::CredentialStore>,
}

impl std::fmt::Debug for KeyringStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringStore")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

fn map_err(e: keyring_core::Error) -> SecretError {
    use keyring_core::Error as E;
    match e {
        E::NoStorageAccess(_) | E::PlatformFailure(_) | E::NoDefaultStore => {
            SecretError::Unavailable(e.to_string())
        }
        other => SecretError::Other(other.to_string()),
    }
}

#[cfg(windows)]
fn native_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "macos")]
fn native_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn native_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

impl KeyringStore {
    /// 使用 3.x 的服务名打开系统凭据库。
    ///
    /// # Errors
    ///
    /// 系统凭据库不可用时返回 [`SecretError::Unavailable`]。
    pub fn open() -> Result<Self, SecretError> {
        Self::with_service(SERVICE)
    }

    /// 使用指定的服务名（测试用独立的服务名，避免碰到真实条目）。
    ///
    /// # Errors
    ///
    /// 系统凭据库不可用时返回 [`SecretError::Unavailable`]。
    pub fn with_service(service: &str) -> Result<Self, SecretError> {
        let store = native_store().map_err(map_err)?;
        Ok(Self {
            service: service.to_owned(),
            store,
        })
    }

    fn entry(&self, account: &str) -> Result<keyring_core::Entry, SecretError> {
        check_account(account)?;
        keyring_core::Entry::new_in_store(&self.store, &self.service, account).map_err(map_err)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        match self.entry(account)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_err(e)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        self.entry(account)?.set_password(secret).map_err(map_err)
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_err(e)),
        }
    }
}

#[cfg(windows)]
pub use dpapi::DpapiFileStore;

/// 按路径的来源选择凭据库（ADR-002 §6）：Windows 便携模式用数据目录中的 DPAPI 文件，其余用系统凭据库。
///
/// # Errors
///
/// 系统凭据库不可用时返回 [`SecretError::Unavailable`]（不回落到明文文件）。
pub fn default_store(paths: &crate::paths::AppPaths) -> Result<Arc<dyn SecretStore>, SecretError> {
    #[cfg(windows)]
    if paths.mode == crate::paths::Mode::Portable {
        return Ok(Arc::new(DpapiFileStore::new(&paths.data)));
    }
    let _ = paths;
    Ok(Arc::new(KeyringStore::open()?))
}

#[cfg(windows)]
mod dpapi {
    //! Windows 便携模式的凭据文件（ADR-002 §6）。每行 `账号\t十六进制密文`，密文由 DPAPI 加密，
    //! 与当前 Windows 用户绑定：把便携目录复制到别的电脑或别的用户下时，登录信息会失效。

    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    use super::{SecretError, SecretStore, check_account};

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len()).expect("凭据不会超过 4 GiB"),
            pbData: data.as_ptr().cast_mut(),
        }
    }

    /// 调用 DPAPI；`protect` 为真时加密，否则解密。
    #[allow(unsafe_code)] // DPAPI 只有 C 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
    fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>, SecretError> {
        let input = blob(data);
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY：input 指向调用期间有效的切片；output 由 DPAPI 分配，下面复制后用 LocalFree 释放；
        // 其余指针参数按文档传空。
        let ok = unsafe {
            if protect {
                CryptProtectData(
                    &raw const input,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &raw mut output,
                )
            } else {
                CryptUnprotectData(
                    &raw const input,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &raw mut output,
                )
            }
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(SecretError::Other(format!(
                "DPAPI 调用失败：{}",
                std::io::Error::last_os_error()
            )));
        }
        // SAFETY：DPAPI 成功时 output 指向 cbData 字节的有效缓冲区
        let out =
            unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        // SAFETY：缓冲区由 DPAPI 用 LocalAlloc 分配，按文档用 LocalFree 释放
        unsafe { LocalFree(output.pbData.cast()) };
        Ok(out)
    }

    fn hex(data: &[u8]) -> String {
        const H: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(data.len() * 2);
        for b in data {
            s.push(char::from(H[usize::from(b >> 4)]));
            s.push(char::from(H[usize::from(b & 0xF)]));
        }
        s
    }

    fn unhex(s: &str) -> Option<Vec<u8>> {
        if !s.len().is_multiple_of(2) {
            return None;
        }
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
            .collect()
    }

    /// DPAPI 加密的凭据文件。
    #[derive(Debug)]
    pub struct DpapiFileStore {
        path: PathBuf,
        lock: Mutex<()>,
    }

    impl DpapiFileStore {
        /// 凭据文件放在数据目录下的 `secrets.dpapi`。
        pub fn new(data_dir: &Path) -> Self {
            Self {
                path: data_dir.join("secrets.dpapi"),
                lock: Mutex::new(()),
            }
        }

        fn read(&self) -> Result<BTreeMap<String, String>, SecretError> {
            match std::fs::read_to_string(&self.path) {
                Ok(text) => Ok(text
                    .lines()
                    .filter_map(|l| l.split_once('\t'))
                    .map(|(a, v)| (a.to_owned(), v.to_owned()))
                    .collect()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
                Err(e) => Err(SecretError::Other(e.to_string())),
            }
        }

        fn write(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
            let io = |e: std::io::Error| SecretError::Other(e.to_string());
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir).map_err(io)?;
            }
            let mut text = String::new();
            for (a, v) in map {
                text.push_str(a);
                text.push('\t');
                text.push_str(v);
                text.push('\n');
            }
            let tmp = self.path.with_extension("dpapi.tmp");
            std::fs::write(&tmp, text).map_err(io)?;
            std::fs::rename(&tmp, &self.path).map_err(io)
        }
    }

    impl SecretStore for DpapiFileStore {
        fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
            check_account(account)?;
            let _g = self.lock.lock().expect("锁未中毒");
            let Some(v) = self.read()?.remove(account) else {
                return Ok(None);
            };
            let cipher = unhex(&v).ok_or_else(|| SecretError::Other("凭据文件已损坏".into()))?;
            let plain = dpapi(&cipher, false)?;
            String::from_utf8(plain)
                .map(Some)
                .map_err(|_| SecretError::Other("凭据不是 UTF-8".into()))
        }

        fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
            check_account(account)?;
            let _g = self.lock.lock().expect("锁未中毒");
            let mut map = self.read()?;
            map.insert(account.to_owned(), hex(&dpapi(secret.as_bytes(), true)?));
            self.write(&map)
        }

        fn delete(&self, account: &str) -> Result<(), SecretError> {
            check_account(account)?;
            let _g = self.lock.lock().expect("锁未中毒");
            let mut map = self.read()?;
            if map.remove(account).is_some() {
                self.write(&map)?;
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn hex_roundtrip() {
            assert_eq!(
                unhex(&hex(&[0, 1, 0xab, 0xff])).unwrap(),
                [0, 1, 0xab, 0xff]
            );
            assert!(unhex("abc").is_none());
            assert!(unhex("zz").is_none());
        }

        #[test]
        fn dpapi_file_roundtrip() {
            let dir = std::env::temp_dir().join(format!("bili23-dpapi-{}", std::process::id()));
            let store = DpapiFileStore::new(&dir);
            assert_eq!(store.get("cookie").unwrap(), None);
            store.set("cookie", "秘密").unwrap();
            store.set("proxy", "p").unwrap();
            assert_eq!(store.get("cookie").unwrap().as_deref(), Some("秘密"));
            let text = std::fs::read_to_string(dir.join("secrets.dpapi")).unwrap();
            assert!(!text.contains("秘密"), "文件中不应出现明文");
            store.delete("cookie").unwrap();
            store.delete("cookie").unwrap();
            assert_eq!(store.get("cookie").unwrap(), None);
            assert_eq!(store.get("proxy").unwrap().as_deref(), Some("p"));
            std::fs::write(dir.join("secrets.dpapi"), "x\tzz\n").unwrap();
            assert!(store.get("x").is_err());
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试专用的服务名，与正式条目隔离（P1 执行清单 Q7）。
    const TEST_SERVICE: &str = "com.scottsloan.bili23.next.test";

    fn exercise(store: &dyn SecretStore) {
        let account = format!("p1-test-{}", std::process::id());
        assert_eq!(store.get(&account).unwrap(), None);
        store.set(&account, "值 1").unwrap();
        assert_eq!(store.get(&account).unwrap().as_deref(), Some("值 1"));
        store.set(&account, "值 2").unwrap();
        assert_eq!(store.get(&account).unwrap().as_deref(), Some("值 2"));
        store.delete(&account).unwrap();
        store.delete(&account).unwrap();
        assert_eq!(store.get(&account).unwrap(), None);
        assert!(matches!(
            store.set("", "x"),
            Err(SecretError::InvalidAccount(_))
        ));
        assert!(matches!(
            store.get("a\tb"),
            Err(SecretError::InvalidAccount(_))
        ));
        assert!(matches!(
            store.delete("a\nb"),
            Err(SecretError::InvalidAccount(_))
        ));
    }

    #[test]
    fn memory_store() {
        exercise(&MemoryStore::default());
    }

    #[test]
    fn error_mapping() {
        let e: CoreError = SecretError::Unavailable("no dbus".into()).into();
        assert_eq!(e.code, ErrorCode::IoSecretUnavailable);
        let e: CoreError = SecretError::Other("x".into()).into();
        assert_eq!(e.code, ErrorCode::IoOther);
        let e: CoreError = SecretError::InvalidAccount(String::new()).into();
        assert_eq!(e.code, ErrorCode::ArgInvalid);
        assert!(matches!(
            map_err(keyring_core::Error::NoDefaultStore),
            SecretError::Unavailable(_)
        ));
        assert!(matches!(
            map_err(keyring_core::Error::NoEntry),
            SecretError::Other(_)
        ));
    }

    /// 真实的系统凭据库。Linux 的 CI runner 上没有 Secret Service，所以只在 Windows / macOS 上运行；
    /// Linux 上请在本机手动运行：`cargo nextest run -p bili23-platform --run-ignored all`。
    #[test]
    #[cfg_attr(
        all(unix, not(target_os = "macos")),
        ignore = "需要 Secret Service，手动运行"
    )]
    fn keyring_store_roundtrip() {
        let store = KeyringStore::with_service(TEST_SERVICE).expect("系统凭据库可用");
        assert!(format!("{store:?}").contains(TEST_SERVICE));
        exercise(&store);
        assert!(KeyringStore::open().is_ok());
    }
}
