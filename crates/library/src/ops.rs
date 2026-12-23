//! 根目录重定位、查找移动过的文件、删除记录、打开文件位置（草案 03 §5、§8）。

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use bili23_domain::{
    CheckScope, CoreError, ErrorCode, FileState, MediaItemId, RelocateReport, RemoveFiles,
};
pub use bili23_domain::{FindMovedReport, RemoveReport, RevealOutcome, RevealTarget};
use bili23_store::sqlite::rusqlite::{OptionalExtension, params};
use tokio_util::sync::CancellationToken;

use crate::check::{FileRec, Progress, items_of_files, load_files};
use crate::{
    Changes, Library, PathHistory, err, i64_of, io_err, join_err, join_rel, load_roots, mtime_ms,
    not_found, rel_of, root_containing,
};

/// 均匀抽样：从 `n` 个中取不超过 `k` 个下标。
fn sample_indices(n: usize, k: usize) -> Vec<usize> {
    if n <= k {
        return (0..n).collect();
    }
    (0..k).map(|i| i * n / k).collect()
}

impl Library {
    async fn root_files(&self, root_id: i64) -> Result<(String, Vec<FileRec>), CoreError> {
        self.db
            .read(move |c| {
                let path: String = c
                    .query_row(
                        "SELECT path FROM roots WHERE root_id = ?1",
                        [root_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| err(&e))?
                    .ok_or_else(|| not_found("root", root_id))?;
                Ok((path, load_files(c, &CheckScope::Root { root_id })?))
            })
            .await
    }

    /// 重定位第一阶段（`library.relocate_root`）：抽样检查文件在新路径下是否存在、大小与快速哈希是否一致。
    /// 不修改任何记录。
    ///
    /// # Errors
    ///
    /// 没有这个根目录、读库失败。
    pub async fn relocate_preview(
        &self,
        root_id: i64,
        new_path: &Path,
    ) -> Result<RelocateReport, CoreError> {
        let (_, files) = self.root_files(root_id).await?;
        let new_path = new_path.to_path_buf();
        let k = self.cfg.relocate_sample;
        let threshold = self.cfg.relocate_threshold;
        tokio::task::spawn_blocking(move || {
            let picks = sample_indices(files.len(), k);
            let mut matched = 0u32;
            let mut mismatches = Vec::new();
            for i in &picks {
                let f = &files[*i];
                let p = join_rel(&new_path.to_string_lossy(), &f.rel);
                let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() == f.size)
                    && f.quick
                        .as_deref()
                        .is_none_or(|q| crate::hash::quick_hash(&p).is_ok_and(|h| h == q));
                if ok {
                    matched += 1;
                } else if mismatches.len() < 20 {
                    mismatches.push(f.rel.clone());
                }
            }
            let sampled = u32::try_from(picks.len()).unwrap_or(u32::MAX);
            RelocateReport {
                root_id,
                new_path: new_path.to_string_lossy().into_owned(),
                sampled,
                matched,
                passed: sampled == 0 || f64::from(matched) >= f64::from(sampled) * threshold,
                mismatches,
            }
        })
        .await
        .map_err(|e| join_err(&e))
    }

    async fn set_root_path(
        &self,
        root_id: i64,
        new: String,
        history: Vec<PathHistory>,
        known: Option<crate::VolumeId>,
    ) -> Result<Changes, CoreError> {
        let vol = if known.is_some() {
            known
        } else {
            let volume = self.ports.volume.clone();
            let np = PathBuf::from(&new);
            tokio::task::spawn_blocking(move || volume.volume_of(&np))
                .await
                .map_err(|e| join_err(&e))?
        };
        self.db
            .write_tx(move |tx| {
                tx.execute(
                    "UPDATE roots SET path = ?2, path_history = ?3, volume_id = ?4, volume_mount = ?5, reachable = NULL
                     WHERE root_id = ?1",
                    params![
                        root_id,
                        new,
                        serde_json::to_string(&history).unwrap_or_default(),
                        vol.as_ref().map(|v| &v.id),
                        vol.as_ref().map(|v| &v.mount)
                    ],
                )
                .map_err(|e| {
                    if matches!(e, bili23_store::sqlite::rusqlite::Error::SqliteFailure(ref f, _) if f.code == bili23_store::sqlite::rusqlite::ErrorCode::ConstraintViolation) {
                        CoreError::new(ErrorCode::ArgInvalid, "another root already uses this path")
                            .with("path", new.clone())
                    } else {
                        err(&e)
                    }
                })?;
                // 提交后按需重新检查
                tx.execute(
                    "UPDATE files SET state = 'unknown', last_checked_at = NULL WHERE root_id = ?1",
                    [root_id],
                )
                .map_err(|e| err(&e))?;
                let ids: Vec<i64> = {
                    let mut stmt = tx
                        .prepare("SELECT file_id FROM files WHERE root_id = ?1")
                        .map_err(|e| err(&e))?;
                    stmt.query_map([root_id], |r| r.get(0))
                        .map_err(|e| err(&e))?
                        .collect::<Result<_, _>>()
                        .map_err(|e| err(&e))?
                };
                Ok(Changes {
                    items: items_of_files(tx, &ids)?,
                    files: ids.iter().map(|id| (*id, FileState::Unknown)).collect(),
                    roots: Vec::new(),
                })
            })
            .await
    }

    /// 当前的路径与所在的卷，以及之前的记录。
    async fn history(&self, root_id: i64) -> Result<(PathHistory, Vec<PathHistory>), CoreError> {
        let at = self.now();
        self.db
            .read(move |c| {
                let (current, hist): (PathHistory, String) = c
                    .query_row(
                        "SELECT path, path_history, volume_id, volume_mount FROM roots WHERE root_id = ?1",
                        [root_id],
                        |r| {
                            let volume = r
                                .get::<_, Option<String>>(2)?
                                .zip(r.get::<_, Option<String>>(3)?)
                                .map(|(id, mount)| crate::VolumeId { id, mount });
                            let path = r.get(0)?;
                            Ok((PathHistory { path, at, volume }, r.get(1)?))
                        },
                    )
                    .optional()
                    .map_err(|e| err(&e))?
                    .ok_or_else(|| not_found("root", root_id))?;
                Ok((current, serde_json::from_str(&hist).unwrap_or_default()))
            })
            .await
    }

    /// 重定位第二阶段：提交。会再抽样验证一次；没有达到阈值时报 `LIB_RELOCATE_MISMATCH`，除非 `force`。
    /// 只修改根目录的路径，旧路径记入历史（可以撤销）；之后该根目录下的文件按需重新检查。
    ///
    /// # Errors
    ///
    /// 验证没通过、新路径已被其他根目录使用（`ARG_INVALID`）、写库失败。
    pub async fn relocate_commit(
        &self,
        root_id: i64,
        new_path: &Path,
        force: bool,
    ) -> Result<Changes, CoreError> {
        let report = self.relocate_preview(root_id, new_path).await?;
        if !report.passed && !force {
            return Err(CoreError::new(
                ErrorCode::LibRelocateMismatch,
                "sample verification failed",
            )
            .with("matched", report.matched)
            .with("sampled", report.sampled));
        }
        let (old, mut hist) = self.history(root_id).await?;
        hist.push(old);
        self.set_root_path(root_id, new_path.to_string_lossy().into_owned(), hist, None)
            .await
    }

    /// 撤销上一次重定位（`library.undo_relocate`）。
    ///
    /// # Errors
    ///
    /// 没有可以撤销的记录（`ARG_INVALID`）、写库失败。
    pub async fn undo_relocate(&self, root_id: i64) -> Result<Changes, CoreError> {
        let (_, mut hist) = self.history(root_id).await?;
        let prev = hist.pop().ok_or_else(|| {
            CoreError::new(ErrorCode::ArgInvalid, "nothing to undo").with("root_id", root_id)
        })?;
        self.set_root_path(root_id, prev.path, hist, prev.volume)
            .await
    }

    /// 在 `search_dir` 中查找状态为 Missing 的文件（`library.find_moved`）：按"大小 + 快速哈希"匹配，
    /// 同时参考文件名主干。找到后更新根目录与相对路径；不在任何根目录之下时以 `search_dir` 新建根目录。
    ///
    /// # Errors
    ///
    /// 读写库失败。
    #[allow(clippy::too_many_lines)] // 建索引、匹配、写回是一条顺序流程
    pub async fn find_moved(
        &self,
        scope: CheckScope,
        search_dir: &Path,
        cancel: &CancellationToken,
        progress: Progress<'_>,
    ) -> Result<(FindMovedReport, Changes), CoreError> {
        let missing: Vec<FileRec> = self
            .db
            .read(move |c| load_files(c, &scope))
            .await?
            .into_iter()
            .filter(|f| f.state == FileState::Missing)
            .collect();
        let dir = search_dir.to_path_buf();
        let tok = cancel.clone();
        let targets = missing.clone();
        // 遍历目录建立"大小 → 路径"的索引，只对大小命中的文件算快速哈希
        let matches: Vec<(FileRec, PathBuf, crate::Stat)> =
            tokio::task::spawn_blocking(move || {
                let mut by_size: HashMap<u64, Vec<&FileRec>> = HashMap::new();
                for t in &targets {
                    by_size.entry(t.size).or_default().push(t);
                }
                let mut found = Vec::new();
                let mut taken = BTreeSet::new();
                let mut stack = vec![dir];
                while let Some(d) = stack.pop() {
                    if tok.is_cancelled() {
                        break;
                    }
                    let Ok(rd) = std::fs::read_dir(&d) else {
                        continue;
                    };
                    for entry in rd.flatten() {
                        let Ok(ft) = entry.file_type() else { continue };
                        let p = entry.path();
                        if ft.is_dir() {
                            stack.push(p);
                            continue;
                        }
                        if !ft.is_file() {
                            continue;
                        }
                        let Ok(md) = entry.metadata() else { continue };
                        let Some(cands) = by_size.get(&md.len()) else {
                            continue;
                        };
                        let Ok(q) = crate::hash::quick_hash(&p) else {
                            continue;
                        };
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let hits: Vec<&&FileRec> = cands
                            .iter()
                            .filter(|c| {
                                !taken.contains(&c.file_id)
                                    && c.quick.as_deref() == Some(q.as_str())
                            })
                            .collect();
                        // 同样内容的多个记录：优先文件名相同的
                        let pick = hits
                            .iter()
                            .find(|c| c.rel.rsplit('/').next() == Some(name.as_str()))
                            .or_else(|| hits.first());
                        if let Some(c) = pick {
                            taken.insert(c.file_id);
                            found.push((
                                (**c).clone(),
                                p.clone(),
                                crate::Stat {
                                    size: md.len(),
                                    mtime: mtime_ms(&md),
                                    quick: Some(q),
                                },
                            ));
                        }
                    }
                }
                found
            })
            .await
            .map_err(|e| join_err(&e))?;
        progress(matches.len() as u64, missing.len() as u64);
        let volume = self.ports.volume.clone();
        let sd = search_dir.to_path_buf();
        let vol = tokio::task::spawn_blocking(move || volume.volume_of(&sd))
            .await
            .map_err(|e| join_err(&e))?;
        let search_dir = search_dir.to_path_buf();
        let now = self.now();
        let total_missing = missing.len();
        self.db
            .write_tx(move |tx| {
                let mut report = FindMovedReport::default();
                let mut ids = Vec::new();
                for (rec, path, st) in &matches {
                    let (root_id, root_path) = crate::ensure_root(tx, path, &search_dir, vol.as_ref())?;
                    let Some(rel) = rel_of(Path::new(&root_path), path) else { continue };
                    let n = tx
                        .execute(
                            "UPDATE OR IGNORE files SET root_id = ?2, rel_path = ?3, size = ?4, mtime = ?5,
                                 quick_hash = ?6, state = 'present', last_checked_at = ?7
                             WHERE file_id = ?1",
                            params![rec.file_id, root_id, rel, i64_of(st.size), st.mtime, st.quick, now],
                        )
                        .map_err(|e| err(&e))?;
                    if n > 0 {
                        report.found.push((rec.file_id, path.to_string_lossy().into_owned()));
                        ids.push(rec.file_id);
                    }
                }
                report.still_missing = u32::try_from(total_missing - report.found.len()).unwrap_or(0);
                let changes = Changes {
                    items: items_of_files(tx, &ids)?,
                    files: ids.iter().map(|id| (*id, FileState::Present)).collect(),
                    roots: Vec::new(),
                };
                Ok((report, changes))
            })
            .await
    }

    /// 删除条目记录（`library.remove_records`，草案 03 §8）。默认只删记录；`Trash` 时先把文件移入回收站，
    /// **失败不降级为永久删除**，该条目的记录保留并报告原因；`Permanent` 时直接删除文件。
    /// 共享文件（还被其他条目的变体或组使用）一律保留。
    ///
    /// # Errors
    ///
    /// 读写库失败（单个条目的文件删除失败体现在结果的 `failed` 中）。
    #[allow(clippy::too_many_lines)] // 逐条目：找出可删文件 → 删文件 → 删记录，拆开反而难读
    pub async fn remove_records(
        &self,
        item_ids: Vec<MediaItemId>,
        files: RemoveFiles,
    ) -> Result<(RemoveReport, Changes), CoreError> {
        let mut report = RemoveReport::default();
        let removing: BTreeSet<String> = item_ids.iter().map(ToString::to_string).collect();
        for item in item_ids {
            let id = item.to_string();
            let removing = removing.clone();
            // 本条目独占的文件、共享而保留的文件
            let (own, shared): (Vec<(i64, PathBuf)>, Vec<PathBuf>) = self
                .db
                .read(move |c| {
                    let roots = load_roots(c)?;
                    let path_of = |root_id: i64, rel: &str| {
                        roots
                            .iter()
                            .find(|r| r.root_id == root_id)
                            .map(|r| join_rel(&r.path, rel))
                    };
                    let exists: bool = c
                        .query_row("SELECT 1 FROM items WHERE item_id = ?1", [&id], |_| Ok(()))
                        .optional()
                        .map_err(|e| err(&e))?
                        .is_some();
                    if !exists {
                        return Err(not_found("item", &id));
                    }
                    let mut stmt = c
                        .prepare(
                            "SELECT DISTINCT f.file_id, f.root_id, f.rel_path FROM files f
                             JOIN file_links l ON l.file_id = f.file_id
                             LEFT JOIN variants v ON v.variant_id = l.variant_id
                             LEFT JOIN item_groups ig ON ig.group_id = l.group_id
                             WHERE v.item_id = ?1 OR ig.item_id = ?1",
                        )
                        .map_err(|e| err(&e))?;
                    let candidates: Vec<(i64, i64, String)> = stmt
                        .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|e| err(&e))?
                        .collect::<Result<_, _>>()
                        .map_err(|e| err(&e))?;
                    let mut own = Vec::new();
                    let mut shared = Vec::new();
                    for (fid, root_id, rel) in candidates {
                        // 这个文件的使用者：变体所属条目、组内的全部条目
                        let mut users_stmt = c
                            .prepare_cached(
                                "SELECT v.item_id FROM file_links l JOIN variants v ON v.variant_id = l.variant_id WHERE l.file_id = ?1
                                 UNION
                                 SELECT ig.item_id FROM file_links l JOIN item_groups ig ON ig.group_id = l.group_id WHERE l.file_id = ?1",
                            )
                            .map_err(|e| err(&e))?;
                        let users: Vec<String> = users_stmt
                            .query_map([fid], |r| r.get(0))
                            .map_err(|e| err(&e))?
                            .collect::<Result<_, _>>()
                            .map_err(|e| err(&e))?;
                        let Some(p) = path_of(root_id, &rel) else { continue };
                        // 所有使用者都在这次删除中（组级文件：组内的全部条目都被删除）才可以删
                        if users.iter().all(|u| removing.contains(u)) {
                            own.push((fid, p));
                        } else {
                            shared.push(p);
                        }
                    }
                    Ok((own, shared))
                })
                .await?;
            report
                .kept_shared
                .extend(shared.iter().map(|p| p.to_string_lossy().into_owned()));
            if files != RemoveFiles::None {
                let trash = self.ports.trash.clone();
                let targets = own.clone();
                let result = tokio::task::spawn_blocking(move || {
                    let mut done = Vec::new();
                    for (_, p) in &targets {
                        if p.symlink_metadata().is_err() {
                            continue; // 已经不在了
                        }
                        let r = match files {
                            RemoveFiles::Trash => trash.trash(p),
                            _ => std::fs::remove_file(p).map_err(|e| io_err(&e, p)),
                        };
                        match r {
                            Ok(()) => done.push(p.to_string_lossy().into_owned()),
                            Err(e) => return (done, Some(e)),
                        }
                    }
                    (done, None)
                })
                .await
                .map_err(|e| join_err(&e))?;
                report.deleted_files.extend(result.0);
                if let Some(e) = result.1 {
                    report.failed.push((item, e));
                    continue;
                }
            }
            let id = item.to_string();
            self.db
                .write_tx(move |tx| {
                    tx.execute("DELETE FROM items WHERE item_id = ?1", [&id])
                        .map_err(|e| err(&e))?;
                    // 没有任何关联的文件记录一并删除（共享文件仍有其他关联，保留）
                    // 空了的组也不留：否则最后一个条目删除后，组级文件的记录会一直挂在它名下
                    tx.execute_batch(
                        "DELETE FROM groups WHERE group_id NOT IN (SELECT group_id FROM item_groups);
                         DELETE FROM files WHERE file_id NOT IN (SELECT file_id FROM file_links);",
                    )
                    .map_err(|e| err(&e))?;
                    Ok(())
                })
                .await?;
            report.removed.push(item);
        }
        let changes = Changes {
            items: report.removed.clone(),
            ..Changes::default()
        };
        Ok((report, changes))
    }

    /// 退役变体（查重的"覆盖""替换"，草案 03 §6.2；P4 清单 Q5）：把这些变体**独占**的文件移入回收站，
    /// 全部成功后删除变体记录（以及不再被引用的文件记录）。还被其他变体或组使用的文件保留。
    ///
    /// 回收站失败时**不降级为永久删除**（W8-2）：停在失败的那个文件，已经移走的文件保持移走，变体记录保留
    /// （下次检查时那些文件会显示为缺失），返回错误。已经不在磁盘上的文件视为已移走。
    ///
    /// # Errors
    ///
    /// 移入回收站失败（`IO_TRASH_UNSUPPORTED` 等，`context.path`）、读写库失败。
    pub async fn retire_variants(
        &self,
        variant_ids: Vec<i64>,
    ) -> Result<(Vec<PathBuf>, Changes), CoreError> {
        if variant_ids.is_empty() {
            return Ok((Vec::new(), Changes::default()));
        }
        let ids = variant_ids.clone();
        let (own, items): (Vec<PathBuf>, Vec<MediaItemId>) = self
            .db
            .read(move |c| {
                let roots = load_roots(c)?;
                let wanted: BTreeSet<i64> = ids.iter().copied().collect();
                let mut own = Vec::new();
                let mut items = BTreeSet::new();
                for vid in &ids {
                    let item: Option<String> = c
                        .query_row("SELECT item_id FROM variants WHERE variant_id = ?1", [vid], |r| {
                            r.get(0)
                        })
                        .optional()
                        .map_err(|e| err(&e))?;
                    let Some(item) = item else { continue };
                    if let Ok(id) = item.parse::<MediaItemId>() {
                        items.insert(id);
                    }
                    let mut stmt = c
                        .prepare_cached(
                            "SELECT f.file_id, f.root_id, f.rel_path FROM files f
                             JOIN file_links l ON l.file_id = f.file_id WHERE l.variant_id = ?1",
                        )
                        .map_err(|e| err(&e))?;
                    let files: Vec<(i64, i64, String)> = stmt
                        .query_map([vid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|e| err(&e))?
                        .collect::<Result<_, _>>()
                        .map_err(|e| err(&e))?;
                    for (fid, root_id, rel) in files {
                        // 这个文件的其他使用者：别的变体、组
                        let others: i64 = c
                            .query_row(
                                "SELECT COUNT(*) FROM file_links WHERE file_id = ?1
                                 AND (group_id IS NOT NULL OR variant_id NOT IN (SELECT value FROM json_each(?2)))",
                                params![fid, serde_json::to_string(&wanted).unwrap_or_default()],
                                |r| r.get(0),
                            )
                            .map_err(|e| err(&e))?;
                        if others > 0 {
                            continue;
                        }
                        if let Some(r) = roots.iter().find(|r| r.root_id == root_id) {
                            own.push(join_rel(&r.path, &rel));
                        }
                    }
                }
                own.sort();
                own.dedup();
                Ok((own, items.into_iter().collect()))
            })
            .await?;
        let trash = self.ports.trash.clone();
        let targets = own.clone();
        tokio::task::spawn_blocking(move || {
            for p in &targets {
                if p.symlink_metadata().is_err() {
                    continue; // 已经不在了
                }
                trash.trash(p)?;
            }
            Ok::<_, CoreError>(())
        })
        .await
        .map_err(|e| join_err(&e))??;
        self.db
            .write_tx(move |tx| {
                for vid in &variant_ids {
                    tx.execute("DELETE FROM variants WHERE variant_id = ?1", [vid])
                        .map_err(|e| err(&e))?;
                }
                tx.execute(
                    "DELETE FROM files WHERE file_id NOT IN (SELECT file_id FROM file_links)",
                    [],
                )
                .map_err(|e| err(&e))?;
                Ok(())
            })
            .await?;
        Ok((
            own,
            Changes {
                items,
                ..Changes::default()
            },
        ))
    }

    /// 打开文件位置（`library.reveal`，#507）：按角色优先级 `Main` > 原始流 > 封面 > 其他（同角色时新的变体优先），
    /// 选出第一个**此刻确实存在**的文件交给文件管理器；都不存在时打开所在目录；目录也不在时报具体原因。
    ///
    /// # Errors
    ///
    /// 没有这个条目或文件（`LIB_NOT_FOUND`）、根目录不可达（`LIB_ROOT_UNREACHABLE`）、文件与目录都不在
    /// （`IO_NOT_FOUND`）、启动文件管理器失败。
    #[allow(clippy::too_many_lines)] // 选文件 → 逐个确认存在 → 退回到目录，是一条顺序流程
    pub async fn reveal(&self, target: RevealTarget) -> Result<RevealOutcome, CoreError> {
        let cands: Vec<(PathBuf, i64)> = match target {
            RevealTarget::File { file_id } => {
                self.db
                    .read(move |c| {
                        let roots = load_roots(c)?;
                        let (root_id, rel): (i64, String) = c
                            .query_row(
                                "SELECT root_id, rel_path FROM files WHERE file_id = ?1",
                                [file_id],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .optional()
                            .map_err(|e| err(&e))?
                            .ok_or_else(|| not_found("file", file_id))?;
                        let root = roots
                            .iter()
                            .find(|r| r.root_id == root_id)
                            .ok_or_else(|| not_found("root", root_id))?;
                        Ok(vec![(join_rel(&root.path, &rel), root_id)])
                    })
                    .await?
            }
            RevealTarget::Item { item_id } => {
                let detail = self.item(&item_id.to_string()).await?;
                let mut files: Vec<(u8, i64, PathBuf, i64)> = Vec::new();
                for v in &detail.variants {
                    for f in &v.files {
                        files.push((
                            f.role.reveal_rank(),
                            -v.completed_at_ms,
                            PathBuf::from(&f.path),
                            f.root_id,
                        ));
                    }
                }
                for f in &detail.group_files {
                    files.push((
                        f.role.reveal_rank().saturating_add(1),
                        0,
                        PathBuf::from(&f.path),
                        f.root_id,
                    ));
                }
                files.sort_by_key(|f| (f.0, f.1));
                files.into_iter().map(|(_, _, p, r)| (p, r)).collect()
            }
        };
        if cands.is_empty() {
            return Err(
                CoreError::new(ErrorCode::IoNotFound, "no file recorded").with("reason", "missing")
            );
        }
        let roots = self.db.read(load_roots).await?;
        // 只交出此刻确实存在的文件；根目录不可达的跳过（不卡在离线的网络盘上）
        for (p, root_id) in &cands {
            let Some(root) = roots.iter().find(|r| r.root_id == *root_id) else {
                continue;
            };
            if !self.root_reachable(root).await {
                continue;
            }
            let pp = p.clone();
            let exists = tokio::task::spawn_blocking(move || pp.is_file())
                .await
                .map_err(|e| join_err(&e))?;
            if exists {
                let reveal = self.ports.reveal.clone();
                let pp = p.clone();
                tokio::task::spawn_blocking(move || reveal.reveal_file(&pp))
                    .await
                    .map_err(|e| join_err(&e))??;
                return Ok(RevealOutcome::Revealed {
                    path: p.to_string_lossy().into_owned(),
                });
            }
        }
        // 文件都不在：打开第一个候选所在的目录
        let (first, root_id) = &cands[0];
        let reachable = match roots.iter().find(|r| r.root_id == *root_id) {
            Some(r) => self.root_reachable(r).await,
            None => false,
        };
        if !reachable {
            return Err(
                CoreError::new(ErrorCode::LibRootUnreachable, "root is not reachable")
                    .with("reason", "unreachable")
                    .with("root_id", *root_id),
            );
        }
        let dir = first.parent().map(Path::to_path_buf).unwrap_or_default();
        let d = dir.clone();
        if !tokio::task::spawn_blocking(move || d.is_dir())
            .await
            .map_err(|e| join_err(&e))?
        {
            return Err(
                CoreError::new(ErrorCode::IoNotFound, "file and directory are gone")
                    .with("reason", "missing")
                    .with("path", dir.to_string_lossy().into_owned()),
            );
        }
        let reveal = self.ports.reveal.clone();
        let d = dir.clone();
        tokio::task::spawn_blocking(move || reveal.open_dir(&d))
            .await
            .map_err(|e| join_err(&e))??;
        Ok(RevealOutcome::OpenedDir {
            path: dir.to_string_lossy().into_owned(),
        })
    }

    /// 某个路径当前属于哪个根目录（app 用来决定下载目录是否需要新建根目录；测试用）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn root_of(&self, path: &Path) -> Result<Option<i64>, CoreError> {
        let p = path.to_path_buf();
        self.db
            .read(move |c| Ok(root_containing(&load_roots(c)?, &p).map(|r| r.root_id)))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling() {
        assert_eq!(sample_indices(3, 20), vec![0, 1, 2]);
        let s = sample_indices(100, 20);
        assert_eq!(s.len(), 20);
        assert_eq!(s[0], 0);
        assert_eq!(s[19], 95);
    }
}
