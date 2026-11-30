//! SQLite 基础设施（ADR-003 §3；P3 执行清单第 1 项、W8-3）。
//!
//! - **单写者**：每个库只有一个写线程（actor），写操作以闭包形式经通道提交，按提交顺序串行执行；
//! - **读**用独立的只读连接，在阻塞线程池中执行，不占写线程；
//! - WAL 模式，`synchronous = NORMAL`，外键开启；
//! - **迁移**：`rusqlite_migration`（基于 `user_version`），只向前；迁移前用在线备份 API 备份旧库；
//!   读到比本程序更新的版本时报 `IO_DB_VERSION_TOO_NEW`，不做任何改动（ADR-002 §5）；
//! - **滚动备份**：[`Db::rolling_backup`]，由调用方按周期调用（媒体库每周一份、保留 4 份，W8-3）。
//!
//! 各库的表结构与查询放在各自的 crate 中（`bili23-download` 的 `tasks.db`、`bili23-library` 的 `library.db`），
//! store 只提供这里的通用部分（P3 清单 Q1）。为保证版本一致，本模块重新导出 [`rusqlite`]。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bili23_domain::{CoreError, ErrorCode};
pub use rusqlite;
use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};

/// 一个库的定义。
#[derive(Debug, Clone, Copy)]
pub struct DbSpec {
    /// 库名（例如 `tasks.db`），用于错误的 context 与备份文件名
    pub name: &'static str,
    /// 迁移脚本，下标 0 对应把版本从 0 升到 1；只能追加，不能修改已发布的脚本
    pub migrations: &'static [&'static str],
    /// 迁移前是否备份旧库
    pub backup_before_migrate: bool,
}

impl DbSpec {
    /// 最新的 schema 版本。
    pub const fn latest_version(&self) -> usize {
        self.migrations.len()
    }
}

/// 打开时发生的事情。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenReport {
    /// 是否新建了库
    pub created: bool,
    /// 发生了迁移时的原始版本
    pub migrated_from: Option<usize>,
    /// 迁移前的备份文件
    pub backup: Option<PathBuf>,
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

struct Inner {
    name: &'static str,
    path: PathBuf,
    tx: Mutex<Option<std::sync::mpsc::Sender<Job>>>,
    writer: Mutex<Option<JoinHandle<()>>>,
    readers: Mutex<Vec<Connection>>,
}

/// 一个 SQLite 库的句柄（可廉价克隆）。
#[derive(Clone)]
pub struct Db {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db")
            .field("name", &self.inner.name)
            .field("path", &self.inner.path)
            .finish_non_exhaustive()
    }
}

/// 读连接池中最多保留的空闲连接数。
const MAX_IDLE_READERS: usize = 4;
/// 等待锁的上限（毫秒）：写者只有一个，这只用于兜住外部进程（例如诊断工具）持有锁的情况。
const BUSY_TIMEOUT_MS: u64 = 5_000;

/// 把 rusqlite 的错误映射为 `IO_DATABASE`。
pub fn db_err(name: &str, e: &rusqlite::Error) -> CoreError {
    CoreError::new(ErrorCode::IoDatabase, e.to_string()).with("db", name)
}

fn io_err(name: &str, path: &Path, e: &std::io::Error) -> CoreError {
    let code = match e.kind() {
        std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
        std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        _ => ErrorCode::IoOther,
    };
    CoreError::new(code, e.to_string())
        .with("db", name)
        .with("path", path.to_string_lossy().into_owned())
}

fn closed(name: &str) -> CoreError {
    CoreError::new(ErrorCode::Internal, "database writer has stopped").with("db", name)
}

fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn apply_pragmas(conn: &Connection, name: &str) -> Result<(), CoreError> {
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .and_then(|()| conn.pragma_update(None, "foreign_keys", "ON"))
        .and_then(|()| conn.pragma_update(None, "synchronous", "NORMAL"))
        .map_err(|e| db_err(name, &e))
}

fn backup_to(conn: &Connection, name: &str, dest: &Path) -> Result<(), CoreError> {
    // 先写到临时文件，完成后再改名，中途失败不会留下半个备份
    let tmp = dest.with_extension("bak.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut out = Connection::open(&tmp).map_err(|e| db_err(name, &e))?;
    {
        let b = rusqlite::backup::Backup::new(conn, &mut out).map_err(|e| db_err(name, &e))?;
        b.run_to_completion(256, Duration::ZERO, None)
            .map_err(|e| db_err(name, &e))?;
    }
    drop(out);
    std::fs::rename(&tmp, dest).map_err(|e| io_err(name, dest, &e))
}

impl Db {
    /// 打开（必要时新建）一个库并迁移到最新版本。会阻塞，启动时调用。
    ///
    /// # Errors
    ///
    /// - 版本比本程序新：`IO_DB_VERSION_TOO_NEW`（库保持原样）；
    /// - 打开、备份或迁移失败：`IO_DATABASE` 或 `IO_*`。迁移在事务中进行，失败时库保持旧版本。
    pub fn open(path: &Path, spec: &DbSpec) -> Result<(Self, OpenReport), CoreError> {
        let name = spec.name;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| io_err(name, dir, &e))?;
        }
        let existed = path.exists();
        let mut conn = Connection::open(path).map_err(|e| db_err(name, &e))?;
        // WAL 是持久设置，只需写者设置一次
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| db_err(name, &e))?;
        apply_pragmas(&conn, name)?;

        let current: usize = conn
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .map_err(|e| db_err(name, &e))
            .map(|v| usize::try_from(v).unwrap_or(usize::MAX))?;
        let latest = spec.latest_version();
        if current > latest {
            return Err(
                CoreError::new(ErrorCode::IoDbVersionTooNew, "database schema is newer")
                    .with("db", name)
                    .with("version", current)
                    .with("supported", latest),
            );
        }
        let mut report = OpenReport {
            created: !existed || current == 0,
            migrated_from: None,
            backup: None,
        };
        if current < latest {
            if current > 0 {
                report.migrated_from = Some(current);
                if spec.backup_before_migrate {
                    let dest = path.with_file_name(format!(
                        "{}.v{current}.{}.bak",
                        name,
                        unix_secs(SystemTime::now())
                    ));
                    backup_to(&conn, name, &dest)?;
                    report.backup = Some(dest);
                }
            }
            let migrations =
                Migrations::new(spec.migrations.iter().map(|sql| M::up(sql)).collect());
            migrations.to_latest(&mut conn).map_err(|e| {
                CoreError::new(ErrorCode::IoDatabase, e.to_string())
                    .with("db", name)
                    .with("from_version", current)
                    .with("to_version", latest)
            })?;
        }

        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let writer = std::thread::Builder::new()
            .name(format!("db-writer:{name}"))
            .spawn(move || {
                let mut conn = conn;
                while let Ok(job) = rx.recv() {
                    job(&mut conn);
                }
            })
            .map_err(|e| io_err(name, path, &e))?;
        let db = Self {
            inner: Arc::new(Inner {
                name,
                path: path.to_path_buf(),
                tx: Mutex::new(Some(tx)),
                writer: Mutex::new(Some(writer)),
                readers: Mutex::new(Vec::new()),
            }),
        };
        Ok((db, report))
    }

    /// 库名。
    pub fn name(&self) -> &'static str {
        self.inner.name
    }

    /// 库文件路径。
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    fn submit<T, F>(
        &self,
        f: F,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<T, CoreError>>, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, CoreError> + Send + 'static,
    {
        let (otx, orx) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move |conn| {
            let _ = otx.send(f(conn));
        });
        let guard = self
            .inner
            .tx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let tx = guard.as_ref().ok_or_else(|| closed(self.inner.name))?;
        tx.send(job).map_err(|_| closed(self.inner.name))?;
        Ok(orx)
    }

    /// 在写线程上执行 `f`。所有写操作按提交顺序串行执行；需要原子性时由 `f` 自己开事务
    /// （或使用 [`Self::write_tx`]）。
    ///
    /// # Errors
    ///
    /// `f` 返回的错误；写线程已停止时为 `INTERNAL`。
    pub async fn write<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, CoreError> + Send + 'static,
    {
        let rx = self.submit(f)?;
        rx.await.map_err(|_| closed(self.inner.name))?
    }

    /// 同 [`Self::write`]，但在一个 `IMMEDIATE` 事务中执行，`f` 成功才提交。
    ///
    /// # Errors
    ///
    /// 同 [`Self::write`]；开始或提交事务失败时为 `IO_DATABASE`。
    pub async fn write_tx<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&rusqlite::Transaction<'_>) -> Result<T, CoreError> + Send + 'static,
    {
        let name = self.inner.name;
        self.write(move |conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| db_err(name, &e))?;
            let v = f(&tx)?;
            tx.commit().map_err(|e| db_err(name, &e))?;
            Ok(v)
        })
        .await
    }

    /// 同 [`Self::write`]，用于非异步的上下文（启动恢复、测试）。不能在异步运行时的工作线程中调用。
    ///
    /// # Errors
    ///
    /// 同 [`Self::write`]。
    pub fn write_blocking<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, CoreError> + Send + 'static,
    {
        let rx = self.submit(f)?;
        rx.blocking_recv().map_err(|_| closed(self.inner.name))?
    }

    fn take_reader(&self) -> Result<Connection, CoreError> {
        let pooled = self
            .inner
            .readers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop();
        if let Some(c) = pooled {
            return Ok(c);
        }
        let name = self.inner.name;
        let conn = Connection::open_with_flags(
            &self.inner.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| db_err(name, &e))?;
        apply_pragmas(&conn, name)?;
        Ok(conn)
    }

    fn put_reader(&self, conn: Connection) {
        let mut pool = self
            .inner
            .readers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if pool.len() < MAX_IDLE_READERS {
            pool.push(conn);
        }
    }

    /// 在只读连接上同步执行 `f`（会阻塞当前线程）。
    ///
    /// # Errors
    ///
    /// `f` 返回的错误；打开读连接失败时为 `IO_DATABASE`。
    pub fn read_blocking<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        F: FnOnce(&Connection) -> Result<T, CoreError>,
    {
        let conn = self.take_reader()?;
        let r = f(&conn);
        self.put_reader(conn);
        r
    }

    /// 在阻塞线程池中、用只读连接执行 `f`。读与写并行，读到的是最近一次提交的快照（WAL）。
    ///
    /// # Errors
    ///
    /// 同 [`Self::read_blocking`]。
    pub async fn read<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, CoreError> + Send + 'static,
    {
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.read_blocking(f))
            .await
            .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?
    }

    /// 把整个库在线备份到 `dest`（先写临时文件再改名）。
    ///
    /// # Errors
    ///
    /// 备份失败时为 `IO_DATABASE` 或 `IO_*`。
    pub fn backup_blocking(&self, dest: &Path) -> Result<(), CoreError> {
        let name = self.inner.name;
        self.read_blocking(|conn| backup_to(conn, name, dest))
    }

    /// 滚动备份（W8-3）：`dir` 中最新一份 `<库名>.weekly.<Unix 秒>.bak` 早于 `now - interval` 时新建一份，
    /// 然后只保留最近 `keep` 份。返回新建的备份路径；不需要备份时返回 `None`。
    ///
    /// # Errors
    ///
    /// 读目录、备份或删除旧备份失败。
    pub fn rolling_backup(
        &self,
        dir: &Path,
        keep: usize,
        interval: Duration,
        now: SystemTime,
    ) -> Result<Option<PathBuf>, CoreError> {
        let name = self.inner.name;
        std::fs::create_dir_all(dir).map_err(|e| io_err(name, dir, &e))?;
        let prefix = format!("{name}.weekly.");
        let mut existing: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
            .map_err(|e| io_err(name, dir, &e))?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                let ts = file.strip_prefix(&prefix)?.strip_suffix(".bak")?;
                Some((ts.parse().ok()?, entry.path()))
            })
            .collect();
        existing.sort_by_key(|(ts, _)| *ts);
        let now_s = unix_secs(now);
        let due = existing
            .last()
            .is_none_or(|(ts, _)| now_s.saturating_sub(*ts) >= interval.as_secs());
        let mut created = None;
        if due {
            let dest = dir.join(format!("{prefix}{now_s}.bak"));
            self.backup_blocking(&dest)?;
            existing.push((now_s, dest.clone()));
            created = Some(dest);
        }
        let excess = existing.len().saturating_sub(keep.max(1));
        for (_, old) in existing.drain(..excess) {
            std::fs::remove_file(&old).map_err(|e| io_err(name, &old, &e))?;
        }
        Ok(created)
    }

    /// 关闭：停止接收新的写操作，等写线程把已提交的操作执行完后退出（ADR-003 §1 退出协议）。
    /// 其他克隆的句柄之后的写操作都会报 `INTERNAL`。
    pub fn close(&self) {
        drop(
            self.inner
                .tx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take(),
        );
        let handle = self
            .inner
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(h) = handle {
            let _ = h.join();
        }
        self.inner
            .readers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT NOT NULL);";
    const V2: &str = "ALTER TABLE t ADD COLUMN extra INTEGER NOT NULL DEFAULT 0;";

    fn spec(migrations: &'static [&'static str]) -> DbSpec {
        DbSpec {
            name: "test.db",
            migrations,
            backup_before_migrate: true,
        }
    }

    fn count(db: &Db) -> i64 {
        db.read_blocking(|c| {
            c.query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
                .map_err(|e| db_err("test.db", &e))
        })
        .unwrap()
    }

    #[test]
    fn open_migrate_backup_and_too_new() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("test.db");
        let (db, r) = Db::open(&path, &spec(&[V1])).unwrap();
        assert!(r.created);
        assert_eq!(r.migrated_from, None);
        db.write_blocking(|c| {
            c.execute("INSERT INTO t (v) VALUES ('a')", [])
                .map_err(|e| db_err("test.db", &e))
        })
        .unwrap();
        let mode: String = db
            .read_blocking(|c| {
                c.pragma_query_value(None, "journal_mode", |r| r.get(0))
                    .map_err(|e| db_err("test.db", &e))
            })
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
        db.close();
        assert_eq!(
            db.write_blocking(|_| Ok(())).unwrap_err().code,
            ErrorCode::Internal
        );

        // 升到 v2：先备份，旧数据保留
        let (db, r) = Db::open(&path, &spec(&[V1, V2])).unwrap();
        assert!(!r.created);
        assert_eq!(r.migrated_from, Some(1));
        let bak = r.backup.unwrap();
        assert!(bak.exists());
        assert!(
            bak.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("test.db.v1.")
        );
        assert_eq!(count(&db), 1);
        db.close();
        let old = Connection::open(&bak).unwrap();
        let v: i64 = old
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1);

        // 用旧程序打开新库：拒绝，且不改动
        let err = Db::open(&path, &spec(&[V1])).unwrap_err();
        assert_eq!(err.code, ErrorCode::IoDbVersionTooNew);
        assert_eq!(err.context["version"], 2);
        let (db, r) = Db::open(&path, &spec(&[V1, V2])).unwrap();
        assert_eq!(r.migrated_from, None);
        assert_eq!(count(&db), 1);
        db.close();
    }

    #[test]
    fn failed_migration_keeps_old_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let (db, _) = Db::open(&path, &spec(&[V1])).unwrap();
        db.close();
        let err = Db::open(&path, &spec(&[V1, "THIS IS NOT SQL"])).unwrap_err();
        assert_eq!(err.code, ErrorCode::IoDatabase);
        assert_eq!(err.context["from_version"], 1);
        let conn = Connection::open(&path).unwrap();
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_writers_are_serialized() {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = Db::open(&dir.path().join("test.db"), &spec(&[V1])).unwrap();
        let mut handles = Vec::new();
        for w in 0..8 {
            let db = db.clone();
            handles.push(tokio::spawn(async move {
                for i in 0..50 {
                    db.write_tx(move |tx| {
                        tx.execute("INSERT INTO t (v) VALUES (?1)", [format!("{w}-{i}")])
                            .map_err(|e| db_err("test.db", &e))
                    })
                    .await
                    .unwrap();
                    // 读与写并行
                    db.read(|c| {
                        c.query_row("SELECT COUNT(*) FROM t", [], |r| r.get::<_, i64>(0))
                            .map_err(|e| db_err("test.db", &e))
                    })
                    .await
                    .unwrap();
                }
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(count(&db), 400);
        // 事务中返回错误则回滚
        let err = db
            .write_tx(|tx| {
                tx.execute("INSERT INTO t (v) VALUES ('x')", [])
                    .map_err(|e| db_err("test.db", &e))?;
                Err::<(), _>(CoreError::new(ErrorCode::Internal, "boom"))
            })
            .await
            .unwrap_err();
        assert_eq!(err.dev_message, "boom");
        assert_eq!(count(&db), 400);
        db.close();
    }

    #[test]
    fn rolling_backup_keeps_latest() {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = Db::open(&dir.path().join("test.db"), &spec(&[V1])).unwrap();
        let backups = dir.path().join("backups");
        let week = Duration::from_hours(7 * 24);
        let t0 = UNIX_EPOCH + Duration::from_hours(500_000);
        assert!(db.rolling_backup(&backups, 4, week, t0).unwrap().is_some());
        // 一周之内不重复备份
        assert!(
            db.rolling_backup(&backups, 4, week, t0 + Duration::from_hours(1))
                .unwrap()
                .is_none()
        );
        for k in 1..=5 {
            assert!(
                db.rolling_backup(&backups, 4, week, t0 + week * k)
                    .unwrap()
                    .is_some()
            );
        }
        let mut names: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), 4);
        assert!(names[0].ends_with(&format!("{}.bak", 1_800_000_000 + 2 * week.as_secs())));
        // 备份是可以打开的完整库
        let c = Connection::open(backups.join(&names[3])).unwrap();
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        db.close();
    }
}
