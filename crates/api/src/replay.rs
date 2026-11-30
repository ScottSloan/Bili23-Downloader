//! 录制回放（P2 清单第 5 项、Q7）：读取 `fixtures/api/<身份>/` 中 golden-export 录制的响应。
//!
//! 请求键与 golden-export 完全一致（`tools/golden-export/golden_export/net.py:25-61`）：
//! 方法 + 去掉 query 的地址 + 排序后的参数（去掉 [`VOLATILE_PARAMS`]，值一律转成字符串）+ 请求体
//! （JSON 请求体按 `sort_keys=True, ensure_ascii=False` 序列化；原样的请求体一律记为 `<form-or-raw-body>`）
//! + 响应形式，再按 Python `json.dumps(sort_keys=True, ensure_ascii=False)` 序列化后取 SHA-256 的前 16 位。
//!
//! 录制文件中的请求经过脱敏（测试账号的 mid 换成占位符），所以索引按**文件中保存的请求**重新计算键：
//! 回放时上游响应同样是脱敏后的，3.x 发出的请求里带的也是占位符，两边一致。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine as _;
use serde_json::Value;
use sha2::Digest as _;

use crate::net::error::{TransportError, TransportErrorKind};
use crate::net::request::{Body, ResponseKind};
use crate::net::transport::{BoxFuture, Payload, Transport, WireRequest, WireResponse};

/// 每次请求都会变、且不影响响应语义的参数（与 golden-export 一致）。
pub const VOLATILE_PARAMS: [&str; 11] = [
    "wts",
    "w_rid",
    "dm_img_list",
    "dm_img_str",
    "dm_cover_img_str",
    "dm_img_inter",
    "hexsign",
    "context[ts]",
    "csrf",
    "auth_key",
    "REDACTED",
];

/// Python `json.dumps(v, sort_keys=True, ensure_ascii=False)` 的输出（默认分隔符 `", "` 与 `": "`）。
pub fn py_dumps(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(py_dumps).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap_or_default(),
                        py_dumps(&m[k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// 请求键（与 golden-export 的 `request_key` 相同的结构）。
pub fn request_key(req: &WireRequest) -> Value {
    let mut params = serde_json::Map::new();
    for (k, v) in &req.query {
        if !VOLATILE_PARAMS.contains(&k.as_str()) {
            params.insert(k.clone(), Value::String(v.clone()));
        }
    }
    let body = match &req.body {
        None => Value::Null,
        Some(Body::Json(v)) => Value::String(py_dumps(v)),
        Some(Body::Raw { .. }) => Value::String("<form-or-raw-body>".to_owned()),
    };
    serde_json::json!({
        "method": req.method.as_str(),
        "url": req.url,
        "params": Value::Object(params),
        "body": body,
        "response_type": req.response.as_str(),
    })
}

/// 键摘要：SHA-256 的前 16 位十六进制。
pub fn key_digest(key: &Value) -> String {
    let hash = sha2::Sha256::digest(py_dumps(key).as_bytes());
    let mut out = String::with_capacity(16);
    for b in hash.iter().take(8) {
        out.push(char::from(b"0123456789abcdef"[usize::from(b >> 4)]));
        out.push(char::from(b"0123456789abcdef"[usize::from(b & 0xF)]));
    }
    out
}

/// 录制目录名：主机 + 路径，`/` 换成 `__`。
pub fn slug(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.trim_matches('/').replace('/', "__")
}

/// 回放传输层。找不到录制时返回传输层错误，并记下缺失的请求键（供补录，P2 清单 Q7）。
#[derive(Debug)]
pub struct ReplayTransport {
    root: PathBuf,
    index: HashMap<String, PathBuf>,
    misses: Mutex<Vec<Value>>,
}

impl ReplayTransport {
    /// 读取 `root`（例如 `fixtures/api/anon`）下的全部录制并建立索引。
    ///
    /// # Errors
    ///
    /// 目录不可读，或者录制文件不是合法的 JSON 时返回错误文本。
    pub fn open(root: &Path) -> Result<Self, String> {
        let mut index = HashMap::new();
        let dirs = std::fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
        for dir in dirs.flatten() {
            let Ok(files) = std::fs::read_dir(dir.path()) else {
                continue;
            };
            for f in files.flatten() {
                let path = f.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                let entry: Value =
                    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                index.insert(key_digest(&entry["request"]), path);
            }
        }
        Ok(Self {
            root: root.to_owned(),
            index,
            misses: Mutex::new(Vec::new()),
        })
    }

    /// 录制的数量。
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// 是否没有任何录制。
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// 至今缺失的请求键。
    pub fn misses(&self) -> Vec<Value> {
        self.misses
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn lookup(&self, req: &WireRequest) -> Result<WireResponse, TransportError> {
        let key = request_key(req);
        let Some(path) = self.index.get(&key_digest(&key)) else {
            let text = py_dumps(&key);
            self.misses
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(key);
            return Err(TransportError::new(
                TransportErrorKind::Other,
                false,
                format!("replay miss in {}: {text}", self.root.display()),
            ));
        };
        let bad = |why: &str| {
            TransportError::new(
                TransportErrorKind::Decode,
                false,
                format!("{}: {why}", path.display()),
            )
        };
        let text = std::fs::read_to_string(path).map_err(|e| bad(&e.to_string()))?;
        let entry: Value = serde_json::from_str(&text).map_err(|e| bad(&e.to_string()))?;
        let resp = &entry["response"];
        let payload = match (resp["kind"].as_str(), req.response) {
            (Some("json"), _) => Payload::Json(resp["value"].clone()),
            (Some("text"), ResponseKind::RedirectUrl) => {
                Payload::Redirect(resp["value"].as_str().unwrap_or_default().to_owned())
            }
            (Some("text"), _) => {
                Payload::Text(resp["value"].as_str().unwrap_or_default().to_owned())
            }
            (Some("bytes"), _) => Payload::Bytes(
                base64::engine::general_purpose::STANDARD
                    .decode(resp["base64"].as_str().unwrap_or_default())
                    .map_err(|e| bad(&e.to_string()))?,
            ),
            _ => return Err(bad("unknown response kind")),
        };
        Ok(WireResponse::ok(payload))
    }
}

impl Transport for ReplayTransport {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        let r = self.lookup(req);
        Box::pin(async move { r })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::request::Method;
    use serde_json::json;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api")
    }

    #[test]
    fn py_dumps_matches_python() {
        assert_eq!(
            py_dumps(&json!({"b": 1, "a": [true, null, "中\n"]})),
            r#"{"a": [true, null, "中\n"], "b": 1}"#
        );
        assert_eq!(py_dumps(&json!({})), "{}");
        assert_eq!(
            slug("https://api.bilibili.com/x/web-interface/nav"),
            "api.bilibili.com__x__web-interface__nav"
        );
        assert_eq!(slug("https://b23.tv/BV1GJ411x7h7"), "b23.tv__BV1GJ411x7h7");
        assert_eq!(slug("noscheme/"), "noscheme");
    }

    /// 每个录制文件：按文件中保存的请求计算键摘要，必须等于文件名（含脱敏占位符的除外，
    /// 那些文件的摘要按脱敏前的真实值计算）；目录名必须等于地址的 slug。
    #[test]
    fn digests_match_file_names() {
        bili23_testkit::require_fixtures!("api");
        let mut checked = 0;
        let mut placeholder = 0;
        for identity in ["anon", "normal", "vip"] {
            for dir in std::fs::read_dir(fixtures().join(identity))
                .unwrap()
                .flatten()
            {
                for f in std::fs::read_dir(dir.path()).unwrap().flatten() {
                    let text = std::fs::read_to_string(f.path()).unwrap();
                    let entry: Value = serde_json::from_str(&text).unwrap();
                    let req = &entry["request"];
                    assert_eq!(
                        slug(req["url"].as_str().unwrap()),
                        dir.file_name().to_string_lossy()
                    );
                    let stem = f.path().file_stem().unwrap().to_string_lossy().into_owned();
                    if py_dumps(req).contains("10000001") {
                        placeholder += 1;
                        continue;
                    }
                    assert_eq!(key_digest(req), stem, "{}", f.path().display());
                    checked += 1;
                }
            }
        }
        assert!(checked >= 90, "只核对了 {checked} 个");
        eprintln!("核对 {checked} 个录制，{placeholder} 个含脱敏占位符");
    }

    #[test]
    fn lookup_hits_and_misses() {
        bili23_testkit::require_fixtures!("api/anon");
        let t = ReplayTransport::open(&fixtures().join("anon")).unwrap();
        assert!(!t.is_empty() && t.len() > 20);
        let req = |url: &str, query: Vec<(&str, &str)>, response| WireRequest {
            endpoint: "T",
            method: Method::Get,
            url: url.to_owned(),
            query: query
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            headers: vec![],
            body: None,
            response,
        };
        // wts / w_rid 不参与键
        let hit = t
            .lookup(&req(
                "https://api.bilibili.com/x/web-interface/wbi/view",
                vec![("bvid", "BV1GJ411x7h7"), ("wts", "1"), ("w_rid", "x")],
                ResponseKind::Json,
            ))
            .unwrap();
        let Payload::Json(v) = hit.payload else {
            panic!()
        };
        assert_eq!(v["data"]["bvid"], "BV1GJ411x7h7");
        let r = t
            .lookup(&req(
                "https://b23.tv/BV1GJ411x7h7",
                vec![],
                ResponseKind::RedirectUrl,
            ))
            .unwrap();
        assert!(matches!(r.payload, Payload::Redirect(u) if u.contains("BV1GJ411x7h7")));
        let r = t
            .lookup(&req(
                "https://www.bilibili.com/festival/2022bnj",
                vec![],
                ResponseKind::Text,
            ))
            .unwrap();
        assert!(matches!(r.payload, Payload::Text(s) if s.contains("__INITIAL_STATE__")));
        let r = t
            .lookup(&req(
                "https://api.bilibili.com/x/v2/dm/wbi/web/seg.so",
                vec![("oid", "137649199"), ("segment_index", "1"), ("type", "1")],
                ResponseKind::Bytes,
            ))
            .unwrap();
        assert!(matches!(r.payload, Payload::Bytes(b) if !b.is_empty()));
        let miss = t
            .lookup(&req(
                "https://api.bilibili.com/none",
                vec![],
                ResponseKind::Json,
            ))
            .unwrap_err();
        assert!(miss.message.contains("replay miss"));
        assert_eq!(t.misses().len(), 1);
        assert!(ReplayTransport::open(Path::new("no/such/dir")).is_err());
    }

    #[test]
    fn body_kinds_in_key() {
        let mut r = WireRequest {
            endpoint: "T",
            method: Method::Post,
            url: "https://mall.bilibili.com/x".into(),
            query: vec![("csrf".into(), "c".into())],
            headers: vec![],
            body: Some(Body::Json(json!({"b": 1, "a": "x"}))),
            response: ResponseKind::Json,
        };
        let k = request_key(&r);
        assert_eq!(k["body"], r#"{"a": "x", "b": 1}"#);
        assert_eq!(k["params"], json!({}));
        r.body = Some(Body::Raw {
            content_type: "application/json".into(),
            data: vec![],
        });
        assert_eq!(request_key(&r)["body"], "<form-or-raw-body>");
    }
}
