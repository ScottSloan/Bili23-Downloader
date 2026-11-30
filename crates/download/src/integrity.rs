//! 完整性校验（ledger 第 7 行；2.x `downloader/integrity.py`，#449）。
//!
//! 两道校验：
//! 1. 逐个响应核对 Content-Range 与 `ETag`，确认节点给的确实是所请求文件的所请求区间，不符的响应一个字节都不写；
//! 2. 文件下完后，若 `ETag` 形如 MD5（upos 系节点的 `ETag` 就是整文件 MD5），**流式**计算 MD5 比对。
//!    内存占用是常数（4 MiB 缓冲反复使用），可以取消。PCDN 不返回 `ETag` 时跳过这一道。

use std::io::Read;
use std::path::Path;

use md5::{Digest, Md5};
use tokio_util::sync::CancellationToken;

/// 解析后的 `Content-Range: bytes start-end/total`。`end` 是闭区间；`total` 未知（`*`）时为 `None`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    /// 起点
    pub start: u64,
    /// 终点（含）
    pub end: u64,
    /// 文件总长
    pub total: Option<u64>,
}

/// 解析 Content-Range；格式不合法时返回 `None`。
pub fn parse_content_range(value: &str) -> Option<ContentRange> {
    let v = value.trim();
    let rest = v
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("bytes "))
        .map(|_| v[6..].trim_start())?;
    let (range, total) = rest.split_once('/')?;
    let (a, b) = range.trim().split_once('-')?;
    let start: u64 = a.trim().parse().ok()?;
    let end: u64 = b.trim().parse().ok()?;
    if end < start {
        return None;
    }
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse().ok()?),
    };
    Some(ContentRange { start, end, total })
}

/// 规范化 `ETag`：去掉弱校验前缀 `W/` 与引号，转小写（各镜像大小写不一）。
pub fn normalize_etag(value: &str) -> String {
    let mut v = value.trim();
    if v.len() >= 2 && v[..2].eq_ignore_ascii_case("W/") {
        v = &v[2..];
    }
    v.trim_matches('"').to_ascii_lowercase()
}

/// 规范化后的 `ETag` 是否形如 MD5（32 位十六进制）。nginx 那种"修改时间-长度"的 `ETag` 换个节点就变，不能用来判定内容。
pub fn is_md5(etag: &str) -> bool {
    etag.len() == 32 && etag.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 计算文件 MD5（小写十六进制）。被取消时返回 `Ok(None)`。会阻塞，放在 `spawn_blocking` 中调用。
///
/// # Errors
///
/// 读文件失败。
pub fn file_md5(path: &Path, cancel: &CancellationToken) -> std::io::Result<Option<String>> {
    const BLOCK: usize = 4 * 1024 * 1024;
    let mut f = std::fs::File::open(path)?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; BLOCK];
    loop {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(Some(hex(&h.finalize())))
}

/// 小写十六进制。
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// 内存中数据的 MD5（测试与小文件用）。
pub fn md5_hex(data: &[u8]) -> String {
    hex(&Md5::digest(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_range() {
        assert_eq!(
            parse_content_range("bytes 0-99/1000"),
            Some(ContentRange {
                start: 0,
                end: 99,
                total: Some(1000)
            })
        );
        assert_eq!(
            parse_content_range(" BYTES  5-5/*"),
            Some(ContentRange {
                start: 5,
                end: 5,
                total: None
            })
        );
        for bad in [
            "",
            "bytes",
            "bytes 9-1/10",
            "items 0-1/2",
            "bytes a-1/2",
            "bytes 0-1/x",
            "bytes */10",
        ] {
            assert_eq!(parse_content_range(bad), None, "{bad}");
        }
    }

    #[test]
    fn etags() {
        assert_eq!(normalize_etag("W/\"ABCdef\""), "abcdef");
        assert_eq!(normalize_etag("\"x\""), "x");
        assert!(is_md5(&normalize_etag(
            "\"D41D8CD98F00B204E9800998ECF8427E\""
        )));
        assert!(!is_md5("5f1a-12ab"));
        assert!(!is_md5("zz1d8cd98f00b204e9800998ecf8427e"));
    }

    #[test]
    fn md5_streaming_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f");
        let data: Vec<u8> = (0..10_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&p, &data).unwrap();
        let tok = CancellationToken::new();
        assert_eq!(file_md5(&p, &tok).unwrap().unwrap(), md5_hex(&data));
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        tok.cancel();
        assert_eq!(file_md5(&p, &tok).unwrap(), None);
        assert!(file_md5(&dir.path().join("missing"), &CancellationToken::new()).is_err());
    }
}
