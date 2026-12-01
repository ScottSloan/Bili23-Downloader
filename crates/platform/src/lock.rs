//! 数据目录的引擎持有者锁（Plan 9.2；P4 清单 Q1，P4-13）。
//!
//! 同一个数据目录同一时间只允许一个进程启动调度器、修改任务或媒体库：持有者对 `<data>/engine.lock` 加排他锁
//! （std 的 `File::try_lock`，三平台同一套代码），进程退出（含崩溃）时由操作系统自动释放，不会留下僵死的锁。
//! 持有者的 PID、程序名与开始时间另写在 `engine.lock.info` 中：Windows 的文件锁是强制锁，被锁的文件别的进程读不了。
//!
//! 数据目录在网络盘上时，锁的语义取决于文件系统，可能不生效（文档注明，不做额外处理）。

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use bili23_domain::{CoreError, ErrorCode};

/// 锁文件名。
pub const LOCK_FILE: &str = "engine.lock";
/// 持有者信息的文件名。
pub const INFO_FILE: &str = "engine.lock.info";

/// 锁的持有者（诊断用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    /// 进程 ID
    pub pid: u32,
    /// 程序名（`bili23`、`bili23-gui`）
    pub program: String,
    /// 取得锁的时间（Unix 毫秒）
    pub since_ms: i64,
}

impl Holder {
    fn to_line(&self) -> String {
        format!("{} {} {}", self.pid, self.since_ms, self.program)
    }

    fn parse(s: &str) -> Option<Self> {
        let mut it = s.trim().splitn(3, ' ');
        Some(Self {
            pid: it.next()?.parse().ok()?,
            since_ms: it.next()?.parse().ok()?,
            program: it.next().unwrap_or_default().to_owned(),
        })
    }
}

/// 已经取得的锁；丢弃时释放。
#[derive(Debug)]
pub struct EngineLock {
    file: File,
    dir: PathBuf,
}

fn io_err(e: &std::io::Error, path: &Path) -> CoreError {
    let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
        ErrorCode::IoPermission
    } else {
        ErrorCode::IoOther
    };
    CoreError::new(code, e.to_string()).with("path", path.to_string_lossy().into_owned())
}

impl EngineLock {
    /// 尝试取得 `data_dir` 的锁，不等待。
    ///
    /// # Errors
    ///
    /// 锁被别的进程（或本进程的另一个句柄）持有时报 `IO_ENGINE_BUSY`（`context` 带对方的 `pid`、`program`、
    /// `since_ms`，读不到时省略）；建不了锁文件时报 `IO_*`。
    pub fn try_acquire(data_dir: &Path, program: &str, now_ms: i64) -> Result<Self, CoreError> {
        std::fs::create_dir_all(data_dir).map_err(|e| io_err(&e, data_dir))?;
        let path = data_dir.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| io_err(&e, &path))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut e = CoreError::new(
                    ErrorCode::IoEngineBusy,
                    "data directory is in use by another process",
                )
                .with("data_dir", data_dir.to_string_lossy().into_owned());
                if let Some(h) = read_info(data_dir) {
                    e = e
                        .with("pid", h.pid)
                        .with("program", h.program)
                        .with("since_ms", h.since_ms);
                }
                return Err(e);
            }
            Err(TryLockError::Error(e)) => return Err(io_err(&e, &path)),
        }
        let info = Holder {
            pid: std::process::id(),
            program: program.to_owned(),
            since_ms: now_ms,
        };
        // 信息文件写不了不影响锁本身
        let info_path = data_dir.join(INFO_FILE);
        let _ = std::fs::write(&info_path, info.to_line());
        crate::perm::harden_file(&path);
        crate::perm::harden_file(&info_path);
        Ok(Self {
            file,
            dir: data_dir.to_path_buf(),
        })
    }

    /// 锁所在的数据目录。
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for EngineLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.dir.join(INFO_FILE));
        let _ = self.file.unlock();
    }
}

fn read_info(data_dir: &Path) -> Option<Holder> {
    std::fs::read_to_string(data_dir.join(INFO_FILE))
        .ok()
        .and_then(|s| Holder::parse(&s))
}

/// 当前持有者（诊断用）：锁没有被持有、或者读不到信息时为 `None`。
pub fn holder(data_dir: &Path) -> Option<Holder> {
    let path = data_dir.join(LOCK_FILE);
    let file = OpenOptions::new().write(true).open(&path).ok()?;
    match file.try_lock() {
        // 能取得锁说明没有持有者（信息文件是残留）
        Ok(()) => {
            let _ = file.unlock();
            None
        }
        Err(_) => read_info(data_dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_is_busy_until_released() {
        let dir = tempfile::tempdir().unwrap();
        let a = EngineLock::try_acquire(dir.path(), "bili23", 1_000).unwrap();
        let h = holder(dir.path()).unwrap();
        assert_eq!(h.pid, std::process::id());
        assert_eq!(h.program, "bili23");
        assert_eq!(h.since_ms, 1_000);
        let e = EngineLock::try_acquire(dir.path(), "bili23-gui", 2_000).unwrap_err();
        assert_eq!(e.code, ErrorCode::IoEngineBusy);
        assert_eq!(e.context["pid"], std::process::id());
        assert_eq!(e.context["program"], "bili23");
        drop(a);
        assert!(holder(dir.path()).is_none());
        let b = EngineLock::try_acquire(dir.path(), "bili23-gui", 3_000).unwrap();
        assert_eq!(holder(dir.path()).unwrap().program, "bili23-gui");
        drop(b);
    }

    #[test]
    fn holder_line_roundtrip() {
        let h = Holder {
            pid: 42,
            program: "bili23 dev".into(),
            since_ms: 7,
        };
        assert_eq!(Holder::parse(&h.to_line()), Some(h));
        assert_eq!(Holder::parse("x"), None);
    }
}
