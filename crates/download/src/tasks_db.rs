//! 任务库 `tasks.db`（ADR-003 §3：只记录"过程"；草案 03 §7：结果由媒体库登记）。
//!
//! - schema v1：任务、任务的文件（每一路流一条）、分片偏移；v2：查重问题的回答；
//! - [`TaskStore::list`]：排序、筛选与**键集分页**都在 SQL 中完成（ledger 第 4、5 行），
//!   首屏耗时与总记录数无关；游标对调用方是不透明的字符串。
//!
//! 状态迁移规则不在这里检查，由状态机（`state` 模块，第 B6 批）负责；这里只做持久化。

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, TaskId, TaskListQuery, TaskPage, TaskSort, TaskState,
    TaskSummary,
};
use bili23_store::sqlite::rusqlite::{self, OptionalExtension, ToSql, params_from_iter};
use bili23_store::sqlite::{Db, DbSpec, OpenReport, db_err};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fetch::ResumeState;

/// 库名（也是文件名）。
pub const DB_NAME: &str = "tasks.db";

const V1: &str = r"
CREATE TABLE tasks (
    rid          INTEGER PRIMARY KEY,
    task_id      TEXT    NOT NULL UNIQUE,
    state        TEXT    NOT NULL,
    generation   INTEGER NOT NULL DEFAULT 0,
    title        TEXT    NOT NULL COLLATE NOCASE,
    content_kind TEXT    NOT NULL,
    source_key   TEXT    NOT NULL,
    batch_id     TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    completed_at INTEGER,
    total_bytes  INTEGER,
    done_bytes   INTEGER NOT NULL DEFAULT 0,
    preview_path TEXT,
    final_path   TEXT,
    spec         TEXT    NOT NULL DEFAULT '{}',
    outcome      TEXT,
    registered   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_tasks_state     ON tasks (state, rid);
CREATE INDEX idx_tasks_completed ON tasks (completed_at, rid) WHERE completed_at IS NOT NULL;
CREATE INDEX idx_tasks_title     ON tasks (title, rid);
CREATE INDEX idx_tasks_source    ON tasks (source_key);

CREATE TABLE task_files (
    task_id    TEXT    NOT NULL REFERENCES tasks (task_id) ON DELETE CASCADE,
    file_key   TEXT    NOT NULL,
    role       TEXT    NOT NULL,
    size       INTEGER,
    etag       TEXT,
    part_path  TEXT    NOT NULL,
    chunk_size INTEGER NOT NULL,
    done       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (task_id, file_key)
) WITHOUT ROWID;

CREATE TABLE task_chunks (
    task_id  TEXT    NOT NULL,
    file_key TEXT    NOT NULL,
    idx      INTEGER NOT NULL,
    written  INTEGER NOT NULL,
    PRIMARY KEY (task_id, file_key, idx),
    FOREIGN KEY (task_id, file_key) REFERENCES task_files (task_id, file_key) ON DELETE CASCADE
) WITHOUT ROWID;
";

/// v2：用户对查重问题的回答。暂停后继续、失败后重试、重开程序都要重新取流，回答不存下来就会再问一遍。
const V2: &str = "ALTER TABLE tasks ADD COLUMN decision TEXT;";

/// `tasks.db` 的定义。迁移脚本只能追加。
pub const SPEC: DbSpec = DbSpec {
    name: DB_NAME,
    migrations: &[V1, V2],
    backup_before_migrate: true,
};

/// 新建任务时写入的内容。
#[derive(Debug, Clone, PartialEq)]
pub struct NewTask {
    /// 任务 ID
    pub id: TaskId,
    /// 初始状态（通常是 `queued`；查重第 1 检查点直接跳过时为 `skipped`）
    pub state: TaskState,
    /// 标题快照
    pub title: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 来源键的规范字符串
    pub source_key: String,
    /// 同一次 `task.create` 创建的任务共用的批次 ID
    pub batch_id: Option<String>,
    /// 创建时间（Unix 毫秒）
    pub created_at_ms: i64,
    /// 建任务时渲染的预览路径
    pub preview_path: Option<String>,
    /// 固化的任务参数（偏好、命名规则快照、附加内容选项、元数据快照）
    pub spec: Value,
}

/// 游标的内部形式（序列化为 JSON 字符串交给调用方）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Cursor {
    v: u8,
    s: TaskSort,
    d: bool,
    k: Value,
    r: i64,
}

fn bad_cursor(msg: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, msg.to_owned()).with("field", "after")
}

/// `LIKE` 的字面匹配：转义 `\`、`%`、`_`。
fn like_pattern(text: &str) -> String {
    let mut p = String::with_capacity(text.len() + 2);
    p.push('%');
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            p.push('\\');
        }
        p.push(c);
    }
    p.push('%');
    p
}

/// 摘要中的封面、UP 主、时长与页面地址：取自 app 写入的任务规格（`bili23-app` 的 `TaskSpec`）。
/// 直接解析的投稿、番剧，UP 主只在来源的元数据快照里（`meta.uploader`）。
/// 规格对本 crate 是不透明的 JSON，这里只读这几个约定的键。
const SPEC_COLS: &str = "json_extract(spec, '$.cover') AS cover, \
     COALESCE(NULLIF(json_extract(spec, '$.item.uploader.name'), ''), json_extract(spec, '$.meta.uploader')) AS uploader, \
     json_extract(spec, '$.item.duration') AS duration, \
     json_extract(spec, '$.item.url') AS url";

fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<(TaskSummary, i64, Value)> {
    let id: String = row.get("task_id")?;
    let state: String = row.get("state")?;
    let kind: String = row.get("content_kind")?;
    let total: Option<i64> = row.get("total_bytes")?;
    let done: i64 = row.get("done_bytes")?;
    let conv = |e: String| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    };
    let summary = TaskSummary {
        id: id
            .parse()
            .map_err(|e: bili23_domain::IdParseError| conv(e.to_string()))?,
        state: TaskState::from_code(&state).ok_or_else(|| conv(format!("state {state}")))?,
        title: row.get("title")?,
        content_kind: ContentKind::from_code(&kind)
            .ok_or_else(|| conv(format!("content_kind {kind}")))?,
        source_key: row.get("source_key")?,
        created_at_ms: row.get("created_at")?,
        completed_at_ms: row.get("completed_at")?,
        total_bytes: total.and_then(|t| u64::try_from(t).ok()),
        done_bytes: u64::try_from(done).unwrap_or(0),
        final_path: row.get("final_path")?,
        outcome: row
            .get::<_, Option<String>>("outcome")?
            .and_then(|t| serde_json::from_str(&t).ok()),
        cover: row
            .get::<_, Option<String>>("cover")?
            .filter(|c| !c.is_empty()),
        uploader: row
            .get::<_, Option<String>>("uploader")?
            .filter(|c| !c.is_empty()),
        duration: row
            .get::<_, Option<i64>>("duration")?
            .and_then(|d| u64::try_from(d).ok())
            .filter(|d| *d > 0),
        url: row
            .get::<_, Option<String>>("url")?
            .filter(|u| !u.is_empty()),
    };
    let rid: i64 = row.get("rid")?;
    let key = match row.get_ref("sort_key")? {
        rusqlite::types::ValueRef::Integer(i) => Value::from(i),
        rusqlite::types::ValueRef::Text(t) => Value::from(String::from_utf8_lossy(t).into_owned()),
        _ => Value::Null,
    };
    Ok((summary, rid, key))
}

/// 任务库。
#[derive(Debug, Clone)]
pub struct TaskStore {
    db: Db,
}

impl TaskStore {
    /// 打开（必要时新建并迁移）`tasks.db`。会阻塞，启动时调用。
    ///
    /// # Errors
    ///
    /// 见 [`Db::open`]。
    pub fn open(path: &Path) -> Result<(Self, OpenReport), CoreError> {
        let (db, report) = Db::open(path, &SPEC)?;
        Ok((Self { db }, report))
    }

    /// 底层的库句柄。
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// 在一个事务中插入一批任务（批量建任务时 1600 个任务只提交一次）。
    ///
    /// # Errors
    ///
    /// 写入失败（例如 ID 重复）时为 `IO_DATABASE`，整批回滚。
    pub async fn insert_many(&self, tasks: Vec<NewTask>) -> Result<(), CoreError> {
        self.db
            .write_tx(move |tx| {
                let mut stmt = tx
                    .prepare_cached(
                        "INSERT INTO tasks (task_id, state, title, content_kind, source_key, batch_id,
                             created_at, updated_at, preview_path, spec)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
                    )
                    .map_err(|e| db_err(DB_NAME, &e))?;
                for t in &tasks {
                    stmt.execute(rusqlite::params![
                        t.id.to_string(),
                        t.state.as_str(),
                        t.title,
                        t.content_kind.as_str(),
                        t.source_key,
                        t.batch_id,
                        t.created_at_ms,
                        t.preview_path,
                        t.spec.to_string(),
                    ])
                    .map_err(|e| db_err(DB_NAME, &e).with("task_id", t.id.to_string()))?;
                }
                Ok(())
            })
            .await
    }

    /// 改写任务状态。进入"已完成"类状态时记下完成时间，离开时清除。
    ///
    /// # Errors
    ///
    /// 任务不存在时为 `ARG_INVALID`；写入失败时为 `IO_DATABASE`。
    pub async fn set_state(
        &self,
        id: TaskId,
        state: TaskState,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        self.db
            .write(move |conn| {
                let completed = state.is_finished_ok().then_some(now_ms);
                let n = conn
                    .execute(
                        "UPDATE tasks SET state = ?2, updated_at = ?3,
                             completed_at = CASE WHEN ?4 IS NULL THEN NULL ELSE COALESCE(completed_at, ?4) END
                         WHERE task_id = ?1",
                        rusqlite::params![id.to_string(), state.as_str(), now_ms, completed],
                    )
                    .map_err(|e| db_err(DB_NAME, &e))?;
                if n == 0 {
                    return Err(CoreError::new(ErrorCode::ArgInvalid, "no such task")
                        .with("task_id", id.to_string()));
                }
                Ok(())
            })
            .await
    }

    /// 读一个任务的摘要。
    ///
    /// # Errors
    ///
    /// 读取失败时为 `IO_DATABASE`。
    pub async fn get(&self, id: TaskId) -> Result<Option<TaskSummary>, CoreError> {
        self.db
            .read(move |conn| {
                conn.query_row(
                    &format!(
                        "SELECT *, rid AS sort_key, {SPEC_COLS} FROM tasks WHERE task_id = ?1"
                    ),
                    [id.to_string()],
                    row_to_summary,
                )
                .optional()
                .map(|o| o.map(|(s, _, _)| s))
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 各状态的任务数（`task.counts`）。没有任务的状态不出现。
    ///
    /// # Errors
    ///
    /// 读取失败时为 `IO_DATABASE`。
    pub async fn counts(&self) -> Result<BTreeMap<TaskState, u64>, CoreError> {
        self.db
            .read(|conn| {
                let mut stmt = conn
                    .prepare_cached("SELECT state, COUNT(*) FROM tasks GROUP BY state")
                    .map_err(|e| db_err(DB_NAME, &e))?;
                let rows = stmt
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
                    .map_err(|e| db_err(DB_NAME, &e))?;
                let mut out = BTreeMap::new();
                for row in rows {
                    let (s, n) = row.map_err(|e| db_err(DB_NAME, &e))?;
                    if let Some(state) = TaskState::from_code(&s) {
                        out.insert(state, u64::try_from(n).unwrap_or(0));
                    }
                }
                Ok(out)
            })
            .await
    }

    /// `task.list`：排序、筛选与键集分页。
    ///
    /// # Errors
    ///
    /// `limit` 不在 1～1000、游标无效或与本次的排序方式不符时为 `ARG_INVALID`；读取失败时为 `IO_DATABASE`。
    pub async fn list(&self, query: TaskListQuery) -> Result<TaskPage, CoreError> {
        self.db.read(move |conn| list_blocking(conn, &query)).await
    }
}

/// 调度器需要的完整任务记录。
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRecord {
    /// 任务 ID
    pub id: TaskId,
    /// 状态
    pub state: TaskState,
    /// 代际计数
    pub generation: i64,
    /// 标题快照
    pub title: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 来源键
    pub source_key: String,
    /// 批次
    pub batch_id: Option<String>,
    /// 创建时间（Unix 毫秒）
    pub created_at_ms: i64,
    /// 预览路径
    pub preview_path: Option<String>,
    /// 最终路径（选定码流后确定）
    pub final_path: Option<String>,
    /// 固化的任务参数
    pub spec: Value,
    /// 结果附带信息（错误、警告、待回答的问题）
    pub outcome: Option<Value>,
    /// 用户对查重问题的回答；再次询问时清除
    pub decision: Option<Value>,
    /// 是否已登记到媒体库
    pub registered: bool,
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    let conv = |e: String| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    };
    let id: String = row.get("task_id")?;
    let state: String = row.get("state")?;
    let kind: String = row.get("content_kind")?;
    let spec: String = row.get("spec")?;
    let json = |text: Option<String>| {
        text.map(|t| serde_json::from_str(&t))
            .transpose()
            .map_err(|e| conv(e.to_string()))
    };
    Ok(TaskRecord {
        id: id
            .parse()
            .map_err(|e: bili23_domain::IdParseError| conv(e.to_string()))?,
        state: TaskState::from_code(&state).ok_or_else(|| conv(format!("state {state}")))?,
        generation: row.get("generation")?,
        title: row.get("title")?,
        content_kind: ContentKind::from_code(&kind)
            .ok_or_else(|| conv(format!("content_kind {kind}")))?,
        source_key: row.get("source_key")?,
        batch_id: row.get("batch_id")?,
        created_at_ms: row.get("created_at")?,
        preview_path: row.get("preview_path")?,
        final_path: row.get("final_path")?,
        spec: serde_json::from_str(&spec).map_err(|e| conv(e.to_string()))?,
        outcome: json(row.get("outcome")?)?,
        decision: json(row.get("decision")?)?,
        registered: row.get::<_, i64>("registered")? != 0,
    })
}

/// 一次状态写入。
#[derive(Debug, Clone, PartialEq)]
pub struct StateWrite {
    /// 任务
    pub id: TaskId,
    /// 新状态
    pub state: TaskState,
    /// 新的代际计数
    pub generation: i64,
    /// 结果附带信息；`None` 表示清除
    pub outcome: Option<Value>,
    /// 对查重问题的回答；`None` 表示清除
    pub decision: Option<Value>,
}

impl TaskStore {
    /// 读一个任务的完整记录。
    ///
    /// # Errors
    ///
    /// 读取失败时为 `IO_DATABASE`。
    pub async fn record(&self, id: TaskId) -> Result<Option<TaskRecord>, CoreError> {
        self.db
            .read(move |conn| {
                conn.query_row(
                    "SELECT * FROM tasks WHERE task_id = ?1",
                    [id.to_string()],
                    row_to_record,
                )
                .optional()
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 启动时读出全部**非终态**的任务，以及已完成但还没登记到媒体库的任务（草案 03 §7），按创建顺序。
    ///
    /// # Errors
    ///
    /// 读取失败时为 `IO_DATABASE`。
    pub async fn load_unfinished(&self) -> Result<Vec<TaskRecord>, CoreError> {
        self.db
            .read(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT * FROM tasks
                         WHERE state NOT IN ('completed', 'completed_with_warnings', 'failed', 'cancelled', 'skipped')
                            OR (state IN ('completed', 'completed_with_warnings') AND registered = 0)
                         ORDER BY rid",
                    )
                    .map_err(|e| db_err(DB_NAME, &e))?;
                let rows = stmt
                    .query_map([], row_to_record)
                    .map_err(|e| db_err(DB_NAME, &e))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 在一个事务中写入一批状态（调度器按 tick 合并提交）。进入"已完成"类状态时记下完成时间。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`，整批回滚。
    pub async fn write_states(
        &self,
        writes: Vec<StateWrite>,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        if writes.is_empty() {
            return Ok(());
        }
        self.db
            .write_tx(move |tx| {
                let mut stmt = tx
                    .prepare_cached(
                        "UPDATE tasks SET state = ?2, generation = ?3, outcome = ?4, updated_at = ?5,
                             completed_at = CASE WHEN ?6 THEN COALESCE(completed_at, ?5) ELSE NULL END,
                             decision = ?7
                         WHERE task_id = ?1",
                    )
                    .map_err(|e| db_err(DB_NAME, &e))?;
                for w in &writes {
                    stmt.execute(rusqlite::params![
                        w.id.to_string(),
                        w.state.as_str(),
                        w.generation,
                        w.outcome.as_ref().map(Value::to_string),
                        now_ms,
                        w.state.is_finished_ok(),
                        w.decision.as_ref().map(Value::to_string),
                    ])
                    .map_err(|e| db_err(DB_NAME, &e))?;
                }
                Ok(())
            })
            .await
    }

    /// 记下最终路径（选定码流后、写入第一个字节之前确定，此后不变，草案 02 §7.2）。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn set_final_path(&self, id: TaskId, path: String) -> Result<(), CoreError> {
        self.db
            .write(move |conn| {
                conn.execute(
                    "UPDATE tasks SET final_path = ?2 WHERE task_id = ?1",
                    rusqlite::params![id.to_string(), path],
                )
                .map(|_| ())
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 替换任务参数（"不合并，直接保留"在重试前修改；其余时候参数建任务后不变）。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn set_spec(&self, id: TaskId, spec: &Value) -> Result<(), CoreError> {
        let spec = spec.to_string();
        self.db
            .write(move |conn| {
                conn.execute(
                    "UPDATE tasks SET spec = ?2 WHERE task_id = ?1",
                    rusqlite::params![id.to_string(), spec],
                )
                .map(|_| ())
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 标记已登记到媒体库。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn mark_registered(&self, id: TaskId) -> Result<(), CoreError> {
        self.db
            .write(move |conn| {
                conn.execute(
                    "UPDATE tasks SET registered = 1 WHERE task_id = ?1",
                    [id.to_string()],
                )
                .map(|_| ())
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 落盘一个文件的续传状态，并更新任务的已下载 / 总字节数（全部文件之和）。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn save_resume(
        &self,
        id: TaskId,
        key: String,
        part_path: String,
        state: ResumeState,
    ) -> Result<(), CoreError> {
        self.db
            .write_tx(move |tx| {
                let id = id.to_string();
                let err = |e: rusqlite::Error| db_err(DB_NAME, &e);
                let size = i64::try_from(state.size).unwrap_or(i64::MAX);
                let chunk = i64::try_from(state.chunk_size).unwrap_or(i64::MAX);
                let done = state.done() == state.size;
                tx.execute(
                    "INSERT INTO task_files (task_id, file_key, role, size, etag, part_path, chunk_size, done)
                     VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT (task_id, file_key) DO UPDATE SET
                         size = ?3, etag = ?4, part_path = ?5, chunk_size = ?6, done = ?7",
                    rusqlite::params![id, key, size, state.etag, part_path, chunk, done],
                )
                .map_err(err)?;
                tx.execute(
                    "DELETE FROM task_chunks WHERE task_id = ?1 AND file_key = ?2",
                    rusqlite::params![id, key],
                )
                .map_err(err)?;
                let mut ins = tx
                    .prepare_cached(
                        "INSERT INTO task_chunks (task_id, file_key, idx, written) VALUES (?1, ?2, ?3, ?4)",
                    )
                    .map_err(err)?;
                for (i, w) in state.written.iter().enumerate().filter(|(_, w)| **w > 0) {
                    ins.execute(rusqlite::params![
                        id,
                        key,
                        i64::try_from(i).unwrap_or(i64::MAX),
                        i64::try_from(*w).unwrap_or(i64::MAX)
                    ])
                    .map_err(err)?;
                }
                tx.execute(
                    "UPDATE tasks SET
                         done_bytes = (SELECT COALESCE(SUM(c.written), 0) FROM task_chunks c WHERE c.task_id = ?1),
                         total_bytes = (SELECT SUM(f.size) FROM task_files f WHERE f.task_id = ?1)
                     WHERE task_id = ?1",
                    [&id],
                )
                .map_err(err)?;
                Ok(())
            })
            .await
    }

    /// 读一个任务全部文件的续传状态（按文件键）。
    ///
    /// # Errors
    ///
    /// 读取失败时为 `IO_DATABASE`。
    pub async fn load_resume(&self, id: TaskId) -> Result<HashMap<String, ResumeState>, CoreError> {
        self.db
            .read(move |conn| {
                let id = id.to_string();
                let err = |e: rusqlite::Error| db_err(DB_NAME, &e);
                let mut files = conn
                    .prepare_cached(
                        "SELECT file_key, size, etag, chunk_size FROM task_files WHERE task_id = ?1",
                    )
                    .map_err(err)?;
                let rows = files
                    .query_map([&id], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<i64>>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)?,
                        ))
                    })
                    .map_err(err)?;
                let mut out = HashMap::new();
                for row in rows {
                    let (key, size, etag, chunk) = row.map_err(err)?;
                    let size = u64::try_from(size.unwrap_or(0)).unwrap_or(0);
                    let chunk = u64::try_from(chunk).unwrap_or(1).max(1);
                    let n = usize::try_from(size.div_ceil(chunk)).unwrap_or(0);
                    out.insert(
                        key,
                        ResumeState {
                            size,
                            etag,
                            chunk_size: chunk,
                            written: vec![0; n],
                        },
                    );
                }
                let mut chunks = conn
                    .prepare_cached(
                        "SELECT file_key, idx, written FROM task_chunks WHERE task_id = ?1",
                    )
                    .map_err(err)?;
                let rows = chunks
                    .query_map([&id], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, i64>(2)?,
                        ))
                    })
                    .map_err(err)?;
                for row in rows {
                    let (key, idx, written) = row.map_err(err)?;
                    if let Some(st) = out.get_mut(&key)
                        && let Some(slot) = usize::try_from(idx)
                            .ok()
                            .and_then(|i| st.written.get_mut(i))
                    {
                        *slot = u64::try_from(written).unwrap_or(0);
                    }
                }
                Ok(out)
            })
            .await
    }

    /// 清除一个任务的续传状态（重新下载时）。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn clear_resume(&self, id: TaskId) -> Result<(), CoreError> {
        self.db
            .write(move |conn| {
                conn.execute(
                    "DELETE FROM task_files WHERE task_id = ?1",
                    [id.to_string()],
                )
                .map(|_| ())
                .map_err(|e| db_err(DB_NAME, &e))
            })
            .await
    }

    /// 删除任务记录（连同文件与分片记录）。不碰磁盘上的任何文件。
    ///
    /// # Errors
    ///
    /// 写入失败时为 `IO_DATABASE`。
    pub async fn delete(&self, ids: Vec<TaskId>) -> Result<(), CoreError> {
        self.db
            .write_tx(move |tx| {
                let mut stmt = tx
                    .prepare_cached("DELETE FROM tasks WHERE task_id = ?1")
                    .map_err(|e| db_err(DB_NAME, &e))?;
                for id in &ids {
                    stmt.execute([id.to_string()])
                        .map_err(|e| db_err(DB_NAME, &e))?;
                }
                Ok(())
            })
            .await
    }
}

fn list_blocking(conn: &rusqlite::Connection, q: &TaskListQuery) -> Result<TaskPage, CoreError> {
    if !(1..=1000).contains(&q.limit) {
        return Err(CoreError::new(ErrorCode::ArgInvalid, "limit out of range")
            .with("field", "limit")
            .with("value", q.limit));
    }
    let key_col = match q.sort {
        TaskSort::Created => "rid",
        TaskSort::Completed => "completed_at",
        TaskSort::Title => "title",
    };
    let mut wh: Vec<String> = Vec::new();
    let mut args: Vec<Box<dyn ToSql>> = Vec::new();
    if q.sort == TaskSort::Completed {
        wh.push("completed_at IS NOT NULL".into());
    }
    if !q.states.is_empty() {
        let marks = vec!["?"; q.states.len()].join(", ");
        // 含终态的列表（例如"已完成"）可能有几十万条：用 `+state` 让 SQLite 不走状态索引，
        // 而是沿排序键的索引扫描，取够一页就停，首屏耗时与总量无关。只含活动状态的列表很小，走状态索引再排序更快。
        let col = if q.states.iter().any(|s| s.is_terminal()) {
            "+state"
        } else {
            "state"
        };
        wh.push(format!("{col} IN ({marks})"));
        args.extend(
            q.states
                .iter()
                .map(|s| Box::new(s.as_str()) as Box<dyn ToSql>),
        );
    }
    if let Some(text) = q.text.as_deref().filter(|t| !t.is_empty()) {
        wh.push(r"title LIKE ? ESCAPE '\'".into());
        args.push(Box::new(like_pattern(text)));
    }
    let cmp = if q.descending { "<" } else { ">" };
    if let Some(after) = &q.after {
        let c: Cursor = serde_json::from_str(after).map_err(|_| bad_cursor("malformed cursor"))?;
        if c.v != 1 || c.s != q.sort || c.d != q.descending {
            return Err(bad_cursor("cursor does not match the query"));
        }
        if q.sort == TaskSort::Created {
            wh.push(format!("rid {cmp} ?"));
            args.push(Box::new(c.r));
        } else {
            wh.push(format!("({key_col}, rid) {cmp} (?, ?)"));
            match c.k {
                Value::Number(n) => args.push(Box::new(
                    n.as_i64().ok_or_else(|| bad_cursor("bad cursor key"))?,
                )),
                Value::String(s) => args.push(Box::new(s)),
                _ => return Err(bad_cursor("bad cursor key")),
            }
            args.push(Box::new(c.r));
        }
    }
    let dir = if q.descending { "DESC" } else { "ASC" };
    let where_sql = if wh.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", wh.join(" AND "))
    };
    let order = if q.sort == TaskSort::Created {
        format!("rid {dir}")
    } else {
        format!("{key_col} {dir}, rid {dir}")
    };
    let sql = format!(
        "SELECT rid, task_id, state, title, content_kind, source_key, created_at, completed_at,
                total_bytes, done_bytes, final_path, outcome, {SPEC_COLS}, {key_col} AS sort_key
         FROM tasks {where_sql} ORDER BY {order} LIMIT {}",
        q.limit + 1
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| db_err(DB_NAME, &e))?;
    let rows = stmt
        .query_map(params_from_iter(args.iter()), row_to_summary)
        .map_err(|e| db_err(DB_NAME, &e))?;
    let mut items = Vec::with_capacity(q.limit as usize + 1);
    let mut last = None;
    for row in rows {
        let (summary, rid, key) = row.map_err(|e| db_err(DB_NAME, &e))?;
        if items.len() == q.limit as usize {
            // 多取的一条只用来判断是否还有下一页
            let (k, r) = last.take().unwrap_or((Value::Null, 0));
            let cursor = Cursor {
                v: 1,
                s: q.sort,
                d: q.descending,
                k,
                r,
            };
            return Ok(TaskPage {
                items,
                next: Some(serde_json::to_string(&cursor).unwrap_or_default()),
            });
        }
        items.push(summary);
        last = Some((key, rid));
    }
    Ok(TaskPage { items, next: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_escapes() {
        assert_eq!(like_pattern(r"50%_a\b"), r"%50\%\_a\\b%");
    }
}
