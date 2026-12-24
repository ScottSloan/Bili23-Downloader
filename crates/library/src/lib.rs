//! 媒体库（设计草案 03；ADR-004 §2）。
//!
//! P3 实现 L1：`library.db` 中的 `MediaItem` / `Variant` / `FileEntry` 登记、文件状态（存在 / 已变更 / 缺失 / 无法访问）、
//! 根目录与重定位、下载前查重、"打开文件位置"按文件定位（#507）、接管已有文件的识别与登记。
//! 平台相关的能力（卷识别、回收站、在文件管理器中显示）通过 [`ports`] 中的 trait 由 `bili23-app` 注入
//! （P3 清单 Q1），本 crate 不依赖 `bili23-platform`。
//!
//! 文件监听与后台定期检查不在 L1（P3 清单 Q13），只有按需检查与手动全量检查。
//!
//! 与任务的衔接（草案 03 §7）：
//! - 选定码流后、写入第一个字节前，任务调用 [`Library::reserve`] 预留最终基名（产物组冲突检测），失败或取消时
//!   [`Library::release`]；
//! - 任务完成、全部产物落盘后调用 [`Library::register`]，以 `task_id` 为幂等键登记，重复调用不会重复登记；
//! - 查重的两个检查点调用 [`Library::dedup_variants`] 取得现有变体，再用 [`dedup::assess`] / [`dedup::decide`]。

pub mod adopt;
pub mod check;
pub mod dedup;
pub mod hash;
pub mod media_info;
pub mod metadata;
pub mod ops;
pub mod ports;
pub mod schema;
pub mod works;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, FileRole, FileState, FileView, ItemDetail, ItemStatus,
    LibraryListQuery, LibraryPage, LookupEntry, MediaItemId, MediaMeta, RootView, TaskId,
    VariantProfile, VariantSummary, VariantView,
};
use bili23_store::sqlite::rusqlite::{self, OptionalExtension, params, params_from_iter};
use bili23_store::sqlite::{Db, OpenReport, db_err};
use serde::{Deserialize, Serialize};

pub use ports::{Reveal, Trash, VolumeId, VolumeProbe};
pub use schema::DB_NAME;

/// 平台能力（由 app 注入）。
#[derive(Clone)]
pub struct Ports {
    /// 卷识别
    pub volume: Arc<dyn VolumeProbe>,
    /// 回收站
    pub trash: Arc<dyn Trash>,
    /// 在文件管理器中显示
    pub reveal: Arc<dyn Reveal>,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ports").finish_non_exhaustive()
    }
}

/// 参数（草案 03 §11 的默认值）。
#[derive(Debug, Clone)]
pub struct LibraryConfig {
    /// 根目录可达性检查的超时
    pub root_timeout: Duration,
    /// 按需检查的有效期
    pub check_ttl: Duration,
    /// 重定位时的抽样数
    pub relocate_sample: usize,
    /// 重定位通过的比例
    pub relocate_threshold: f64,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            root_timeout: Duration::from_secs(3),
            check_ttl: Duration::from_mins(10),
            relocate_sample: 20,
            relocate_threshold: 0.9,
        }
    }
}

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// 媒体库句柄（可廉价克隆）。
#[derive(Clone)]
pub struct Library {
    pub(crate) db: Db,
    pub(crate) ports: Ports,
    pub(crate) cfg: LibraryConfig,
    pub(crate) clock: Clock,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("db", &self.db)
            .finish_non_exhaustive()
    }
}

/// 一次操作引起的变化（app 据此发事件：`LibraryItemChanged`、`FileStateChanged`、`RootReachabilityChanged`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// 发生变化的条目
    pub items: Vec<MediaItemId>,
    /// 状态变化的文件
    pub files: Vec<(i64, FileState)>,
    /// 可达性变化的根目录
    pub roots: Vec<(i64, bool)>,
}

impl Changes {
    /// 是否没有任何变化。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.files.is_empty() && self.roots.is_empty()
    }
}

/// 条目所属的组（草案 03 §2 `MediaGroup`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupRef {
    /// 组键，例如 `bili:pgc:season:{id}`
    pub group_key: String,
    /// 标题快照
    pub title: String,
    /// 作品级的元数据快照
    #[serde(default)]
    pub meta: MediaMeta,
}

/// 要登记的一个文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegFile {
    /// 完整路径（必须已经落盘）
    pub path: PathBuf,
    /// 角色
    pub role: FileRole,
    /// 组级共享文件（`tvshow.nfo`、海报）所属的组键；为 `None` 时关联到本变体
    pub group_key: Option<String>,
}

/// 任务完成后的登记内容（草案 03 §7）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    /// 任务 ID（幂等键）
    pub task_id: TaskId,
    /// 来源键（规范字符串）
    pub source_key: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 标题快照
    pub title: String,
    /// 所属的组
    pub groups: Vec<GroupRef>,
    /// 元数据快照
    pub meta: MediaMeta,
    /// 实际变体
    pub profile: VariantProfile,
    /// 已嵌入主文件的内容（不作为独立文件登记）
    pub embedded: Vec<String>,
    /// 完成时间（Unix 毫秒）
    pub completed_at_ms: i64,
    /// 下载目录：不在任何已有根目录之下时，以它新建根目录（草案 03 §5.1）
    pub download_root: PathBuf,
    /// 产物
    pub files: Vec<RegFile>,
}

/// 登记的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterOutcome {
    /// 条目
    pub item_id: MediaItemId,
    /// 变体
    pub variant_id: i64,
    /// 这次调用是否新登记了（`false` 表示此前已用同一个 `task_id` 登记过）
    pub created: bool,
}

pub(crate) fn err(e: &rusqlite::Error) -> CoreError {
    db_err(DB_NAME, e)
}

pub(crate) fn not_found(what: &str, id: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorCode::LibNotFound, format!("{what} not found"))
        .with("what", what)
        .with("id", id.to_string())
}

pub(crate) fn io_err(e: &std::io::Error, path: &Path) -> CoreError {
    let code = match e.kind() {
        std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
        std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
            ErrorCode::DlDiskFull
        }
        _ => ErrorCode::IoOther,
    };
    CoreError::new(code, e.to_string()).with("path", path.to_string_lossy().into_owned())
}

pub(crate) fn join_err(e: &tokio::task::JoinError) -> CoreError {
    CoreError::new(ErrorCode::Internal, e.to_string())
}

/// 当前时间（Unix 毫秒）。
pub fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `path` 相对 `root` 的路径，`/` 分隔；不在 `root` 之下时为 `None`。
pub(crate) fn rel_of(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// 根目录路径 + 相对路径 → 完整路径。
pub(crate) fn join_rel(root: &str, rel: &str) -> PathBuf {
    let mut p = PathBuf::from(root);
    for part in rel.split('/') {
        p.push(part);
    }
    p
}

/// 文件的大小、修改时间与快速哈希。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stat {
    pub size: u64,
    pub mtime: i64,
    pub quick: Option<String>,
}

pub(crate) fn mtime_ms(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub(crate) fn stat_file(path: &Path) -> std::io::Result<Stat> {
    let md = std::fs::metadata(path)?;
    Ok(Stat {
        size: md.len(),
        mtime: mtime_ms(&md),
        quick: Some(hash::quick_hash(path)?),
    })
}

pub(crate) fn i64_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

pub(crate) fn u64_of(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// 根目录的行。
#[derive(Debug, Clone)]
pub(crate) struct RootRow {
    pub root_id: i64,
    pub path: String,
    pub volume_id: Option<String>,
    pub volume_mount: Option<String>,
    pub reachable: Option<bool>,
}

/// 根目录所在的卷现在挂在别的位置时，根目录现在的路径（要真的在那里）。阻塞。
fn moved_path(root: &RootRow, mounted: &[VolumeId]) -> Option<String> {
    let id = root.volume_id.as_ref()?;
    let rel = Path::new(&root.path)
        .strip_prefix(root.volume_mount.as_ref()?)
        .ok()?;
    mounted
        .iter()
        .filter(|v| v.id == *id)
        .map(|v| Path::new(&v.mount).join(rel))
        .find(|p| *p != Path::new(&root.path) && p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
}

pub(crate) fn load_roots(conn: &rusqlite::Connection) -> Result<Vec<RootRow>, CoreError> {
    let mut stmt = conn
        .prepare_cached("SELECT root_id, path, volume_id, reachable, volume_mount FROM roots")
        .map_err(|e| err(&e))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(RootRow {
                root_id: r.get(0)?,
                path: r.get(1)?,
                volume_id: r.get(2)?,
                reachable: r.get::<_, Option<i64>>(3)?.map(|v| v != 0),
                volume_mount: r.get(4)?,
            })
        })
        .map_err(|e| err(&e))?;
    rows.collect::<Result<_, _>>().map_err(|e| err(&e))
}

/// 包含 `path` 的根目录中路径最长的那个。
pub(crate) fn root_containing<'a>(roots: &'a [RootRow], path: &Path) -> Option<&'a RootRow> {
    roots
        .iter()
        .filter(|r| path.starts_with(&r.path))
        .max_by_key(|r| r.path.len())
}

/// 取得（必要时新建）包含 `path` 的根目录；新建时以 `new_root` 为根目录路径。
pub(crate) fn ensure_root(
    conn: &rusqlite::Connection,
    path: &Path,
    new_root: &Path,
    volume: Option<&VolumeId>,
) -> Result<(i64, String), CoreError> {
    let roots = load_roots(conn)?;
    if let Some(r) = root_containing(&roots, path) {
        return Ok((r.root_id, r.path.clone()));
    }
    let root_path = new_root.to_string_lossy().into_owned();
    conn.execute(
        "INSERT INTO roots (path, volume_id, volume_mount) VALUES (?1, ?2, ?3)",
        params![root_path, volume.map(|v| &v.id), volume.map(|v| &v.mount)],
    )
    .map_err(|e| err(&e))?;
    Ok((conn.last_insert_rowid(), root_path))
}

/// 查找或新建条目，返回条目 ID。
pub(crate) fn ensure_item(
    conn: &rusqlite::Connection,
    source_key: &str,
    kind: ContentKind,
    title: &str,
    now: i64,
) -> Result<MediaItemId, CoreError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT item_id FROM items WHERE source_key = ?1",
            [source_key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| err(&e))?;
    if let Some(id) = existing {
        return id.parse().map_err(|e: bili23_domain::IdParseError| {
            CoreError::new(ErrorCode::Internal, e.to_string())
        });
    }
    let id = MediaItemId::from_uuid(uuid::Uuid::now_v7());
    conn.execute(
        "INSERT INTO items (item_id, source_key, content_kind, title, first_added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id.to_string(), source_key, kind.as_str(), title, now],
    )
    .map_err(|e| err(&e))?;
    Ok(id)
}

pub(crate) fn ensure_group(conn: &rusqlite::Connection, g: &GroupRef) -> Result<i64, CoreError> {
    conn.execute(
        "INSERT INTO groups (group_key, title) VALUES (?1, ?2)
         ON CONFLICT (group_key) DO UPDATE SET title = excluded.title WHERE excluded.title <> ''",
        params![g.group_key, g.title],
    )
    .map_err(|e| err(&e))?;
    let (id, old): (i64, Option<String>) = conn
        .query_row(
            "SELECT group_id, meta FROM groups WHERE group_key = ?1",
            [&g.group_key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| err(&e))?;
    let meta = parse_meta(old.as_deref()).updated_with(g.meta.clone());
    conn.execute(
        "UPDATE groups SET cover = ?2, uploader = ?3, uploader_uid = ?4, pubtime = ?5, meta = ?6
         WHERE group_id = ?1",
        params![
            id,
            meta.cover,
            meta.uploader,
            i64_of(meta.uploader_uid),
            meta.pubtime,
            serde_json::to_string(&meta).unwrap_or_default()
        ],
    )
    .map_err(|e| err(&e))?;
    Ok(id)
}

pub(crate) fn parse_meta(s: Option<&str>) -> MediaMeta {
    s.and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

/// 条目的元数据快照，没有记录时为 `None`。
pub(crate) fn load_meta(
    conn: &rusqlite::Connection,
    item_id: &str,
) -> Result<Option<MediaMeta>, CoreError> {
    let s: Option<String> = conn
        .prepare_cached("SELECT meta FROM item_meta WHERE item_id = ?1")
        .and_then(|mut st| st.query_row([item_id], |r| r.get(0)).optional())
        .map_err(|e| err(&e))?;
    Ok(s.map(|s| parse_meta(Some(&s))))
}

/// 写入条目的元数据快照：`newer` 中已知的字段覆盖旧值。
pub(crate) fn save_meta(
    conn: &rusqlite::Connection,
    item_id: &str,
    newer: MediaMeta,
    now: i64,
) -> Result<(), CoreError> {
    let meta = load_meta(conn, item_id)?
        .unwrap_or_default()
        .updated_with(newer);
    conn.execute(
        "INSERT INTO item_meta (item_id, meta, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (item_id) DO UPDATE SET meta = excluded.meta, updated_at = excluded.updated_at",
        params![
            item_id,
            serde_json::to_string(&meta).unwrap_or_default(),
            now
        ],
    )
    .map_err(|e| err(&e))?;
    conn.execute(
        "UPDATE items SET cover = ?2, uploader = ?3, uploader_uid = ?4, pubtime = ?5, duration = ?6,
             sort_no = ?7 WHERE item_id = ?1",
        params![
            item_id,
            meta.cover,
            meta.uploader,
            i64_of(meta.uploader_uid),
            meta.pubtime,
            i64_of(meta.duration),
            i64_of(meta.sort_no)
        ],
    )
    .map_err(|e| err(&e))?;
    Ok(())
}

/// 把条目加入各组，并重新选定海报墙上归入的组：合集优先于多P稿件，其余按登记的先后。返回组键 → 组 ID。
pub(crate) fn join_groups(
    conn: &rusqlite::Connection,
    item_id: &str,
    groups: &[GroupRef],
) -> Result<HashMap<String, i64>, CoreError> {
    let mut ids = HashMap::new();
    for g in groups {
        let gid = ensure_group(conn, g)?;
        conn.execute(
            "INSERT OR IGNORE INTO item_groups (item_id, group_id) VALUES (?1, ?2)",
            params![item_id, gid],
        )
        .map_err(|e| err(&e))?;
        ids.insert(g.group_key.clone(), gid);
    }
    if !ids.is_empty() {
        conn.execute(
            "UPDATE items SET primary_group = (
                 SELECT g.group_id FROM item_groups ig JOIN groups g ON g.group_id = ig.group_id
                 WHERE ig.item_id = ?1
                 ORDER BY g.group_key NOT LIKE 'bili:ugc:collection:%', g.group_id LIMIT 1)
             WHERE item_id = ?1",
            [item_id],
        )
        .map_err(|e| err(&e))?;
    }
    Ok(ids)
}

/// 登记或刷新一个文件，返回文件 ID。
pub(crate) fn upsert_file(
    conn: &rusqlite::Connection,
    root_id: i64,
    rel: &str,
    role: &FileRole,
    st: &Stat,
    now: i64,
) -> Result<i64, CoreError> {
    conn.execute(
        "INSERT INTO files (root_id, rel_path, role, size, mtime, quick_hash, state, last_checked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'present', ?7)
         ON CONFLICT (root_id, rel_path) DO UPDATE SET
             size = excluded.size, mtime = excluded.mtime, quick_hash = excluded.quick_hash,
             full_hash = NULL, written_hash = NULL, state = 'present',
             last_checked_at = excluded.last_checked_at",
        params![root_id, rel, role.to_string(), i64_of(st.size), st.mtime, st.quick, now],
    )
    .map_err(|e| err(&e))?;
    conn.query_row(
        "SELECT file_id FROM files WHERE root_id = ?1 AND rel_path = ?2",
        params![root_id, rel],
        |r| r.get(0),
    )
    .map_err(|e| err(&e))
}

fn parse_profile(s: &str) -> VariantProfile {
    serde_json::from_str(s)
        .unwrap_or_else(|_| VariantProfile::of_kind(bili23_domain::VariantKind::Av))
}

fn parse_state(s: &str) -> FileState {
    FileState::from_code(s).unwrap_or(FileState::Unknown)
}

fn parse_role(s: String) -> FileRole {
    FileRole::try_from(s).unwrap_or(FileRole::Main)
}

/// 条目的基本信息。
struct ItemRow {
    item_id: String,
    source_key: String,
    content_kind: String,
    title: String,
    first_added_at: i64,
    group: Option<i64>,
}

/// 读出若干条目的完整明细（变体、文件、组级文件）。
#[allow(clippy::too_many_lines)] // 三段查询（条目、变体与文件、组级文件）再组装，拆开要来回传中间结果
pub(crate) fn load_details(
    conn: &rusqlite::Connection,
    item_ids: &[String],
) -> Result<Vec<ItemDetail>, CoreError> {
    if item_ids.is_empty() {
        return Ok(Vec::new());
    }
    let marks = vec!["?"; item_ids.len()].join(",");
    let roots: HashMap<i64, String> = load_roots(conn)?
        .into_iter()
        .map(|r| (r.root_id, r.path))
        .collect();
    let file_view = |r: &rusqlite::Row<'_>, base: usize| -> rusqlite::Result<FileView> {
        let root_id: i64 = r.get(base + 1)?;
        let rel: String = r.get(base + 2)?;
        Ok(FileView {
            file_id: r.get(base)?,
            root_id,
            path: roots
                .get(&root_id)
                .map(|p| join_rel(p, &rel).to_string_lossy().into_owned())
                .unwrap_or_default(),
            rel_path: rel,
            role: parse_role(r.get(base + 3)?),
            size: u64_of(r.get(base + 4)?),
            state: parse_state(&r.get::<_, String>(base + 5)?),
            last_checked_at_ms: r.get(base + 6)?,
        })
    };
    let mut items: Vec<ItemRow> = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT item_id, source_key, content_kind, title, first_added_at, primary_group FROM items WHERE item_id IN ({marks})"
            ))
            .map_err(|e| err(&e))?;
        stmt.query_map(params_from_iter(item_ids.iter()), |r| {
            Ok(ItemRow {
                item_id: r.get(0)?,
                source_key: r.get(1)?,
                content_kind: r.get(2)?,
                title: r.get(3)?,
                first_added_at: r.get(4)?,
                group: r.get(5)?,
            })
        })
        .map_err(|e| err(&e))?
        .collect::<Result<_, _>>()
        .map_err(|e| err(&e))?
    };
    // 保持调用方给的顺序
    let order: HashMap<&String, usize> = item_ids.iter().enumerate().map(|(i, k)| (k, i)).collect();
    items.sort_by_key(|i| order.get(&i.item_id).copied().unwrap_or(usize::MAX));

    let mut variants: BTreeMap<String, Vec<VariantView>> = BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT v.item_id, v.variant_id, v.profile, v.task_id, v.completed_at, v.embedded,
                        f.file_id, f.root_id, f.rel_path, f.role, f.size, f.state, f.last_checked_at
                 FROM variants v
                 LEFT JOIN file_links l ON l.variant_id = v.variant_id
                 LEFT JOIN files f ON f.file_id = l.file_id
                 WHERE v.item_id IN ({marks})
                 ORDER BY v.completed_at, v.variant_id, f.file_id"
            ))
            .map_err(|e| err(&e))?;
        let mut rows = stmt
            .query(params_from_iter(item_ids.iter()))
            .map_err(|e| err(&e))?;
        while let Some(r) = rows.next().map_err(|e| err(&e))? {
            let item: String = r.get(0).map_err(|e| err(&e))?;
            let vid: i64 = r.get(1).map_err(|e| err(&e))?;
            let list = variants.entry(item).or_default();
            if list.last().is_none_or(|v| v.variant_id != vid) {
                let task: Option<String> = r.get(3).map_err(|e| err(&e))?;
                let embedded: String = r.get(5).map_err(|e| err(&e))?;
                list.push(VariantView {
                    variant_id: vid,
                    profile: parse_profile(&r.get::<_, String>(2).map_err(|e| err(&e))?),
                    task_id: task.and_then(|t| t.parse().ok()),
                    completed_at_ms: r.get(4).map_err(|e| err(&e))?,
                    embedded: serde_json::from_str(&embedded).unwrap_or_default(),
                    status: ItemStatus::Missing,
                    files: Vec::new(),
                });
            }
            if r.get::<_, Option<i64>>(6).map_err(|e| err(&e))?.is_some() {
                let f = file_view(r, 6).map_err(|e| err(&e))?;
                if let Some(v) = list.last_mut() {
                    v.files.push(f);
                }
            }
        }
    }
    let mut group_files: BTreeMap<String, Vec<FileView>> = BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT ig.item_id, f.file_id, f.root_id, f.rel_path, f.role, f.size, f.state, f.last_checked_at
                 FROM item_groups ig
                 JOIN file_links l ON l.group_id = ig.group_id
                 JOIN files f ON f.file_id = l.file_id
                 WHERE ig.item_id IN ({marks})
                 ORDER BY f.file_id"
            ))
            .map_err(|e| err(&e))?;
        let mut rows = stmt
            .query(params_from_iter(item_ids.iter()))
            .map_err(|e| err(&e))?;
        while let Some(r) = rows.next().map_err(|e| err(&e))? {
            let item: String = r.get(0).map_err(|e| err(&e))?;
            group_files
                .entry(item)
                .or_default()
                .push(file_view(r, 1).map_err(|e| err(&e))?);
        }
    }
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let meta = load_meta(conn, &it.item_id)?.unwrap_or_default();
        let mut vs = variants.remove(&it.item_id).unwrap_or_default();
        for v in &mut vs {
            let files: Vec<(FileRole, FileState)> =
                v.files.iter().map(|f| (f.role.clone(), f.state)).collect();
            v.status = dedup::variant_status(v.profile.kind, &files);
        }
        let statuses: Vec<ItemStatus> = vs.iter().map(|v| v.status).collect();
        out.push(ItemDetail {
            work_id: works::work_id(it.group, &it.item_id),
            item_id: it
                .item_id
                .parse()
                .map_err(|e: bili23_domain::IdParseError| {
                    CoreError::new(ErrorCode::Internal, e.to_string())
                })?,
            source_key: it.source_key,
            content_kind: ContentKind::from_code(&it.content_kind).unwrap_or(ContentKind::Ugc),
            title: it.title,
            first_added_at_ms: it.first_added_at,
            status: dedup::item_status(&statuses),
            variants: vs,
            group_files: group_files.remove(&it.item_id).unwrap_or_default(),
            meta,
        });
    }
    Ok(out)
}

/// 稿件级来源键（`bili:ugc:{aid}`）中的 aid。
fn archive_aid(key: &str) -> Option<&str> {
    let aid = key.strip_prefix("bili:ugc:")?;
    (!aid.is_empty() && aid.bytes().all(|b| b.is_ascii_digit())).then_some(aid)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ListCursor {
    v: u8,
    r: i64,
}

impl Library {
    /// 打开（必要时新建并迁移）`library.db`。会阻塞，启动时调用。
    ///
    /// # Errors
    ///
    /// 见 `bili23_store::sqlite::Db::open`。
    pub fn open(
        path: &Path,
        ports: Ports,
        cfg: LibraryConfig,
    ) -> Result<(Self, OpenReport), CoreError> {
        let (db, report) = Db::open(path, &schema::SPEC)?;
        Ok((
            Self {
                db,
                ports,
                cfg,
                clock: Arc::new(system_now_ms),
            },
            report,
        ))
    }

    /// 替换时钟（测试用）。
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    pub(crate) fn now(&self) -> i64 {
        (self.clock)()
    }

    /// 底层的库句柄（备份、关闭）。
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// 每周滚动备份一份，保留 4 份（W8-3）。失败不影响使用，由调用方发通知。
    ///
    /// # Errors
    ///
    /// 备份失败。
    pub fn rolling_backup(&self, dir: &Path) -> Result<Option<PathBuf>, CoreError> {
        self.db
            .rolling_backup(dir, 4, Duration::from_hours(7 * 24), SystemTime::now())
    }

    /// 预留产物组的最终基名（草案 02 §6、草案 03 §7）。
    ///
    /// 依次尝试 `stem`、`stem (1)`、`stem (2)`……：只要组内任何一个产物（`stem` + 某个后缀）在磁盘上已经存在，
    /// 或者同一目录下有其他任务预留了同一个基名，就换下一个。同一个 `task_id` 重复预留时返回原来的结果。
    /// 返回最终基名（不含目录）。
    ///
    /// 同一个来源条目的重复下载由查重处理（跳过、覆盖前先移入回收站、另存为新变体）；到这里时已经决定要写，
    /// 所以磁盘上已有的同名文件一律视为冲突，绝不覆盖（有意差异 D4）。
    ///
    /// # Errors
    ///
    /// 写库失败；尝试 1000 个编号仍然冲突时为 `ARG_INVALID`。
    pub async fn reserve(
        &self,
        task_id: TaskId,
        source_key: &str,
        dir: &Path,
        stem: &str,
        suffixes: Vec<String>,
    ) -> Result<String, CoreError> {
        let source_key = source_key.to_owned();
        let dir_s = dir.to_string_lossy().into_owned();
        let dir = dir.to_path_buf();
        let stem = stem.to_owned();
        let now = self.now();
        self.db
            .write_tx(move |tx| {
                let tid = task_id.to_string();
                if let Some(s) = tx
                    .query_row(
                        "SELECT stem FROM reservations WHERE task_id = ?1",
                        [&tid],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(|e| err(&e))?
                {
                    return Ok(s);
                }
                let taken: HashSet<String> = {
                    let mut stmt = tx
                        .prepare_cached("SELECT stem FROM reservations WHERE dir = ?1")
                        .map_err(|e| err(&e))?;
                    stmt.query_map([&dir_s], |r| r.get(0))
                        .map_err(|e| err(&e))?
                        .collect::<Result<_, _>>()
                        .map_err(|e| err(&e))?
                };
                for n in 0..1000u32 {
                    let cand = if n == 0 {
                        stem.clone()
                    } else {
                        format!("{stem} ({n})")
                    };
                    if taken.contains(&cand)
                        || suffixes
                            .iter()
                            .any(|s| dir.join(format!("{cand}{s}")).symlink_metadata().is_ok())
                    {
                        continue;
                    }
                    tx.execute(
                        "INSERT INTO reservations (task_id, source_key, dir, stem, suffixes, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            tid,
                            source_key,
                            dir_s,
                            cand,
                            serde_json::to_string(&suffixes).unwrap_or_default(),
                            now
                        ],
                    )
                    .map_err(|e| err(&e))?;
                    return Ok(cand);
                }
                Err(CoreError::new(ErrorCode::ArgInvalid, "no free name for product group")
                    .with("dir", dir_s.clone())
                    .with("stem", stem.clone()))
            })
            .await
    }

    /// 释放预留（任务失败、取消或删除时）。没有预留时什么也不做。
    ///
    /// # Errors
    ///
    /// 写库失败。
    pub async fn release(&self, task_id: TaskId) -> Result<(), CoreError> {
        self.db
            .write(move |c| {
                c.execute(
                    "DELETE FROM reservations WHERE task_id = ?1",
                    [task_id.to_string()],
                )
                .map(|_| ())
                .map_err(|e| err(&e))
            })
            .await
    }

    /// 以 `task_id` 为幂等键登记一次成功的交付（草案 03 §7）：条目、变体、各文件（含组级共享文件），并释放预留。
    /// 同一个 `task_id` 再次调用时不重复登记，返回原来的结果（`created == false`）。
    ///
    /// # Errors
    ///
    /// 文件不存在或读不了（`IO_*`）、写库失败。
    #[allow(clippy::too_many_lines)] // 幂等判断 + 条目 / 组 / 变体 / 文件 / 关联在一个事务中完成
    pub async fn register(
        &self,
        reg: Registration,
    ) -> Result<(RegisterOutcome, Changes), CoreError> {
        // 文件信息与卷标识在写线程之外取得
        let files = reg.files.clone();
        let root_dir = reg.download_root.clone();
        let volume = self.ports.volume.clone();
        let (stats, vol) = tokio::task::spawn_blocking(move || {
            let stats: Result<Vec<Stat>, CoreError> = files
                .iter()
                .map(|f| stat_file(&f.path).map_err(|e| io_err(&e, &f.path)))
                .collect();
            (stats, volume.volume_of(&root_dir))
        })
        .await
        .map_err(|e| join_err(&e))?;
        let stats = stats?;
        let now = self.now();
        let (outcome, item) = self
            .db
            .write_tx(move |tx| {
                let tid = reg.task_id.to_string();
                if let Some((vid, item)) = tx
                    .query_row(
                        "SELECT variant_id, item_id FROM variants WHERE task_id = ?1",
                        [&tid],
                        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                    )
                    .optional()
                    .map_err(|e| err(&e))?
                {
                    let item_id: MediaItemId = item.parse().map_err(|e: bili23_domain::IdParseError| {
                        CoreError::new(ErrorCode::Internal, e.to_string())
                    })?;
                    return Ok((
                        RegisterOutcome {
                            item_id,
                            variant_id: vid,
                            created: false,
                        },
                        None,
                    ));
                }
                let item_id = ensure_item(tx, &reg.source_key, reg.content_kind, &reg.title, now)?;
                let group_ids = join_groups(tx, &item_id.to_string(), &reg.groups)?;
                save_meta(tx, &item_id.to_string(), reg.meta.clone(), now)?;
                tx.execute(
                    "INSERT INTO variants (item_id, profile, task_id, completed_at, embedded) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        item_id.to_string(),
                        serde_json::to_string(&reg.profile).unwrap_or_default(),
                        tid,
                        reg.completed_at_ms,
                        serde_json::to_string(&reg.embedded).unwrap_or_default()
                    ],
                )
                .map_err(|e| err(&e))?;
                let vid = tx.last_insert_rowid();
                for (f, st) in reg.files.iter().zip(&stats) {
                    let (root_id, root_path) =
                        ensure_root(tx, &f.path, &reg.download_root, vol.as_ref())?;
                    let rel = rel_of(Path::new(&root_path), &f.path).ok_or_else(|| {
                        CoreError::new(ErrorCode::ArgInvalid, "file is not under its root")
                            .with("path", f.path.to_string_lossy().into_owned())
                    })?;
                    let fid = upsert_file(tx, root_id, &rel, &f.role, st, now)?;
                    if metadata::is_document(&f.role) {
                        metadata::mark_written(tx, fid)?;
                    }
                    match f.group_key.as_ref().and_then(|k| group_ids.get(k)) {
                        Some(gid) => tx.execute(
                            "INSERT OR IGNORE INTO file_links (file_id, group_id) VALUES (?1, ?2)",
                            params![fid, gid],
                        ),
                        None => tx.execute(
                            "INSERT OR IGNORE INTO file_links (file_id, variant_id) VALUES (?1, ?2)",
                            params![fid, vid],
                        ),
                    }
                    .map_err(|e| err(&e))?;
                }
                tx.execute("DELETE FROM reservations WHERE task_id = ?1", [&tid])
                    .map_err(|e| err(&e))?;
                Ok((
                    RegisterOutcome {
                        item_id,
                        variant_id: vid,
                        created: true,
                    },
                    Some(item_id),
                ))
            })
            .await?;
        let changes = Changes {
            items: item.into_iter().collect(),
            ..Changes::default()
        };
        Ok((outcome, changes))
    }

    /// 批量查询来源键的库内状态（`library.lookup`；草案 03 §6.3、§10：1000 个键在 50 ms 以内）。
    /// 结果与输入一一对应。稿件级的键（`bili:ugc:{aid}`）额外给出已完整下载的分P数。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn lookup(&self, keys: Vec<String>) -> Result<Vec<LookupEntry>, CoreError> {
        self.db.read(move |conn| lookup_blocking(conn, &keys)).await
    }

    /// 查重用：条目现有各变体的 profile 与汇总状态（交给 [`dedup::assess`]）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn dedup_variants(
        &self,
        source_key: &str,
    ) -> Result<Vec<(VariantProfile, ItemStatus)>, CoreError> {
        let mut entries = self.lookup(vec![source_key.to_owned()]).await?;
        Ok(entries
            .pop()
            .map(|e| {
                e.variants
                    .into_iter()
                    .map(|v| (v.profile, v.status))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// 条目详情（`library.item`），按条目 ID 或来源键。
    ///
    /// # Errors
    ///
    /// 没有这个条目（`LIB_NOT_FOUND`）、读库失败。
    pub async fn item(&self, id_or_key: &str) -> Result<ItemDetail, CoreError> {
        let key = id_or_key.to_owned();
        self.db
            .read(move |conn| {
                let item_id: Option<String> = conn
                    .query_row(
                        "SELECT item_id FROM items WHERE item_id = ?1 OR source_key = ?1",
                        [&key],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| err(&e))?;
                let id = item_id.ok_or_else(|| not_found("item", &key))?;
                load_details(conn, &[id])?
                    .pop()
                    .ok_or_else(|| not_found("item", &key))
            })
            .await
    }

    /// 条目列表（`library.list`），按首次登记时间从新到旧，键集分页。
    ///
    /// # Errors
    ///
    /// 参数无效（`ARG_INVALID`）、读库失败。
    pub async fn list(&self, q: LibraryListQuery) -> Result<LibraryPage, CoreError> {
        self.fresh_statuses().await?;
        self.db.read(move |conn| list_blocking(conn, &q)).await
    }

    /// 全部根目录（`library.roots.list`）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn roots(&self) -> Result<Vec<RootView>, CoreError> {
        let (mut views, rows) = self
            .db
            .read(|conn| {
                let rows = load_roots(conn)?;
                let mut stmt = conn
                    .prepare(
                        "SELECT r.root_id, r.path, r.label, r.last_reachable_at, r.path_history,
                                (SELECT COUNT(*) FROM files f WHERE f.root_id = r.root_id),
                                r.reachable
                         FROM roots r ORDER BY r.root_id",
                    )
                    .map_err(|e| err(&e))?;
                stmt.query_map([], |r| {
                    let hist: String = r.get(4)?;
                    let hist: Vec<PathHistory> = serde_json::from_str(&hist).unwrap_or_default();
                    Ok(RootView {
                        root_id: r.get(0)?,
                        path: r.get(1)?,
                        label: r.get(2)?,
                        reachable: r.get(6)?,
                        last_reachable_at_ms: r.get(3)?,
                        path_history: hist.into_iter().map(|h| h.path).collect(),
                        file_count: u64_of(r.get(5)?),
                        moved_to: None,
                    })
                })
                .map_err(|e| err(&e))?
                .collect::<Result<Vec<_>, _>>()
                .map(|views| (views, rows))
                .map_err(|e| err(&e))
            })
            .await?;
        let lost: Vec<RootRow> = rows
            .into_iter()
            .filter(|r| r.reachable == Some(false) && r.volume_id.is_some())
            .collect();
        if !lost.is_empty() {
            let volume = self.ports.volume.clone();
            let search = tokio::task::spawn_blocking(move || {
                let mounted = volume.mounted();
                lost.iter()
                    .filter_map(|r| Some((r.root_id, moved_path(r, &mounted)?)))
                    .collect::<HashMap<_, _>>()
            });
            // 找不到或太慢时不提示，不影响列表
            if let Ok(Ok(mut found)) = tokio::time::timeout(self.cfg.root_timeout, search).await {
                for v in &mut views {
                    v.moved_to = found.remove(&v.root_id);
                }
            }
        }
        Ok(views)
    }

    /// 全部根目录的 ID、路径与上次检查时的可达性。比 [`Library::roots`] 轻，供监听使用。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn root_paths(&self) -> Result<Vec<(i64, String, Option<bool>)>, CoreError> {
        Ok(self
            .db
            .read(load_roots)
            .await?
            .into_iter()
            .map(|r| (r.root_id, r.path, r.reachable))
            .collect())
    }

    /// 给根目录起名（`library.roots.rename`）。
    ///
    /// # Errors
    ///
    /// 没有这个根目录（`LIB_NOT_FOUND`）、写库失败。
    pub async fn rename_root(&self, root_id: i64, label: Option<String>) -> Result<(), CoreError> {
        self.db
            .write(move |c| {
                let n = c
                    .execute(
                        "UPDATE roots SET label = ?2 WHERE root_id = ?1",
                        params![root_id, label],
                    )
                    .map_err(|e| err(&e))?;
                if n == 0 {
                    return Err(not_found("root", root_id));
                }
                Ok(())
            })
            .await
    }

    /// 移除没有文件记录的根目录。只删除媒体库里的登记，不碰磁盘上的文件夹；以后下载到那里时会重新登记。
    ///
    /// # Errors
    ///
    /// 没有这个根目录、其中还有文件记录（`ARG_INVALID`）、写库失败。
    pub async fn remove_root(&self, root_id: i64) -> Result<(), CoreError> {
        self.db
            .write(move |c| {
                let files: i64 = c
                    .query_row(
                        "SELECT COUNT(*) FROM files WHERE root_id = ?1",
                        [root_id],
                        |r| r.get(0),
                    )
                    .map_err(|e| err(&e))?;
                if files > 0 {
                    return Err(CoreError::new(
                        ErrorCode::ArgInvalid,
                        "the folder still has files in the library",
                    )
                    .with("field", "root_id")
                    .with("reason", "root_not_empty")
                    .with("files", files));
                }
                let n = c
                    .execute("DELETE FROM roots WHERE root_id = ?1", [root_id])
                    .map_err(|e| err(&e))?;
                if n == 0 {
                    return Err(not_found("root", root_id));
                }
                Ok(())
            })
            .await
    }
}

/// 根目录路径的历史记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PathHistory {
    pub path: String,
    pub at: i64,
    /// 当时所在的卷：撤销时一起恢复，那个位置现在可能是另一块盘
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<VolumeId>,
}

fn lookup_blocking(
    conn: &rusqlite::Connection,
    keys: &[String],
) -> Result<Vec<LookupEntry>, CoreError> {
    let mut by_key: HashMap<String, (String, Vec<VariantSummary>)> = HashMap::new();
    for chunk in keys.chunks(900) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT i.source_key, i.item_id, v.variant_id, v.profile, f.role, f.state
                 FROM items i
                 LEFT JOIN variants v ON v.item_id = i.item_id
                 LEFT JOIN file_links l ON l.variant_id = v.variant_id
                 LEFT JOIN files f ON f.file_id = l.file_id
                 WHERE i.source_key IN ({marks})
                 ORDER BY i.source_key, v.variant_id"
            ))
            .map_err(|e| err(&e))?;
        let mut rows = stmt
            .query(params_from_iter(chunk.iter()))
            .map_err(|e| err(&e))?;
        let mut files: HashMap<i64, Vec<(FileRole, FileState)>> = HashMap::new();
        let mut profiles: HashMap<i64, (String, VariantProfile)> = HashMap::new();
        while let Some(r) = rows.next().map_err(|e| err(&e))? {
            let key: String = r.get(0).map_err(|e| err(&e))?;
            let item: String = r.get(1).map_err(|e| err(&e))?;
            by_key
                .entry(key.clone())
                .or_insert_with(|| (item, Vec::new()));
            let Some(vid) = r.get::<_, Option<i64>>(2).map_err(|e| err(&e))? else {
                continue;
            };
            if let std::collections::hash_map::Entry::Vacant(slot) = profiles.entry(vid) {
                let p: String = r.get(3).map_err(|e| err(&e))?;
                slot.insert((key, parse_profile(&p)));
            }
            if let Some(role) = r.get::<_, Option<String>>(4).map_err(|e| err(&e))? {
                let state: String = r.get(5).map_err(|e| err(&e))?;
                files
                    .entry(vid)
                    .or_default()
                    .push((parse_role(role), parse_state(&state)));
            }
        }
        let mut vids: Vec<i64> = profiles.keys().copied().collect();
        vids.sort_unstable();
        for vid in vids {
            let (key, profile) = profiles.remove(&vid).unwrap_or_else(|| {
                (
                    String::new(),
                    VariantProfile::of_kind(bili23_domain::VariantKind::Av),
                )
            });
            let fs = files.remove(&vid).unwrap_or_default();
            let status = dedup::variant_status(profile.kind, &fs);
            if let Some((_, list)) = by_key.get_mut(&key) {
                list.push(VariantSummary {
                    variant_id: vid,
                    profile,
                    status,
                });
            }
        }
    }
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let mut entry = match by_key.get(key) {
            Some((item, variants)) => LookupEntry {
                source_key: key.clone(),
                item_id: item.parse().ok(),
                status: Some(dedup::item_status(
                    &variants.iter().map(|v| v.status).collect::<Vec<_>>(),
                )),
                variants: variants.clone(),
                parts_complete: None,
            },
            None => LookupEntry {
                source_key: key.clone(),
                item_id: None,
                status: None,
                variants: Vec::new(),
                parts_complete: None,
            },
        };
        if let Some(aid) = archive_aid(key) {
            entry.parts_complete = Some(parts_complete(conn, aid)?);
        }
        out.push(entry);
    }
    Ok(out)
}

fn parts_complete(conn: &rusqlite::Connection, aid: &str) -> Result<u32, CoreError> {
    let keys: Vec<String> = {
        let mut stmt = conn
            .prepare_cached("SELECT source_key FROM items WHERE source_key LIKE ?1")
            .map_err(|e| err(&e))?;
        stmt.query_map([format!("bili:ugc:{aid}:%")], |r| r.get(0))
            .map_err(|e| err(&e))?
            .collect::<Result<_, _>>()
            .map_err(|e| err(&e))?
    };
    if keys.is_empty() {
        return Ok(0);
    }
    let parts = lookup_blocking(conn, &keys)?;
    Ok(u32::try_from(
        parts
            .iter()
            .filter(|e| e.status == Some(ItemStatus::Complete))
            .count(),
    )
    .unwrap_or(u32::MAX))
}

fn list_blocking(
    conn: &rusqlite::Connection,
    q: &LibraryListQuery,
) -> Result<LibraryPage, CoreError> {
    if !(1..=1000).contains(&q.limit) {
        return Err(
            CoreError::new(ErrorCode::ArgInvalid, "limit out of range").with("field", "limit")
        );
    }
    let mut wh = Vec::new();
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(t) = q.text.as_deref().filter(|t| !t.is_empty()) {
        let mut p = String::from("%");
        for c in t.chars() {
            if matches!(c, '\\' | '%' | '_') {
                p.push('\\');
            }
            p.push(c);
        }
        p.push('%');
        wh.push(r"title LIKE ? ESCAPE '\'".to_owned());
        args.push(Box::new(p));
    }
    if let Some(k) = q.content_kind {
        wh.push("content_kind = ?".into());
        args.push(Box::new(k.as_str()));
    }
    if let Some(after) = &q.after {
        let c: ListCursor = serde_json::from_str(after)
            .ok()
            .filter(|c: &ListCursor| c.v == 1)
            .ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "bad cursor").with("field", "after")
            })?;
        wh.push("rid < ?".into());
        args.push(Box::new(c.r));
    }
    let where_sql = if wh.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", wh.join(" AND "))
    };
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT rid, item_id FROM items {where_sql} ORDER BY rid DESC LIMIT {}",
                q.limit + 1
            ))
            .map_err(|e| err(&e))?;
        stmt.query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(|e| err(&e))?
        .collect::<Result<_, _>>()
        .map_err(|e| err(&e))?
    };
    let more = rows.len() > q.limit as usize;
    let page: Vec<(i64, String)> = rows.into_iter().take(q.limit as usize).collect();
    let ids: Vec<String> = page.iter().map(|(_, id)| id.clone()).collect();
    let next = if more {
        page.last().map(|(rid, _)| {
            serde_json::to_string(&ListCursor { v: 1, r: *rid }).unwrap_or_default()
        })
    } else {
        None
    };
    Ok(LibraryPage {
        items: works::list_items(conn, &ids)?,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        let root = Path::new("/a/b");
        assert_eq!(
            rel_of(root, Path::new("/a/b/c/d.mp4")).as_deref(),
            Some("c/d.mp4")
        );
        assert_eq!(rel_of(root, Path::new("/a/x")), None);
        assert_eq!(rel_of(root, root), None);
        assert_eq!(
            join_rel("/a/b", "c/d.mp4"),
            Path::new("/a/b").join("c").join("d.mp4")
        );
        assert_eq!(archive_aid("bili:ugc:123"), Some("123"));
        assert_eq!(archive_aid("bili:ugc:123:4"), None);
        assert_eq!(archive_aid("bili:ugc:"), None);
        assert_eq!(parse_state("bogus"), FileState::Unknown);
        assert!(Changes::default().is_empty());
    }
}
