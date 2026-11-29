//! wbi 签名（Web 端公开算法，R5 §6 第 6 组；2.x `util/parse/parser/base.py:24-29、120-141`）。
//!
//! 1. 两个密钥（`img_key` + `sub_key`）拼接后按重排表取前 32 位，得到 mixin key；
//! 2. 参数加上 `wts`，按键排序，去掉值中的 `!'()*`，按 Python `urllib.parse.urlencode` 的规则编码；
//! 3. `w_rid = md5(query + mixin_key)`，追加到 query 末尾。
//!
//! 重排表只在这里定义一份（R5 §8.1 第 1 条）。密钥由调用方传入（P2 从 nav 接口获取，不落盘）。

use md5::{Digest, Md5};

/// 小写十六进制字符表。
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// mixin key 的重排表（Web 端公开常量）。
pub const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

/// 由两个密钥计算 mixin key。密钥拼接后不足 64 个字符时，越界的位置被跳过（2.x 会抛异常，3.x 由调用方先校验密钥长度）。
pub fn mixin_key(img_key: &str, sub_key: &str) -> String {
    let orig: Vec<char> = img_key.chars().chain(sub_key.chars()).collect();
    MIXIN_KEY_ENC_TAB
        .iter()
        .filter_map(|&i| orig.get(i))
        .take(32)
        .collect()
}

/// 参数值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Param {
    /// 文本
    Text(String),
    /// 整数
    Int(i64),
}

impl Param {
    fn render(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Int(n) => n.to_string(),
        }
    }
}

impl From<&str> for Param {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for Param {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<i64> for Param {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}

/// 与 Python `urllib.parse.quote_plus` 一致：字母、数字、`_.-~` 原样，空格为 `+`，其余按 UTF-8 编码为大写的 `%XX`。
pub fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(b));
            }
            b' ' => out.push('+'),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(b >> 4)]));
                out.push(char::from(HEX[usize::from(b & 0xF)]));
            }
        }
    }
    out
}

fn urlencode(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// 对参数签名，返回带 `wts` 与 `w_rid` 的完整 query。参数中的同名键以最后一个为准（与 Python dict 一致）。
pub fn sign<K: AsRef<str>>(
    params: &[(K, Param)],
    wts: i64,
    img_key: &str,
    sub_key: &str,
) -> String {
    urlencode(&signed_params(params, wts, img_key, sub_key))
}

/// 与 [`sign`] 相同，但返回键值对（未编码）：按键排序、值中去掉 `!'()*`，末尾依次是 `wts`（按序插入）与 `w_rid`。
/// 网络层直接发送这组参数，回放时也按这组参数计算请求键（与 2.x 一致：2.x 发送的正是签名后的 query）。
pub fn signed_params<K: AsRef<str>>(
    params: &[(K, Param)],
    wts: i64,
    img_key: &str,
    sub_key: &str,
) -> Vec<(String, String)> {
    let mut map: std::collections::BTreeMap<String, String> = params
        .iter()
        .map(|(k, v)| (k.as_ref().to_owned(), v.render()))
        .collect();
    map.insert("wts".to_owned(), wts.to_string());
    let mut pairs: Vec<(String, String)> = map
        .into_iter()
        .map(|(k, v)| (k, v.chars().filter(|c| !"!'()*".contains(*c)).collect()))
        .collect();
    let query = urlencode(&pairs);
    let mut hasher = Md5::new();
    hasher.update(query.as_bytes());
    hasher.update(mixin_key(img_key, sub_key).as_bytes());
    let digest = hasher.finalize();
    let mut w_rid = String::with_capacity(32);
    for b in digest {
        w_rid.push(char::from(HEX_LOWER[usize::from(b >> 4)]));
        w_rid.push(char::from(HEX_LOWER[usize::from(b & 0xF)]));
    }
    pairs.push(("w_rid".to_owned(), w_rid));
    pairs
}

/// 按 Python `urllib.parse.urlencode` 的规则把键值对编码为 query（网络层发送请求时使用）。
pub fn encode_query(pairs: &[(String, String)]) -> String {
    urlencode(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_plus_matches_python() {
        assert_eq!(
            quote_plus("罗翔 说刑法"),
            "%E7%BD%97%E7%BF%94+%E8%AF%B4%E5%88%91%E6%B3%95"
        );
        assert_eq!(quote_plus("a_b.c-d~e"), "a_b.c-d~e");
        assert_eq!(quote_plus("a/b?c=d&e"), "a%2Fb%3Fc%3Dd%26e");
        assert_eq!(quote_plus(""), "");
    }

    #[test]
    fn short_keys_do_not_panic() {
        assert_eq!(mixin_key("", "").len(), 0);
        assert_eq!(mixin_key(&"a".repeat(64), "").len(), 32);
    }

    #[test]
    fn param_conversions() {
        assert_eq!(Param::from("x"), Param::Text("x".into()));
        assert_eq!(Param::from(String::from("y")), Param::Text("y".into()));
        assert_eq!(Param::from(3_i64).render(), "3");
        // 同名键以最后一个为准
        let q = sign(&[("a", Param::from(1)), ("a", Param::from(2))], 0, "", "");
        assert!(q.starts_with("a=2&wts=0&w_rid="));
    }
}
