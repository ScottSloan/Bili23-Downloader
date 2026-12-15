//! `cover://` 自定义协议：前端的 `<img src>` 直接指向它，宿主经 core 下载并缓存缩略图后返回文件内容。
//!
//! - `cover://localhost/thumb?url=<图片地址>&size=small|medium|large`：`cover.thumbnail`；
//! - `cover://localhost/favorite?id=<收藏夹 media_id>&size=…`：收藏夹封面（未设置封面时取第一个视频的封面）。
//!
//! Windows 与 Android 上 `WebView` 访问的实际地址是 `http://cover.localhost/…`（Tauri 的约定），前端用
//! `convertFileSrc` 一样的规则拼地址。core 只接受 B 站图床的地址（`cover_cache` 校验），不会被当作通用代理。

use std::borrow::Cow;
use std::path::Path;

use bili23_app::SizeClass;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::Core;

/// 协议名。
pub const SCHEME: &str = "cover";

/// 异步处理一个请求（签名由 `register_asynchronous_uri_scheme_protocol` 规定）。
#[allow(clippy::needless_pass_by_value)]
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let handle = ctx.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        let response = match serve(&handle, request.uri()).await {
            Ok(r) => r,
            Err((status, message)) => {
                tracing::debug!(%status, %message, uri = %request.uri(), "cover request failed");
                plain(status, message)
            }
        };
        responder.respond(response);
    });
}

async fn serve<R: Runtime>(
    handle: &tauri::AppHandle<R>,
    uri: &tauri::http::Uri,
) -> Result<Response<Cow<'static, [u8]>>, (StatusCode, String)> {
    let core = handle.state::<Core>();
    let app = core
        .app()
        .map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, e.dev_message))?;
    let query = parse_query(uri.query().unwrap_or_default());
    let size = query
        .iter()
        .find(|(k, _)| k == "size")
        .and_then(|(_, v)| SizeClass::from_code(v))
        .unwrap_or(SizeClass::Medium);
    let path = match uri.path().trim_start_matches('/') {
        "thumb" => {
            let url =
                value(&query, "url").ok_or((StatusCode::BAD_REQUEST, "missing url".into()))?;
            app.cover_thumbnail(url, size)
                .await
                .map_err(|e| (StatusCode::BAD_GATEWAY, e.dev_message))?
        }
        "favorite" => {
            let id = value(&query, "id")
                .and_then(|v| v.parse::<u64>().ok())
                .ok_or((StatusCode::BAD_REQUEST, "missing id".into()))?;
            app.favorite_cover(id, size)
                .await
                .map_err(|e| (StatusCode::BAD_GATEWAY, e.dev_message))?
                .ok_or((StatusCode::NOT_FOUND, "no cover".into()))?
        }
        other => return Err((StatusCode::NOT_FOUND, format!("unknown path {other}"))),
    };
    let bytes = tokio_fs_read(&path)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_of(&path))
        .header(header::CACHE_CONTROL, "max-age=86400")
        .body(Cow::Owned(bytes))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn tokio_fs_read(path: &Path) -> std::io::Result<Vec<u8>> {
    let path = path.to_owned();
    tauri::async_runtime::spawn_blocking(move || std::fs::read(path))
        .await
        .map_err(std::io::Error::other)?
}

fn plain(status: StatusCode, message: String) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Cow::Owned(message.into_bytes()))
        .unwrap_or_else(|_| Response::new(Cow::Owned(Vec::new())))
}

fn value<'a>(query: &'a [(String, String)], key: &str) -> Option<&'a str> {
    query
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// 按扩展名给出 MIME 类型（缓存文件名保留了原图的扩展名）。
fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        _ => "image/jpeg",
    }
}

/// 解析 `a=1&b=2`，值做百分号解码（`+` 当作空格）。
fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(k), decode(v))
        })
        .collect()
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h << 4 | l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_decoding() {
        let q =
            parse_query("url=https%3A%2F%2Fi0.hdslb.com%2Fa.jpg&size=small&x=a+b&bad=%zz&tail=%4");
        assert_eq!(value(&q, "url"), Some("https://i0.hdslb.com/a.jpg"));
        assert_eq!(value(&q, "size"), Some("small"));
        assert_eq!(value(&q, "x"), Some("a b"));
        assert_eq!(value(&q, "bad"), Some("%zz"));
        assert_eq!(value(&q, "tail"), Some("%4"));
    }

    #[test]
    fn mime() {
        assert_eq!(mime_of(Path::new("a/b.WEBP")), "image/webp");
        assert_eq!(mime_of(Path::new("a/b")), "image/jpeg");
    }
}
