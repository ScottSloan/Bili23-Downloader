//! Cookie 存储（ADR-003 §2：自己实现，不用 reqwest 的内存 Cookie 罐；P2 清单 Q1）。
//!
//! 2.x 把全部 Cookie 以 `.bilibili.com` 域、`/` 路径写入（`util/network/request.py:303-311,495-515`），
//! 3.x 沿用这个作用域：只有 `*.bilibili.com` 的请求才带 Cookie，`b23.tv`、图床、CDN 都不带。
//!
//! 持久化不在这里：凭据类 Cookie 由 `bili23-app` 经 `CredentialVault`（`crate::auth`）存进系统凭据库，
//! 设备与风控类 Cookie 由 app 写进数据目录。这里只提供快照的导出与导入。

use std::collections::BTreeMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

/// 凭据类 Cookie 的名称（2.x 用 `SecretConfigItem` 加密存储的 4 项）。
pub const CREDENTIAL_NAMES: [&str; 4] = ["SESSDATA", "bili_jct", "DedeUserID", "DedeUserID__ckMd5"];

/// 播放偏好 Cookie（2.x `request.py:505-506`），每次启动都写入。
pub const PREFERENCE_COOKIES: [(&str, &str); 2] =
    [("CURRENT_FNVAL", "4048"), ("CURRENT_QUALITY", "0")];

/// 登录凭据。`Debug` 不输出任何值。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    /// `SESSDATA`
    pub sessdata: String,
    /// `bili_jct`（CSRF 令牌）
    pub bili_jct: String,
    /// `DedeUserID`（uid）
    pub dede_user_id: String,
    /// `DedeUserID__ckMd5`
    pub dede_user_id_ckmd5: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("uid", &self.dede_user_id)
            .finish_non_exhaustive()
    }
}

impl Credentials {
    /// 从名值对中取出 4 项凭据；缺少 `SESSDATA` 时返回 `None`，其余缺项按空串处理。
    pub fn from_pairs<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(pairs: I) -> Option<Self> {
        let map: BTreeMap<&str, &str> = pairs.into_iter().collect();
        let get = |k: &str| map.get(k).map(|v| (*v).to_owned()).unwrap_or_default();
        let sessdata = get("SESSDATA");
        if sessdata.is_empty() {
            return None;
        }
        Some(Self {
            sessdata,
            bili_jct: get("bili_jct"),
            dede_user_id: get("DedeUserID"),
            dede_user_id_ckmd5: get("DedeUserID__ckMd5"),
        })
    }

    fn pairs(&self) -> [(&'static str, &str); 4] {
        [
            ("SESSDATA", &self.sessdata),
            ("bili_jct", &self.bili_jct),
            ("DedeUserID", &self.dede_user_id),
            ("DedeUserID__ckMd5", &self.dede_user_id_ckmd5),
        ]
    }
}

/// Cookie 存储：名称 → 值，作用域固定为 `.bilibili.com`。线程安全。
#[derive(Debug, Default)]
pub struct CookieStore {
    inner: RwLock<BTreeMap<String, String>>,
}

impl CookieStore {
    /// 新建，并写入播放偏好 Cookie。
    pub fn new() -> Self {
        let s = Self::default();
        for (k, v) in PREFERENCE_COOKIES {
            s.set(k, v);
        }
        s
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, String>> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, String>> {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 写入一项。
    pub fn set(&self, name: &str, value: &str) {
        self.write().insert(name.to_owned(), value.to_owned());
    }

    /// 读取一项。
    pub fn get(&self, name: &str) -> Option<String> {
        self.read().get(name).cloned()
    }

    /// 删除一项。
    pub fn remove(&self, name: &str) {
        self.write().remove(name);
    }

    /// `Cookie` 请求头的值；没有任何 Cookie 时返回 `None`。
    pub fn header_value(&self) -> Option<String> {
        let map = self.read();
        if map.is_empty() {
            return None;
        }
        Some(
            map.iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    /// 吸收一条 `Set-Cookie`。只接受 `.bilibili.com` 作用域内的 Cookie；`Max-Age<=0` 表示删除。
    pub fn absorb_set_cookie(&self, header: &str) {
        let mut parts = header.split(';');
        let Some((name, value)) = parts.next().and_then(|nv| nv.split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() {
            return;
        }
        let mut delete = false;
        for attr in parts {
            let (k, v) = attr.split_once('=').unwrap_or((attr, ""));
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            match k.as_str() {
                "domain" if !crate::endpoints::COOKIE_DOMAIN.matches(v.trim_start_matches('.')) => {
                    return;
                }
                "max-age" if v.parse::<i64>().is_ok_and(|n| n <= 0) => delete = true,
                _ => {}
            }
        }
        if delete {
            self.remove(name);
        } else {
            self.set(name, value);
        }
    }

    /// 当前的登录凭据。
    pub fn credentials(&self) -> Option<Credentials> {
        let map = self.read();
        Credentials::from_pairs(map.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    /// 写入登录凭据。
    pub fn set_credentials(&self, c: &Credentials) {
        let mut map = self.write();
        for (k, v) in c.pairs() {
            map.insert(k.to_owned(), v.to_owned());
        }
    }

    /// 清空登录凭据（不动设备与风控 Cookie）。
    pub fn clear_credentials(&self) {
        let mut map = self.write();
        for k in CREDENTIAL_NAMES {
            map.remove(k);
        }
    }

    /// 非凭据类 Cookie 的快照（设备、风控、偏好），供 app 写入数据目录。
    pub fn device_snapshot(&self) -> BTreeMap<String, String> {
        self.read()
            .iter()
            .filter(|(k, _)| !CREDENTIAL_NAMES.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// 导入快照（忽略其中的凭据类 Cookie：凭据只能经 [`CookieStore::set_credentials`] 写入）。
    pub fn restore_device(&self, snapshot: &BTreeMap<String, String>) {
        let mut map = self.write();
        for (k, v) in snapshot {
            if !CREDENTIAL_NAMES.contains(&k.as_str()) {
                map.insert(k.clone(), v.clone());
            }
        }
    }
}

/// 解析请求头形式的 Cookie 文本（`a=1; b=2`）。
pub fn parse_header(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// 解析 Netscape `cookies.txt`（浏览器扩展导出的格式），只保留 `bilibili.com` 域的条目。
pub fn parse_netscape(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
            if line.starts_with('#') || line.trim().is_empty() {
                return None;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 7
                || !crate::endpoints::COOKIE_DOMAIN.matches(cols[0].trim_start_matches('.'))
            {
                return None;
            }
            Some((
                cols[5].to_owned(),
                cols[6].trim_end_matches('\r').to_owned(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creds() -> Credentials {
        Credentials {
            sessdata: "S".into(),
            bili_jct: "J".into(),
            dede_user_id: "42".into(),
            dede_user_id_ckmd5: "M".into(),
        }
    }

    #[test]
    fn header_and_credentials() {
        let s = CookieStore::new();
        assert_eq!(
            s.header_value().as_deref(),
            Some("CURRENT_FNVAL=4048; CURRENT_QUALITY=0")
        );
        assert!(s.credentials().is_none());
        s.set_credentials(&creds());
        assert_eq!(s.credentials(), Some(creds()));
        assert!(s.header_value().unwrap().contains("SESSDATA=S"));
        s.set("buvid3", "B");
        let snap = s.device_snapshot();
        assert!(snap.contains_key("buvid3") && !snap.contains_key("SESSDATA"));
        s.clear_credentials();
        assert!(s.credentials().is_none());
        assert_eq!(s.get("buvid3").as_deref(), Some("B"));
        let other = CookieStore::default();
        assert!(other.header_value().is_none());
        let mut with_secret = snap.clone();
        with_secret.insert("SESSDATA".into(), "x".into());
        other.restore_device(&with_secret);
        assert_eq!(other.get("buvid3").as_deref(), Some("B"));
        assert!(other.get("SESSDATA").is_none());
        other.remove("buvid3");
        assert!(other.get("buvid3").is_none());
    }

    #[test]
    fn set_cookie_scope() {
        let s = CookieStore::default();
        s.absorb_set_cookie("SESSDATA=abc%2C1; Path=/; Domain=bilibili.com; Expires=Wed, 01 Jan 2031 00:00:00 GMT; HttpOnly; Secure");
        assert_eq!(s.get("SESSDATA").as_deref(), Some("abc%2C1"));
        s.absorb_set_cookie("evil=1; Domain=.example.com");
        assert!(s.get("evil").is_none());
        s.absorb_set_cookie("SESSDATA=; Max-Age=0; Domain=.bilibili.com");
        assert!(s.get("SESSDATA").is_none());
        s.absorb_set_cookie("noequals");
        s.absorb_set_cookie("=v");
        s.absorb_set_cookie("host_only=1; Path=/");
        assert_eq!(s.get("host_only").as_deref(), Some("1"));
    }

    #[test]
    fn credentials_debug_hides_values() {
        let d = format!("{:?}", creds());
        assert!(
            d.contains("42") && !d.contains("\"S\"") && !d.contains('J'),
            "{d}"
        );
        assert!(Credentials::from_pairs([("bili_jct", "x")]).is_none());
        let c = Credentials::from_pairs([("SESSDATA", "s")]).unwrap();
        assert_eq!(c.bili_jct, "");
    }

    #[test]
    fn import_formats() {
        assert_eq!(
            parse_header(" SESSDATA=a ; bili_jct=b;;x"),
            vec![
                ("SESSDATA".into(), "a".into()),
                ("bili_jct".into(), "b".into())
            ]
        );
        let txt = "# Netscape HTTP Cookie File\n\
                   .bilibili.com\tTRUE\t/\tTRUE\t0\tSESSDATA\tv1\r\n\
                   #HttpOnly_.bilibili.com\tTRUE\t/\tFALSE\t0\tbili_jct\tv2\n\
                   .example.com\tTRUE\t/\tFALSE\t0\tother\tv3\n\
                   bad line\n\n";
        assert_eq!(
            parse_netscape(txt),
            vec![
                ("SESSDATA".into(), "v1".into()),
                ("bili_jct".into(), "v2".into())
            ]
        );
    }
}
