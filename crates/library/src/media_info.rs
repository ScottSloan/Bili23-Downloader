//! 媒体信息的读取与缓存（P6 清单第 6 项）。按文件的大小与修改时间判断缓存是否过期。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bili23_domain::{
    CoreError, ErrorCode, MediaInfo, MediaInfoEntry, VariantProfile, infer_profile,
};
use bili23_store::sqlite::rusqlite::{self, OptionalExtension, params};

use crate::ports::MediaProbe;
use crate::{Library, err, i64_of, join_err, join_rel, mtime_ms, u64_of};

/// 同时读取的文件数。
pub(crate) const PROBES: usize = 4;

/// 大小与修改时间。
type Stamp = (u64, i64);

/// 保存媒体信息；收编的版本画质未知时，按内容补上。
pub(crate) fn save_media_info(
    conn: &rusqlite::Connection,
    file_id: i64,
    (size, mtime): Stamp,
    info: &MediaInfo,
    now: i64,
) -> Result<(), CoreError> {
    // 读取期间文件的记录可能已经被移除
    let saved = conn
        .execute(
            "INSERT INTO media_info (file_id, size, mtime, info, probed_at)
             SELECT ?1, ?2, ?3, ?4, ?5 WHERE EXISTS (SELECT 1 FROM files WHERE file_id = ?1)
             ON CONFLICT (file_id) DO UPDATE SET size = excluded.size, mtime = excluded.mtime,
                 info = excluded.info, probed_at = excluded.probed_at",
            params![
                file_id,
                i64_of(size),
                mtime,
                serde_json::to_string(info).unwrap_or_default(),
                now
            ],
        )
        .map_err(|e| err(&e))?;
    if saved == 0 {
        return Ok(());
    }
    let adopted: Vec<(i64, String)> = conn
        .prepare_cached(
            "SELECT v.variant_id, v.profile FROM variants v
             JOIN file_links l ON l.variant_id = v.variant_id
             JOIN files f ON f.file_id = l.file_id
             WHERE f.file_id = ?1 AND f.role = 'main' AND v.adopted = 1",
        )
        .and_then(|mut st| {
            st.query_map([file_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .map_err(|e| err(&e))?;
    for (id, profile) in adopted {
        let Ok(old) = serde_json::from_str::<VariantProfile>(&profile) else {
            continue;
        };
        let new = infer_profile(old.clone(), info);
        if new != old {
            conn.execute(
                "UPDATE variants SET profile = ?2 WHERE variant_id = ?1",
                params![id, serde_json::to_string(&new).unwrap_or_default()],
            )
            .map_err(|e| err(&e))?;
        }
    }
    Ok(())
}

/// 一个文件的位置与缓存。
struct Cached {
    path: Option<PathBuf>,
    hit: Option<(Stamp, MediaInfo)>,
}

fn load_cached(conn: &rusqlite::Connection, file_id: i64) -> Result<Cached, CoreError> {
    let path = conn
        .query_row(
            "SELECT r.path, f.rel_path FROM files f JOIN roots r ON r.root_id = f.root_id
             WHERE f.file_id = ?1",
            [file_id],
            |r| Ok(join_rel(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|e| err(&e))?;
    let row: Option<(i64, i64, String)> = conn
        .query_row(
            "SELECT size, mtime, info FROM media_info WHERE file_id = ?1",
            [file_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| err(&e))?;
    Ok(Cached {
        path,
        hit: row.and_then(|(size, mtime, info)| {
            Some(((u64_of(size), mtime), serde_json::from_str(&info).ok()?))
        }),
    })
}

async fn stamp(path: &Path) -> Result<Stamp, CoreError> {
    let p = path.to_path_buf();
    tokio::task::spawn_blocking(move || std::fs::metadata(&p).map(|m| (m.len(), mtime_ms(&m))))
        .await
        .map_err(|e| join_err(&e))?
        .map_err(|e| {
            let code = match e.kind() {
                std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
                std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
                _ => ErrorCode::IoOther,
            };
            CoreError::new(code, e.to_string()).with("path", path.to_string_lossy())
        })
}

/// 取一个文件的信息；第二项是需要写回缓存时的大小与修改时间。
async fn fetch(
    cached: Cached,
    file_id: i64,
    probe: Option<Arc<dyn MediaProbe>>,
) -> Result<(MediaInfo, Option<Stamp>), CoreError> {
    let path = cached.path.ok_or_else(|| {
        CoreError::new(ErrorCode::LibNotFound, "no such file").with("file_id", file_id)
    })?;
    let now = stamp(&path).await?;
    // 上次判为损坏的再读一次：可能只是当时读不了
    if let Some((at, info)) = cached.hit
        && at == now
        && !info.damaged
    {
        return Ok((info, None));
    }
    let probe =
        probe.ok_or_else(|| CoreError::new(ErrorCode::MediaFfmpegMissing, "ffprobe not found"))?;
    Ok((probe.inspect(path).await?, Some(now)))
}

impl Library {
    /// 若干文件的媒体信息（`library.media_info`），顺序与 `file_ids` 一致。没有缓存或文件变了时用 `probe` 读取。
    ///
    /// # Errors
    ///
    /// 读写库失败。单个文件读不到时记在它自己的 `error` 里。
    pub async fn media_info(
        &self,
        file_ids: Vec<i64>,
        probe: Option<Arc<dyn MediaProbe>>,
    ) -> Result<Vec<MediaInfoEntry>, CoreError> {
        let cached = self
            .db
            .read(move |c| {
                file_ids
                    .into_iter()
                    .map(|id| Ok((id, load_cached(c, id)?)))
                    .collect::<Result<Vec<_>, CoreError>>()
            })
            .await?;
        let count = cached.len();
        let mut out: Vec<Option<MediaInfoEntry>> = vec![None; count];
        let mut save = Vec::new();
        let mut queue = cached.into_iter().enumerate();
        let mut running = tokio::task::JoinSet::new();
        loop {
            while running.len() < PROBES {
                let Some((i, (file_id, c))) = queue.next() else {
                    break;
                };
                let probe = probe.clone();
                running.spawn(async move { (i, file_id, fetch(c, file_id, probe).await) });
            }
            let Some(r) = running.join_next().await else {
                break;
            };
            let (i, file_id, r) = r.map_err(|e| join_err(&e))?;
            let (info, error) = match r {
                Ok((info, at)) => {
                    if let Some(at) = at {
                        save.push((file_id, at, info.clone()));
                    }
                    (Some(info), None)
                }
                Err(e) => (None, Some(e)),
            };
            out[i] = Some(MediaInfoEntry {
                file_id,
                info,
                error,
            });
        }
        if !save.is_empty() {
            let now = self.now();
            self.db
                .write_tx(move |tx| {
                    for (id, at, info) in &save {
                        save_media_info(tx, *id, *at, info, now)?;
                    }
                    Ok(())
                })
                .await?;
        }
        Ok(out.into_iter().flatten().collect())
    }
}
