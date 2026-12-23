//! 封面缩略图缓存（草案 01 §7；P2 清单 Q13）。
//!
//! 文件放在缓存目录 `cache/covers/`，键为 `sha256(原始地址) + 尺寸档位`；总量超过上限时按最近访问时间回收。
//! P2 不引入 SQLite（`cache.db` 随 P3 的 store 一起做）。

use std::path::{Path, PathBuf};

use bili23_api::cover::{SizeClass, fetch, sized_url};
use bili23_api::net::ApiClient;
use bili23_domain::{CoreError, ErrorCode};
use sha2::Digest as _;

/// 默认上限：256 MB。
pub const DEFAULT_CAP_BYTES: u64 = 256 * 1024 * 1024;

/// 缩略图缓存。
#[derive(Debug)]
pub struct CoverCache {
    dir: PathBuf,
    cap: u64,
    lock: tokio::sync::Mutex<()>,
}

pub(crate) fn io(e: &std::io::Error, p: &Path) -> CoreError {
    CoreError::new(ErrorCode::IoOther, e.to_string()).with("path", p.to_string_lossy().into_owned())
}

impl CoverCache {
    /// 新建。
    pub fn new(dir: PathBuf, cap: u64) -> Self {
        Self {
            dir,
            cap,
            lock: tokio::sync::Mutex::new(()),
        }
    }

    /// 缓存文件的路径。
    pub fn path_for(&self, url: &str, size: SizeClass) -> PathBuf {
        let hash = sha2::Sha256::digest(url.as_bytes());
        let mut name = String::with_capacity(40);
        for b in hash.iter().take(16) {
            name.push(char::from(b"0123456789abcdef"[usize::from(b >> 4)]));
            name.push(char::from(b"0123456789abcdef"[usize::from(b & 0xF)]));
        }
        self.dir.join(format!(
            "{name}-{}.img",
            bili23_api::cover::size_short(size)
        ))
    }

    /// 取缩略图的本地路径；没有缓存时下载。
    ///
    /// # Errors
    ///
    /// 地址不属于图床、网络错误、写盘失败。
    pub async fn get(
        &self,
        api: &ApiClient,
        url: &str,
        size: SizeClass,
    ) -> Result<PathBuf, CoreError> {
        let path = self.path_for(url, size);
        if path.is_file() {
            // 更新访问时间，供 LRU 回收参考
            if let Ok(f) = std::fs::File::options().append(true).open(&path) {
                let _ = f.set_modified(std::time::SystemTime::now());
            }
            return Ok(path);
        }
        let bytes = fetch(api, &sized_url(url, size)).await?;
        let _guard = self.lock.lock().await;
        std::fs::create_dir_all(&self.dir).map_err(|e| io(&e, &self.dir))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| io(&e, &tmp))?;
        std::fs::rename(&tmp, &path).map_err(|e| io(&e, &path))?;
        self.evict();
        Ok(path)
    }

    /// 总量超过上限时，按修改时间从旧到新删除。
    pub fn evict(&self) {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                m.is_file().then(|| {
                    (
                        m.modified().unwrap_or(std::time::UNIX_EPOCH),
                        m.len(),
                        e.path(),
                    )
                })
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, len, p) in files {
            if total <= self.cap {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total -= len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_keeps_newest() {
        let dir = std::env::temp_dir().join(format!("bili23-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = CoverCache::new(dir.clone(), 10);
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let p = dir.join(name);
            std::fs::write(&p, [0u8; 6]).unwrap();
            let f = std::fs::File::options().append(true).open(&p).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(100 + i as u64))
                .unwrap();
        }
        c.evict();
        assert!(!dir.join("a").exists() && !dir.join("b").exists() && dir.join("c").exists());
        assert!(
            c.path_for("u", SizeClass::Small)
                .to_string_lossy()
                .ends_with("-s.img")
        );
        assert_ne!(
            c.path_for("u", SizeClass::Small),
            c.path_for("u", SizeClass::Large)
        );
        std::fs::remove_dir_all(&dir).unwrap();
        CoverCache::new(dir, 1).evict();
    }
}
