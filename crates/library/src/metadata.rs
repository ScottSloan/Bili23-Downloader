//! 元数据的来源（[`MetadataProvider`]）与刷新时媒体库一侧的读写（P6 清单第 5 项）。
//!
//! 刷新的流程在 `bili23-app`：按 [`RefreshItem`] 向来源取元数据，用 [`Library::backfill_meta`] 写回，
//! 再用 [`Library::rewrite_documents`] 更新磁盘上的 NFO 与 JSON。

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use bili23_domain::{
    CheckScope, CoreError, ErrorCode, FileRole, MediaItemId, MediaMeta, SourceKey,
};
use bili23_store::sqlite::rusqlite::{self, params, params_from_iter};

use crate::{
    Changes, GroupRef, Library, Stat, err, hash, i64_of, io_err, join_err, join_rel, load_meta,
    parse_role, stat_file,
};

/// 要刷新的一个条目。
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshItem {
    /// 条目
    pub item_id: MediaItemId,
    /// 来源键；认不出的条目不刷新
    pub key: Option<SourceKey>,
    /// 现有的标题
    pub title: String,
    /// 现有的元数据
    pub meta: MediaMeta,
    /// 所属的组
    pub groups: Vec<String>,
    /// 磁盘上的 NFO 与 JSON
    pub documents: Vec<Document>,
}

/// 磁盘上的一份 NFO 或 JSON。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// 文件
    pub file_id: i64,
    /// 完整路径
    pub path: PathBuf,
    /// 角色：`nfo`、`info_json`、`tvshow_nfo`
    pub role: FileRole,
    /// 本程序写出时内容的哈希；不是本程序写的为 `None`
    written: Option<String>,
}

/// 来源给出的新元数据。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fetched {
    /// 新标题，`None` 表示来源没有给出
    pub title: Option<String>,
    /// 元数据
    pub meta: MediaMeta,
    /// 所属的组
    pub groups: Vec<GroupRef>,
}

/// 生成的 NFO 与 JSON 的内容。
pub type Rendered = BTreeMap<FileRole, String>;

/// 异步返回值。
pub type Fetching<'a, T> = Pin<Box<dyn Future<Output = Result<T, CoreError>> + Send + 'a>>;

/// 元数据的来源。目前只有 B 站；TMDB 等以后作为另外的实现接入。
pub trait MetadataProvider: Send + Sync {
    /// 稳定的标识。
    fn id(&self) -> &'static str;

    /// 条目属于哪一次请求：值相同的条目（同一稿件、同一季）只请求一次。
    ///
    /// # Errors
    ///
    /// 这个条目不能从本来源刷新（`PARSE_UNSUPPORTED`）。
    fn unit(&self, item: &RefreshItem) -> Result<String, CoreError>;

    /// 取一次。`lead` 是这次请求中的任意一个条目。
    fn fetch(&self, lead: RefreshItem) -> Fetching<'_, Box<dyn Answer>>;
}

/// 一次请求的结果。
pub trait Answer: Send + Sync {
    /// 结果里有哪些条目：等待刷新的条目在其中时，不必再单独请求。
    fn keys(&self) -> Vec<SourceKey>;

    /// 某个条目的元数据；结果中没有它（已经下架）时为 `None`。
    fn get(&self, item: &RefreshItem) -> Option<Fetched>;

    /// 某个条目的 NFO 与 JSON。可能要再请求一次（标签）。
    fn render<'a>(&'a self, item: &'a RefreshItem) -> Fetching<'a, Rendered>;
}

/// 重写的结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rewritten {
    /// 已重写的份数
    pub written: u32,
    /// 跳过的
    pub skipped: Vec<PathBuf>,
    /// 没能写入的
    pub failed: Vec<CoreError>,
    /// 磁盘已满，后面的没有再试
    pub stopped: Option<CoreError>,
}

/// 是否是由元数据生成的文件。
pub(crate) const fn is_document(role: &FileRole) -> bool {
    matches!(
        role,
        FileRole::Nfo | FileRole::InfoJson | FileRole::TvshowNfo
    )
}

/// 记下当前内容是本程序写的。
pub(crate) fn mark_written(conn: &rusqlite::Connection, file_id: i64) -> Result<(), CoreError> {
    conn.execute(
        "UPDATE files SET written_hash = quick_hash WHERE file_id = ?1",
        [file_id],
    )
    .map_err(|e| err(&e))?;
    Ok(())
}

fn documents(conn: &rusqlite::Connection, item_id: &str) -> Result<Vec<Document>, CoreError> {
    conn.prepare_cached(
        "SELECT f.file_id, r.path, f.rel_path, f.role, f.written_hash
         FROM files f JOIN roots r ON r.root_id = f.root_id
         WHERE f.role IN ('nfo', 'info_json', 'tvshow_nfo') AND f.file_id IN (
             SELECT l.file_id FROM file_links l JOIN variants v ON v.variant_id = l.variant_id
             WHERE v.item_id = ?1
             UNION
             SELECT l.file_id FROM file_links l JOIN item_groups ig ON ig.group_id = l.group_id
             WHERE ig.item_id = ?1)
         ORDER BY f.file_id",
    )
    .and_then(|mut st| {
        st.query_map([item_id], |r| {
            Ok(Document {
                file_id: r.get(0)?,
                path: join_rel(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?),
                role: parse_role(r.get(3)?),
                written: r.get(4)?,
            })
        })?
        .collect()
    })
    .map_err(|e| err(&e))
}

/// 重写一份（阻塞）。返回新的文件信息；`Ok(None)` 表示内容没有变化。
fn rewrite(path: &Path, text: &str) -> std::io::Result<Option<Stat>> {
    if std::fs::read(path)? == text.as_bytes() {
        return Ok(None);
    }
    // 先写到旁边再替换：中途断电也不会留下半份
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".bili23-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
    stat_file(path).map(Some)
}

impl Library {
    /// 范围内的条目及其 NFO、JSON（`library.refresh` 用），按登记顺序。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn refresh_items(&self, scope: CheckScope) -> Result<Vec<RefreshItem>, CoreError> {
        self.db
            .read(move |c| {
                let (tail, args) = match &scope {
                    CheckScope::All => (String::new(), Vec::new()),
                    CheckScope::Root { root_id } => (
                        "WHERE item_id IN (SELECT v.item_id FROM variants v
                             JOIN file_links l ON l.variant_id = v.variant_id
                             JOIN files f ON f.file_id = l.file_id WHERE f.root_id = ?)"
                            .to_owned(),
                        vec![root_id.to_string()],
                    ),
                    // 用 JSON 传：条目可以有上万个，超过一条语句的参数上限
                    CheckScope::Items { item_ids } => (
                        "WHERE item_id IN (SELECT value FROM json_each(?))".to_owned(),
                        vec![serde_json::to_string(item_ids).unwrap_or_default()],
                    ),
                };
                let rows: Vec<(String, String, String)> = c
                    .prepare(&format!(
                        "SELECT item_id, source_key, title FROM items {tail} ORDER BY rowid"
                    ))
                    .and_then(|mut st| {
                        st.query_map(params_from_iter(args), |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                        })?
                        .collect()
                    })
                    .map_err(|e| err(&e))?;
                let mut out = Vec::with_capacity(rows.len());
                for (id, key, title) in rows {
                    let Ok(item_id) = id.parse() else { continue };
                    let groups = c
                        .prepare_cached(
                            "SELECT g.group_key FROM item_groups ig
                             JOIN groups g ON g.group_id = ig.group_id
                             WHERE ig.item_id = ?1 ORDER BY g.group_id",
                        )
                        .and_then(|mut st| st.query_map([&id], |r| r.get(0))?.collect())
                        .map_err(|e| err(&e))?;
                    out.push(RefreshItem {
                        item_id,
                        key: key.parse().ok(),
                        title,
                        meta: load_meta(c, &id)?.unwrap_or_default(),
                        groups,
                        documents: documents(c, &id)?,
                    });
                }
                Ok(out)
            })
            .await
    }

    /// 用新内容重写磁盘上的 NFO 与 JSON。只重写本程序写出、之后没有改过的；改过的、收编进来的跳过；
    /// 已经不在的不会重新生成。某一份写不进去（没有权限、被占用）时记在 [`Rewritten::failed`]，继续写其余的；
    /// 磁盘已满时停下（[`Rewritten::stopped`]）。
    ///
    /// # Errors
    ///
    /// 写库失败。
    pub async fn rewrite_documents(
        &self,
        jobs: Vec<(Document, String)>,
    ) -> Result<(Rewritten, Changes), CoreError> {
        let (result, stats) = tokio::task::spawn_blocking(move || {
            let mut out = Rewritten::default();
            let mut stats = Vec::new();
            for (doc, text) in jobs {
                // 不在了，或者所在的盘没有接上：不生成新的
                let Ok(now) = hash::quick_hash(&doc.path) else {
                    continue;
                };
                if doc.written.as_ref() != Some(&now) {
                    out.skipped.push(doc.path);
                    continue;
                }
                match rewrite(&doc.path, &text) {
                    Ok(Some(st)) => {
                        out.written += 1;
                        stats.push((doc.file_id, st));
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let e = io_err(&e, &doc.path);
                        out.failed.push(e.clone());
                        if e.code == ErrorCode::DlDiskFull {
                            out.stopped = Some(e);
                            break;
                        }
                    }
                }
            }
            (out, stats)
        })
        .await
        .map_err(|e| join_err(&e))?;
        let mut changes = Changes::default();
        if !stats.is_empty() {
            let now = self.now();
            changes = self
                .db
                .write_tx(move |tx| {
                    let mut ids = Vec::new();
                    for (id, st) in &stats {
                        tx.execute(
                            "UPDATE files SET size = ?2, mtime = ?3, quick_hash = ?4,
                                 written_hash = ?4, full_hash = NULL, state = 'present',
                                 last_checked_at = ?5 WHERE file_id = ?1",
                            params![id, i64_of(st.size), st.mtime, st.quick, now],
                        )
                        .map_err(|e| err(&e))?;
                        ids.push(*id);
                    }
                    Ok(Changes {
                        items: crate::check::items_of_files(tx, &ids)?,
                        ..Changes::default()
                    })
                })
                .await?;
        }
        Ok((result, changes))
    }
}
