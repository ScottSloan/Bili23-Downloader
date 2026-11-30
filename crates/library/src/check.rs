//! 文件状态检查（草案 03 §3、§4）。
//!
//! - **先检查根目录**：在阻塞线程池中 stat，设超时（默认 3 秒）。超时或报错时，再看根目录所在的卷：
//!   卷还在、且就是登记时的那个卷 → 根目录可达但目录本身被删了，其下文件判为 Missing；
//!   卷不在（移动盘拔出、网络共享离线、盘符消失）或判断不了 → 整个根目录 Unreachable，跳过其下所有文件；
//! - **按需检查**有有效期（默认 10 分钟），期内不重复检查；`force` 时忽略有效期（手动全量检查）；
//! - 文件：大小与修改时间都与记录一致 → Present；不一致时算快速哈希，一致 → Present 并更新记录
//!   （例如复制后时间戳改变），不一致 → Changed，等用户 [`Library::accept_changed`]；
//! - **完整校验**（BLAKE3）由用户手动发起，可以取消。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bili23_domain::{CheckScope, CoreError, FileState, MediaItemId};
use bili23_store::sqlite::rusqlite::{self, params, params_from_iter};
use tokio_util::sync::CancellationToken;

use crate::{
    Changes, Library, RootRow, Stat, err, i64_of, join_err, join_rel, load_roots, mtime_ms,
    stat_file, u64_of,
};

/// 进度回调：`(done, total)`。
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

/// 一个文件的记录。
#[derive(Debug, Clone)]
pub(crate) struct FileRec {
    pub file_id: i64,
    pub root_id: i64,
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    pub quick: Option<String>,
    pub full: Option<String>,
    pub state: FileState,
    pub last_checked_at: Option<i64>,
}

fn scope_sql(scope: &CheckScope) -> (String, Vec<String>) {
    match scope {
        CheckScope::All => (String::new(), Vec::new()),
        CheckScope::Root { root_id } => ("WHERE f.root_id = ?".into(), vec![root_id.to_string()]),
        CheckScope::Items { item_ids } => {
            let ids: Vec<String> = item_ids.iter().map(ToString::to_string).collect();
            let marks = vec!["?"; ids.len().max(1)].join(",");
            let mut args = ids.clone();
            args.extend(ids);
            (
                format!(
                    "WHERE f.file_id IN (
                        SELECT l.file_id FROM file_links l JOIN variants v ON v.variant_id = l.variant_id
                        WHERE v.item_id IN ({marks})
                        UNION
                        SELECT l.file_id FROM file_links l JOIN item_groups ig ON ig.group_id = l.group_id
                        WHERE ig.item_id IN ({marks}))"
                ),
                if args.is_empty() { vec![String::new(), String::new()] } else { args },
            )
        }
    }
}

pub(crate) fn load_files(
    conn: &rusqlite::Connection,
    scope: &CheckScope,
) -> Result<Vec<FileRec>, CoreError> {
    let (wh, args) = scope_sql(scope);
    let mut stmt = conn
        .prepare(&format!(
            "SELECT f.file_id, f.root_id, f.rel_path, f.size, f.mtime, f.quick_hash, f.full_hash, f.state, f.last_checked_at
             FROM files f {wh} ORDER BY f.file_id"
        ))
        .map_err(|e| err(&e))?;
    stmt.query_map(params_from_iter(args.iter()), |r| {
        Ok(FileRec {
            file_id: r.get(0)?,
            root_id: r.get(1)?,
            rel: r.get(2)?,
            size: u64_of(r.get(3)?),
            mtime: r.get(4)?,
            quick: r.get(5)?,
            full: r.get(6)?,
            state: FileState::from_code(&r.get::<_, String>(7)?).unwrap_or(FileState::Unknown),
            last_checked_at: r.get(8)?,
        })
    })
    .map_err(|e| err(&e))?
    .collect::<Result<_, _>>()
    .map_err(|e| err(&e))
}

/// 关联到这些文件的条目。
pub(crate) fn items_of_files(
    conn: &rusqlite::Connection,
    file_ids: &[i64],
) -> Result<Vec<MediaItemId>, CoreError> {
    let mut out = BTreeSet::new();
    for chunk in file_ids.chunks(400) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT v.item_id FROM file_links l JOIN variants v ON v.variant_id = l.variant_id WHERE l.file_id IN ({marks})
                 UNION
                 SELECT ig.item_id FROM file_links l JOIN item_groups ig ON ig.group_id = l.group_id WHERE l.file_id IN ({marks})"
            ))
            .map_err(|e| err(&e))?;
        let args: Vec<i64> = chunk.iter().chain(chunk.iter()).copied().collect();
        let rows = stmt
            .query_map(params_from_iter(args.iter()), |r| r.get::<_, String>(0))
            .map_err(|e| err(&e))?;
        for r in rows {
            if let Ok(id) = r.map_err(|e| err(&e))?.parse() {
                out.insert(id);
            }
        }
    }
    Ok(out.into_iter().collect())
}

/// 检查一个文件（阻塞）。返回新状态，以及需要写回的新大小、修改时间、快速哈希（快速哈希一致时）。
pub(crate) fn check_file(path: &Path, rec: &FileRec) -> (FileState, Option<Stat>) {
    let md = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (FileState::Missing, None),
        // 权限不足、IO 错误：位置当前不可用，不算缺失
        Err(_) => return (FileState::Unreachable, None),
    };
    if md.is_dir() {
        return (FileState::Missing, None);
    }
    let mtime = mtime_ms(&md);
    if md.len() == rec.size && mtime == rec.mtime {
        return (FileState::Present, None);
    }
    match crate::hash::quick_hash(path) {
        Ok(q) if rec.quick.as_deref() == Some(q.as_str()) => (
            FileState::Present,
            Some(Stat {
                size: md.len(),
                mtime,
                quick: Some(q),
            }),
        ),
        Ok(_) => (FileState::Changed, None),
        Err(_) => (FileState::Unreachable, None),
    }
}

impl Library {
    /// 根目录是否可达（见模块说明）。
    pub(crate) async fn root_reachable(&self, root: &RootRow) -> bool {
        let path = PathBuf::from(&root.path);
        let timeout = self.cfg.root_timeout;
        let p = path.clone();
        let stat = tokio::time::timeout(
            timeout,
            tokio::task::spawn_blocking(move || std::fs::metadata(&p)),
        )
        .await;
        match stat {
            Ok(Ok(Ok(md))) => md.is_dir(),
            Ok(Ok(Err(e))) if e.kind() == std::io::ErrorKind::NotFound => {
                let Some(expected) = root.volume_id.clone() else {
                    return false;
                };
                let volume = self.ports.volume.clone();
                let probe = tokio::time::timeout(
                    timeout,
                    tokio::task::spawn_blocking(move || volume.volume_of(&path)),
                )
                .await;
                matches!(probe, Ok(Ok(Some(v))) if v.id == expected)
            }
            _ => false,
        }
    }

    /// 检查文件状态（`library.check`）。`force` 为假时跳过有效期内已检查过的文件。
    ///
    /// # Errors
    ///
    /// 读写库失败。被取消时返回已经完成的那部分变化。
    pub async fn check(
        &self,
        scope: CheckScope,
        force: bool,
        cancel: &CancellationToken,
        progress: Progress<'_>,
    ) -> Result<Changes, CoreError> {
        let now = self.now();
        let ttl = i64::try_from(self.cfg.check_ttl.as_millis()).unwrap_or(i64::MAX);
        let (files, roots) = self
            .db
            .read(move |c| Ok((load_files(c, &scope)?, load_roots(c)?)))
            .await?;
        let due: Vec<FileRec> = files
            .into_iter()
            .filter(|f| {
                force
                    || f.state == FileState::Unknown
                    || f.last_checked_at.is_none_or(|t| now - t >= ttl)
            })
            .collect();
        let total = due.len() as u64;
        let mut by_root: BTreeMap<i64, Vec<FileRec>> = BTreeMap::new();
        for f in due {
            by_root.entry(f.root_id).or_default().push(f);
        }
        let mut results: Vec<(FileRec, FileState, Option<Stat>)> = Vec::new();
        let mut root_results: Vec<(i64, bool, bool)> = Vec::new();
        let mut done = 0u64;
        for (root_id, recs) in by_root {
            if cancel.is_cancelled() {
                break;
            }
            let Some(root) = roots.iter().find(|r| r.root_id == root_id).cloned() else {
                continue;
            };
            let reachable = self.root_reachable(&root).await;
            root_results.push((root_id, reachable, root.reachable != Some(reachable)));
            if reachable {
                let tok = cancel.clone();
                let root_path = root.path.clone();
                let checked = tokio::task::spawn_blocking(move || {
                    let mut out = Vec::new();
                    for rec in recs {
                        if tok.is_cancelled() {
                            break;
                        }
                        let (state, stat) = check_file(&join_rel(&root_path, &rec.rel), &rec);
                        out.push((rec, state, stat));
                    }
                    out
                })
                .await
                .map_err(|e| join_err(&e))?;
                done += checked.len() as u64;
                results.extend(checked);
            } else {
                done += recs.len() as u64;
                results.extend(recs.into_iter().map(|r| (r, FileState::Unreachable, None)));
            }
            progress(done, total);
        }
        self.apply_results(results, root_results, now).await
    }

    async fn apply_results(
        &self,
        results: Vec<(FileRec, FileState, Option<Stat>)>,
        roots: Vec<(i64, bool, bool)>,
        now: i64,
    ) -> Result<Changes, CoreError> {
        self.db
            .write_tx(move |tx| {
                let mut changed_files = Vec::new();
                for (rec, state, stat) in &results {
                    match stat {
                        Some(st) => tx.execute(
                            "UPDATE files SET state = ?2, last_checked_at = ?3, size = ?4, mtime = ?5, quick_hash = ?6
                             WHERE file_id = ?1",
                            params![rec.file_id, state.as_str(), now, i64_of(st.size), st.mtime, st.quick],
                        ),
                        None => tx.execute(
                            "UPDATE files SET state = ?2, last_checked_at = ?3 WHERE file_id = ?1",
                            params![rec.file_id, state.as_str(), now],
                        ),
                    }
                    .map_err(|e| err(&e))?;
                    if *state != rec.state {
                        changed_files.push((rec.file_id, *state));
                    }
                }
                let mut changed_roots = Vec::new();
                for (root_id, reachable, flipped) in &roots {
                    tx.execute(
                        "UPDATE roots SET reachable = ?2,
                             last_reachable_at = CASE WHEN ?2 = 1 THEN ?3 ELSE last_reachable_at END
                         WHERE root_id = ?1",
                        params![root_id, i64::from(*reachable), now],
                    )
                    .map_err(|e| err(&e))?;
                    if *flipped {
                        changed_roots.push((*root_id, *reachable));
                    }
                }
                let ids: Vec<i64> = changed_files.iter().map(|(id, _)| *id).collect();
                Ok(Changes {
                    items: items_of_files(tx, &ids)?,
                    files: changed_files,
                    roots: changed_roots,
                })
            })
            .await
    }

    /// 完整校验（`library.verify_full`，BLAKE3）：第一次校验时记下哈希；之后与记录不同则判为 Changed。
    /// 只校验可达根目录下、当前存在的文件。
    ///
    /// # Errors
    ///
    /// 读写库失败。被取消时返回已经完成的那部分变化。
    pub async fn verify_full(
        &self,
        scope: CheckScope,
        cancel: &CancellationToken,
        progress: Progress<'_>,
    ) -> Result<Changes, CoreError> {
        let now = self.now();
        let (files, roots) = self
            .db
            .read(move |c| Ok((load_files(c, &scope)?, load_roots(c)?)))
            .await?;
        let total = files.len() as u64;
        let mut done = 0u64;
        let mut results = Vec::new();
        let mut root_results = Vec::new();
        let mut hashes: Vec<(i64, String)> = Vec::new();
        let mut by_root: BTreeMap<i64, Vec<FileRec>> = BTreeMap::new();
        for f in files {
            by_root.entry(f.root_id).or_default().push(f);
        }
        for (root_id, recs) in by_root {
            let Some(root) = roots.iter().find(|r| r.root_id == root_id).cloned() else {
                continue;
            };
            let reachable = self.root_reachable(&root).await;
            root_results.push((root_id, reachable, root.reachable != Some(reachable)));
            if !reachable {
                done += recs.len() as u64;
                results.extend(recs.into_iter().map(|r| (r, FileState::Unreachable, None)));
                progress(done, total);
                continue;
            }
            for rec in recs {
                if cancel.is_cancelled() {
                    return self.apply_results(results, root_results, now).await;
                }
                let path = join_rel(&root.path, &rec.rel);
                let tok = cancel.clone();
                let r = rec.clone();
                let (state, hash) = tokio::task::spawn_blocking(move || {
                    let (state, _) = check_file(&path, &r);
                    if state == FileState::Missing || state == FileState::Unreachable {
                        return (state, None);
                    }
                    match crate::hash::full_hash(&path, &tok) {
                        Ok(Some(h)) => {
                            let st = if r.full.as_deref().is_some_and(|old| old != h) {
                                FileState::Changed
                            } else {
                                state
                            };
                            (st, Some(h))
                        }
                        Ok(None) => (state, None),
                        Err(_) => (FileState::Unreachable, None),
                    }
                })
                .await
                .map_err(|e| join_err(&e))?;
                if let Some(h) = hash
                    && rec.full.is_none()
                {
                    hashes.push((rec.file_id, h));
                }
                results.push((rec, state, None));
                done += 1;
                progress(done, total);
            }
        }
        self.db
            .write(move |c| {
                for (id, h) in &hashes {
                    c.execute(
                        "UPDATE files SET full_hash = ?2 WHERE file_id = ?1",
                        params![id, h],
                    )
                    .map_err(|e| err(&e))?;
                }
                Ok(())
            })
            .await?;
        self.apply_results(results, root_results, now).await
    }

    /// 接受"已变更"文件的新状态（`library.accept_changed`）：按文件当前的大小、修改时间、快速哈希更新记录，
    /// 清除完整哈希，状态改回 Present。文件已经不存在的报 `IO_NOT_FOUND`。
    ///
    /// # Errors
    ///
    /// 文件不在库中（`LIB_NOT_FOUND`）、读不了文件、写库失败。
    pub async fn accept_changed(&self, file_ids: Vec<i64>) -> Result<Changes, CoreError> {
        let ids = file_ids.clone();
        let paths: Vec<(i64, PathBuf)> = self
            .db
            .read(move |c| {
                let roots = load_roots(c)?;
                let mut out = Vec::new();
                for id in &ids {
                    let (root_id, rel): (i64, String) = c
                        .query_row(
                            "SELECT root_id, rel_path FROM files WHERE file_id = ?1",
                            [id],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .map_err(|_| crate::not_found("file", id))?;
                    let root = roots
                        .iter()
                        .find(|r| r.root_id == root_id)
                        .ok_or_else(|| crate::not_found("root", root_id))?;
                    out.push((*id, join_rel(&root.path, &rel)));
                }
                Ok(out)
            })
            .await?;
        let stats = tokio::task::spawn_blocking(move || {
            paths
                .into_iter()
                .map(|(id, p)| {
                    stat_file(&p)
                        .map(|s| (id, s))
                        .map_err(|e| crate::io_err(&e, &p))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|e| join_err(&e))??;
        let now = self.now();
        self.db
            .write_tx(move |tx| {
                for (id, st) in &stats {
                    tx.execute(
                        "UPDATE files SET size = ?2, mtime = ?3, quick_hash = ?4, full_hash = NULL,
                             state = 'present', last_checked_at = ?5 WHERE file_id = ?1",
                        params![id, i64_of(st.size), st.mtime, st.quick, now],
                    )
                    .map_err(|e| err(&e))?;
                }
                Ok(Changes {
                    items: items_of_files(tx, &file_ids)?,
                    files: file_ids
                        .iter()
                        .map(|id| (*id, FileState::Present))
                        .collect(),
                    roots: Vec::new(),
                })
            })
            .await
    }
}
