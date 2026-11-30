//! 文件哈希（草案 03 §4）。
//!
//! - **快速哈希**：xxh3-128 over（文件大小 + 开头、中间、结尾各 1 MiB）。网络盘上也很便宜，足以识别"同一个文件"；
//!   不足 3 MiB 的文件读全部内容；
//! - **完整哈希**：BLAKE3，用户手动发起，可以取消。

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tokio_util::sync::CancellationToken;
use xxhash_rust::xxh3::Xxh3;

const PIECE: u64 = 1024 * 1024;

/// 快速哈希（32 位小写十六进制）。
///
/// # Errors
///
/// 读文件失败。
pub fn quick_hash(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = Xxh3::new();
    h.update(&size.to_le_bytes());
    let mut buf = vec![0u8; usize::try_from(PIECE).unwrap_or(1 << 20)];
    let offsets: Vec<u64> = if size <= 3 * PIECE {
        vec![0]
    } else {
        vec![0, size / 2 - PIECE / 2, size - PIECE]
    };
    for off in offsets {
        f.seek(SeekFrom::Start(off))?;
        let want = if size <= 3 * PIECE { size } else { PIECE };
        let mut left = want;
        while left > 0 {
            let n = f.read(&mut buf[..usize::try_from(left.min(PIECE)).unwrap_or(0)])?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            left -= n as u64;
        }
    }
    Ok(format!("{:032x}", h.digest128()))
}

/// 完整哈希（BLAKE3，64 位小写十六进制）。被取消时返回 `Ok(None)`。
///
/// # Errors
///
/// 读文件失败。
pub fn full_hash(path: &Path, cancel: &CancellationToken) -> std::io::Result<Option<String>> {
    let mut f = std::fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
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
    Ok(Some(h.finalize().to_hex().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_and_full() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("s");
        std::fs::write(&small, b"hello").unwrap();
        let a = quick_hash(&small).unwrap();
        assert_eq!(a.len(), 32);
        std::fs::write(&small, b"hellp").unwrap();
        assert_ne!(quick_hash(&small).unwrap(), a);

        // 大文件：只读首 / 中 / 尾，改动其他位置不影响快速哈希，改动中间会影响
        let big = dir.path().join("b");
        let mut data = vec![7u8; 8 * 1024 * 1024];
        std::fs::write(&big, &data).unwrap();
        let q1 = quick_hash(&big).unwrap();
        data[2 * 1024 * 1024] = 1;
        std::fs::write(&big, &data).unwrap();
        assert_eq!(quick_hash(&big).unwrap(), q1);
        data[4 * 1024 * 1024] = 1;
        std::fs::write(&big, &data).unwrap();
        assert_ne!(quick_hash(&big).unwrap(), q1);

        let tok = CancellationToken::new();
        let f1 = full_hash(&big, &tok).unwrap().unwrap();
        assert_eq!(f1.len(), 64);
        tok.cancel();
        assert_eq!(full_hash(&big, &tok).unwrap(), None);
        assert!(quick_hash(&dir.path().join("nope")).is_err());
    }
}
