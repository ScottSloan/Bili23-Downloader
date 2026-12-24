//! 按作品查询（媒体库 L2，P6 清单第 1、2 项）。
//!
//! 海报墙一部作品显示为一张海报：一季番剧、一个合集、一个多P稿件、一门课程，或不属于任何组的单个条目。
//! 归并、搜索、筛选、排序与分页都在这里做，前端不需要读完整个库。
//!
//! 条目的汇总状态缓存在 `items.status`：触发器在文件状态、变体、关联变化时把它置空（见 [`crate::schema`]），
//! 查询之前补算。它只是缓存，随时可以由文件状态重新算出。
//!
//! 万级条目时，每次查询把条目的轻量字段全部读进内存再归并，比在 SQL 里分组、计数、再分页更简单，也足够快
//! （实测见 `tests/library.rs` 的 `works_scale`）。

use std::cmp::Ordering;
use std::collections::HashMap;

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, FileRole, FileState, FileView, ItemStatus, LibraryListItem,
    LibraryWork, LibraryWorkDetail, LibraryWorksPage, LibraryWorksQuery, MediaItemId, MediaMeta,
    VariantKind, WorkCounts, WorkKind, WorkSelection, WorkSort,
};
use bili23_store::sqlite::rusqlite::{self, OptionalExtension, params, params_from_iter};

use crate::{
    Changes, GroupRef, Library, dedup, err, join_groups, join_rel, load_roots, not_found,
    parse_meta, parse_profile, parse_role, parse_state, save_meta, u64_of,
};

/// 一次补算多少个条目。
const REFRESH_CHUNK: usize = 900;

/// 一个变体的（ID，种类，文件）。
type Variant = (i64, VariantKind, Vec<(FileRole, FileState)>);

/// 重新计算 `items.status` 为空的条目。
pub(crate) fn refresh_statuses(conn: &rusqlite::Connection) -> Result<(), CoreError> {
    let stale: Vec<String> = conn
        .prepare_cached("SELECT item_id FROM items WHERE status IS NULL")
        .and_then(|mut st| st.query_map([], |r| r.get(0))?.collect())
        .map_err(|e| err(&e))?;
    for chunk in stale.chunks(REFRESH_CHUNK) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT v.item_id, v.variant_id, v.profile, f.role, f.state FROM variants v
                 LEFT JOIN file_links l ON l.variant_id = v.variant_id
                 LEFT JOIN files f ON f.file_id = l.file_id
                 WHERE v.item_id IN ({marks}) ORDER BY v.variant_id"
            ))
            .map_err(|e| err(&e))?;
        let mut rows = stmt
            .query(params_from_iter(chunk.iter()))
            .map_err(|e| err(&e))?;
        let mut by_item: HashMap<String, Vec<Variant>> = HashMap::new();
        while let Some(r) = rows.next().map_err(|e| err(&e))? {
            let read = || -> rusqlite::Result<_> {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            };
            let (item, vid, profile, role, file_state) = read().map_err(|e| err(&e))?;
            let list = by_item.entry(item).or_default();
            if list.last().is_none_or(|v| v.0 != vid) {
                list.push((vid, parse_profile(&profile).kind, Vec::new()));
            }
            if let (Some(role), Some(code), Some(v)) = (role, file_state, list.last_mut()) {
                v.2.push((parse_role(role), parse_state(&code)));
            }
        }
        let mut update = conn
            .prepare_cached("UPDATE items SET status = ?2 WHERE item_id = ?1")
            .map_err(|e| err(&e))?;
        for id in chunk {
            let statuses: Vec<ItemStatus> = by_item
                .get(id)
                .into_iter()
                .flatten()
                .map(|(_, kind, files)| dedup::variant_status(*kind, files))
                .collect();
            update
                .execute(params![id, dedup::item_status(&statuses).as_str()])
                .map_err(|e| err(&e))?;
        }
    }
    Ok(())
}

/// 归并作品要用的条目字段。
struct Light {
    item_id: String,
    title: String,
    content_kind: ContentKind,
    cover: String,
    uploader: String,
    uploader_uid: u64,
    pubtime: i64,
    added: i64,
    status: ItemStatus,
    group: Option<i64>,
}

/// 组的字段。
struct Group {
    key: String,
    title: String,
    cover: String,
    uploader: String,
    uploader_uid: u64,
    pubtime: i64,
}

fn status_of(code: Option<&str>) -> ItemStatus {
    code.and_then(ItemStatus::from_code)
        .unwrap_or(ItemStatus::Missing)
}

fn kind_of(code: &str) -> ContentKind {
    ContentKind::from_code(code).unwrap_or(ContentKind::Ugc)
}

fn load_light(conn: &rusqlite::Connection) -> Result<Vec<Light>, CoreError> {
    conn.prepare_cached(
        "SELECT item_id, title, content_kind, cover, uploader, uploader_uid, pubtime,
                first_added_at, status, primary_group
         FROM items ORDER BY rid",
    )
    .and_then(|mut st| {
        st.query_map([], |r| {
            Ok(Light {
                item_id: r.get(0)?,
                title: r.get(1)?,
                content_kind: kind_of(&r.get::<_, String>(2)?),
                cover: r.get(3)?,
                uploader: r.get(4)?,
                uploader_uid: u64_of(r.get(5)?),
                pubtime: r.get(6)?,
                added: r.get(7)?,
                status: status_of(r.get::<_, Option<String>>(8)?.as_deref()),
                group: r.get(9)?,
            })
        })?
        .collect()
    })
    .map_err(|e| err(&e))
}

fn load_groups(conn: &rusqlite::Connection) -> Result<HashMap<i64, Group>, CoreError> {
    conn.prepare_cached(
        "SELECT group_id, group_key, title, cover, uploader, uploader_uid, pubtime FROM groups",
    )
    .and_then(|mut st| {
        st.query_map([], |r| {
            Ok((
                r.get(0)?,
                Group {
                    key: r.get(1)?,
                    title: r.get(2)?,
                    cover: r.get(3)?,
                    uploader: r.get(4)?,
                    uploader_uid: u64_of(r.get(5)?),
                    pubtime: r.get(6)?,
                },
            ))
        })?
        .collect()
    })
    .map_err(|e| err(&e))
}

/// 归并过程中的一部作品。
struct Building {
    work: LibraryWork,
    matched: bool,
}

/// 作品 ID：组为 `g:{组 ID}`，单个条目为 `i:{条目 ID}`。
pub(crate) fn work_id(group: Option<i64>, item_id: &str) -> String {
    group.map_or_else(|| format!("i:{item_id}"), |g| format!("g:{g}"))
}

fn single(it: &Light) -> LibraryWork {
    LibraryWork {
        work_id: work_id(None, &it.item_id),
        kind: WorkKind::Single,
        content_kind: it.content_kind,
        title: it.title.clone(),
        cover: it.cover.clone(),
        uploader: it.uploader.clone(),
        uploader_uid: it.uploader_uid,
        pubtime: it.pubtime,
        item_count: 0,
        partial_count: 0,
        missing_count: 0,
        unreachable_count: 0,
        status: it.status,
        last_added_at_ms: it.added,
        item_id: it.item_id.parse().ok(),
    }
}

fn grouped(id: i64, g: &Group, first: &Light) -> LibraryWork {
    let or = |a: &String, b: &String| if a.is_empty() { b.clone() } else { a.clone() };
    LibraryWork {
        work_id: work_id(Some(id), &first.item_id),
        kind: WorkKind::of_group_key(&g.key).unwrap_or(WorkKind::Collection),
        title: or(&g.title, &first.title),
        cover: or(&g.cover, &first.cover),
        uploader: or(&g.uploader, &first.uploader),
        uploader_uid: if g.uploader.is_empty() {
            first.uploader_uid
        } else {
            g.uploader_uid
        },
        pubtime: if g.pubtime == 0 {
            first.pubtime
        } else {
            g.pubtime
        },
        item_id: None,
        ..single(first)
    }
}

fn count(work: &mut LibraryWork, it: &Light) {
    work.item_count += 1;
    match it.status {
        ItemStatus::Complete => {}
        ItemStatus::Partial => work.partial_count += 1,
        ItemStatus::Missing => work.missing_count += 1,
        ItemStatus::Unreachable => work.unreachable_count += 1,
    }
    if work.status != it.status {
        work.status = ItemStatus::Partial;
    }
    work.last_added_at_ms = work.last_added_at_ms.max(it.added);
}

/// 归并为作品，保持首次出现的顺序。`needle` 是小写的搜索文字，空表示不限。
fn build(items: &[Light], groups: &HashMap<i64, Group>, flat: bool, needle: &str) -> Vec<Building> {
    let hit = |s: &str| needle.is_empty() || s.to_lowercase().contains(needle);
    let mut out: Vec<Building> = Vec::new();
    let mut at: HashMap<i64, usize> = HashMap::new();
    for it in items {
        let group = it
            .group
            .filter(|_| !flat)
            .and_then(|id| groups.get(&id).map(|g| (id, g)));
        let slot = if let Some((id, g)) = group {
            *at.entry(id).or_insert_with(|| {
                out.push(Building {
                    work: grouped(id, g, it),
                    matched: hit(&g.title) || hit(&g.uploader),
                });
                out.len() - 1
            })
        } else {
            out.push(Building {
                work: single(it),
                matched: false,
            });
            out.len() - 1
        };
        let b = &mut out[slot];
        count(&mut b.work, it);
        b.matched = b.matched || hit(&it.title) || hit(&it.uploader);
    }
    out
}

fn has_status(w: &LibraryWork, status: ItemStatus) -> bool {
    match status {
        ItemStatus::Complete => w.status == ItemStatus::Complete,
        ItemStatus::Partial => w.partial_count > 0,
        ItemStatus::Missing => w.missing_count > 0,
        ItemStatus::Unreachable => w.unreachable_count > 0,
    }
}

/// 排序用的小写文字：先算好，不在每次比较时转换。
fn sort_text(w: &LibraryWork, sort: WorkSort) -> String {
    match sort {
        WorkSort::Title => w.title.to_lowercase(),
        WorkSort::Uploader => w.uploader.to_lowercase(),
        WorkSort::Added | WorkSort::Pubtime => String::new(),
    }
}

fn compare(a: &(String, LibraryWork), b: &(String, LibraryWork), sort: WorkSort) -> Ordering {
    let newest = || b.1.last_added_at_ms.cmp(&a.1.last_added_at_ms);
    match sort {
        WorkSort::Added => newest(),
        WorkSort::Title => a.0.cmp(&b.0),
        // UP 主未知的排在最后
        WorkSort::Uploader => {
            a.0.is_empty()
                .cmp(&b.0.is_empty())
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.uploader_uid.cmp(&b.1.uploader_uid))
                .then_with(newest)
        }
        WorkSort::Pubtime => b.1.pubtime.cmp(&a.1.pubtime),
    }
}

fn works_blocking(
    conn: &rusqlite::Connection,
    q: &LibraryWorksQuery,
) -> Result<LibraryWorksPage, CoreError> {
    if !(1..=1000).contains(&q.limit) {
        return Err(
            CoreError::new(ErrorCode::ArgInvalid, "limit out of range").with("field", "limit")
        );
    }
    let items = load_light(conn)?;
    let groups = load_groups(conn)?;
    let needle = q.text.as_deref().unwrap_or_default().trim().to_lowercase();
    let mut works: Vec<LibraryWork> = build(&items, &groups, q.flat, &needle)
        .into_iter()
        .filter(|b| b.matched && q.content_kind.is_none_or(|k| k == b.work.content_kind))
        .map(|b| b.work)
        .collect();
    let of = |st| u32::try_from(works.iter().filter(|w| has_status(w, st)).count()).unwrap_or(0);
    let counts = WorkCounts {
        all: u32::try_from(works.len()).unwrap_or(u32::MAX),
        complete: of(ItemStatus::Complete),
        partial: of(ItemStatus::Partial),
        missing: of(ItemStatus::Missing),
        unreachable: of(ItemStatus::Unreachable),
    };
    if let Some(st) = q.status {
        works.retain(|w| has_status(w, st));
    }
    // 稳定排序；依据相同时按作品 ID，翻页前后次序不变
    let mut works: Vec<(String, LibraryWork)> = works
        .into_iter()
        .map(|w| (sort_text(&w, q.sort), w))
        .collect();
    works.sort_by(|a, b| {
        let o = compare(a, b, q.sort);
        (if q.reverse { o.reverse() } else { o }).then_with(|| a.1.work_id.cmp(&b.1.work_id))
    });
    Ok(LibraryWorksPage {
        total: u32::try_from(works.len()).unwrap_or(u32::MAX),
        library_items: u32::try_from(items.len()).unwrap_or(u32::MAX),
        counts,
        works: works
            .into_iter()
            .skip(q.offset as usize)
            .take(q.limit as usize)
            .map(|(_, w)| w)
            .collect(),
    })
}

/// 读出列表用的条目，保持 `ids` 的顺序。
pub(crate) fn list_items(
    conn: &rusqlite::Connection,
    ids: &[String],
) -> Result<Vec<LibraryListItem>, CoreError> {
    let mut found: HashMap<String, LibraryListItem> = HashMap::new();
    for chunk in ids.chunks(REFRESH_CHUNK) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT i.item_id, i.source_key, i.content_kind, i.title, i.first_added_at, i.status,
                        (SELECT COUNT(*) FROM variants v WHERE v.item_id = i.item_id),
                        i.cover, i.uploader, i.pubtime, i.duration, i.sort_no,
                        (SELECT g.title FROM item_groups ig JOIN groups g ON g.group_id = ig.group_id
                         WHERE ig.item_id = i.item_id AND g.group_key LIKE 'bili:ugc:archive:%' LIMIT 1)
                 FROM items i WHERE i.item_id IN ({marks})"
            ))
            .map_err(|e| err(&e))?;
        let rows = stmt
            .query_map(params_from_iter(chunk.iter()), |r| {
                let id: String = r.get(0)?;
                Ok(id.parse::<MediaItemId>().ok().map(|item_id| {
                    Ok::<_, rusqlite::Error>((
                        id,
                        LibraryListItem {
                            item_id,
                            source_key: r.get(1)?,
                            content_kind: kind_of(&r.get::<_, String>(2)?),
                            title: r.get(3)?,
                            first_added_at_ms: r.get(4)?,
                            status: status_of(r.get::<_, Option<String>>(5)?.as_deref()),
                            variant_count: r.get(6)?,
                            cover: r.get(7)?,
                            uploader: r.get(8)?,
                            pubtime: r.get(9)?,
                            duration: u64_of(r.get(10)?),
                            sort_no: u64_of(r.get(11)?),
                            archive_title: r.get(12)?,
                        },
                    ))
                }))
            })
            .map_err(|e| err(&e))?;
        for row in rows {
            if let Some(item) = row.map_err(|e| err(&e))? {
                let (id, item) = item.map_err(|e| err(&e))?;
                found.insert(id, item);
            }
        }
    }
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

pub(crate) fn item_exists(conn: &rusqlite::Connection, id: &str) -> Result<bool, CoreError> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM items WHERE item_id = ?1)",
        [id],
        |r| r.get(0),
    )
    .map_err(|e| err(&e))
}

/// 作品 ID 的两种形式。
enum WorkRef<'a> {
    Group(i64),
    Item(&'a str),
}

fn work_ref(work_id: &str) -> Result<WorkRef<'_>, CoreError> {
    if let Some(id) = work_id.strip_prefix("g:").and_then(|s| s.parse().ok()) {
        Ok(WorkRef::Group(id))
    } else if let Some(id) = work_id.strip_prefix("i:") {
        Ok(WorkRef::Item(id))
    } else {
        Err(CoreError::new(ErrorCode::ArgInvalid, "bad work id").with("field", "work_id"))
    }
}

/// 作品中的条目 ID，按作品内的顺序：番剧、课程、多P稿件按集号或分P号（没有集号的排在后面），
/// 合集按发布时间；同一稿件的各分P相邻。
fn work_items(conn: &rusqlite::Connection, group_id: i64) -> Result<Vec<String>, CoreError> {
    let key: String = conn
        .query_row(
            "SELECT group_key FROM groups WHERE group_id = ?1",
            [group_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| err(&e))?
        .ok_or_else(|| not_found("work", format!("g:{group_id}")))?;
    let order = if WorkKind::of_group_key(&key) == Some(WorkKind::Collection) {
        "pubtime, sort_no, rid"
    } else {
        "sort_no = 0, sort_no, pubtime, rid"
    };
    conn.prepare(&format!(
        "SELECT item_id FROM items WHERE primary_group = ?1 ORDER BY {order}"
    ))
    .and_then(|mut st| st.query_map([group_id], |r| r.get(0))?.collect())
    .map_err(|e| err(&e))
}

/// 符合条件的全部作品 ID，按查询的次序（忽略 `offset` 与 `limit`）。
fn query_ids(
    conn: &rusqlite::Connection,
    query: LibraryWorksQuery,
) -> Result<Vec<String>, CoreError> {
    let mut out = Vec::new();
    let mut q = LibraryWorksQuery {
        offset: 0,
        limit: 1000,
        ..query
    };
    loop {
        let page = works_blocking(conn, &q)?;
        let n = u32::try_from(page.works.len()).unwrap_or(u32::MAX);
        out.extend(page.works.into_iter().map(|w| w.work_id));
        if n < q.limit {
            return Ok(out);
        }
        q.offset += n;
    }
}

fn group_files(conn: &rusqlite::Connection, group_id: i64) -> Result<Vec<FileView>, CoreError> {
    let roots = load_roots(conn)?;
    conn.prepare_cached(
        "SELECT f.file_id, f.root_id, f.rel_path, f.role, f.size, f.state, f.last_checked_at
         FROM file_links l JOIN files f ON f.file_id = l.file_id
         WHERE l.group_id = ?1 ORDER BY f.file_id",
    )
    .and_then(|mut st| {
        st.query_map([group_id], |r| {
            let root_id: i64 = r.get(1)?;
            let rel_path: String = r.get(2)?;
            Ok(FileView {
                file_id: r.get(0)?,
                root_id,
                path: roots
                    .iter()
                    .find(|x| x.root_id == root_id)
                    .map(|x| join_rel(&x.path, &rel_path).to_string_lossy().into_owned())
                    .unwrap_or_default(),
                rel_path,
                role: parse_role(r.get(3)?),
                size: u64_of(r.get(4)?),
                state: parse_state(&r.get::<_, String>(5)?),
                last_checked_at_ms: r.get(6)?,
            })
        })?
        .collect()
    })
    .map_err(|e| err(&e))
}

fn work_blocking(
    conn: &rusqlite::Connection,
    work_id: &str,
) -> Result<LibraryWorkDetail, CoreError> {
    let missing = || not_found("work", work_id);
    let (ids, group, meta, files) = match work_ref(work_id)? {
        WorkRef::Group(id) => {
            let meta: Option<String> = conn
                .query_row("SELECT meta FROM groups WHERE group_id = ?1", [id], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(|e| err(&e))?
                .ok_or_else(missing)?;
            (
                work_items(conn, id)?,
                Some(id),
                parse_meta(meta.as_deref()),
                group_files(conn, id)?,
            )
        }
        WorkRef::Item(id) => (
            vec![id.to_owned()],
            None,
            crate::load_meta(conn, id)?.unwrap_or_default(),
            Vec::new(),
        ),
    };
    let items = list_items(conn, &ids)?;
    let light: Vec<Light> = items
        .iter()
        .map(|i| Light {
            item_id: i.item_id.to_string(),
            title: i.title.clone(),
            content_kind: i.content_kind,
            cover: i.cover.clone(),
            uploader: i.uploader.clone(),
            uploader_uid: 0,
            pubtime: i.pubtime,
            added: i.first_added_at_ms,
            status: i.status,
            group,
        })
        .collect();
    let mut work = build(&light, &load_groups(conn)?, false, "")
        .pop()
        .ok_or_else(missing)?
        .work;
    work.uploader_uid = meta.uploader_uid;
    Ok(LibraryWorkDetail {
        work,
        meta,
        items,
        files,
    })
}

/// 补录的元数据（[`Library::backfill_meta`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaPatch {
    /// 条目
    pub item_id: MediaItemId,
    /// 新标题，`None` 表示不改
    pub title: Option<String>,
    /// 条目的元数据
    pub meta: MediaMeta,
    /// 所属的组（只增不减）
    pub groups: Vec<GroupRef>,
}

impl Library {
    /// 状态缓存过期时先补算。缓存只由文件状态推出，不需要持有引擎锁。
    pub(crate) async fn fresh_statuses(&self) -> Result<(), CoreError> {
        let stale = self
            .db
            .read(|c| {
                c.query_row(
                    "SELECT EXISTS (SELECT 1 FROM items WHERE status IS NULL)",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(|e| err(&e))
            })
            .await?;
        if stale {
            self.db.write_tx(|tx| refresh_statuses(tx)).await?;
        }
        Ok(())
    }

    /// 按作品查询（`library.works`）。
    ///
    /// # Errors
    ///
    /// 参数无效（`ARG_INVALID`）、读写库失败。
    pub async fn works(&self, q: LibraryWorksQuery) -> Result<LibraryWorksPage, CoreError> {
        self.fresh_statuses().await?;
        self.db.read(move |c| works_blocking(c, &q)).await
    }

    /// 作品详情（`library.work`）。
    ///
    /// # Errors
    ///
    /// 没有这部作品（`LIB_NOT_FOUND`）、作品 ID 无效（`ARG_INVALID`）、读写库失败。
    pub async fn work(&self, work_id: &str) -> Result<LibraryWorkDetail, CoreError> {
        self.fresh_statuses().await?;
        let id = work_id.to_owned();
        self.db.read(move |c| work_blocking(c, &id)).await
    }

    /// 若干作品中的全部条目 ID（批量检查、刷新、移除用），去重，保持顺序。
    /// 已经不在库中的作品跳过：勾选之后它可能刚被移除，不能因此让其余的都做不了。
    ///
    /// # Errors
    ///
    /// 作品 ID 无效、读库失败。
    pub async fn items_of_works(
        &self,
        work_ids: Vec<String>,
    ) -> Result<Vec<MediaItemId>, CoreError> {
        self.db
            .read(move |c| {
                let mut out = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for w in &work_ids {
                    let ids = match work_ref(w)? {
                        WorkRef::Group(id) => match work_items(c, id) {
                            Err(e) if e.code == ErrorCode::LibNotFound => continue,
                            r => r?,
                        },
                        WorkRef::Item(id) if item_exists(c, id)? => vec![id.to_owned()],
                        WorkRef::Item(_) => continue,
                    };
                    for id in ids {
                        let id: MediaItemId = id.parse().map_err(|_| not_found("work", w))?;
                        if seen.insert(id) {
                            out.push(id);
                        }
                    }
                }
                Ok(out)
            })
            .await
    }

    /// `work_ids` 中仍然符合条件的作品（`library.still_listed`）：列表变化之后用来核对勾选。
    ///
    /// # Errors
    ///
    /// 参数无效、读写库失败。
    pub async fn still_listed(
        &self,
        query: LibraryWorksQuery,
        work_ids: Vec<String>,
    ) -> Result<Vec<String>, CoreError> {
        self.fresh_statuses().await?;
        let listed: std::collections::HashSet<String> = self
            .db
            .read(move |c| query_ids(c, query))
            .await?
            .into_iter()
            .collect();
        Ok(work_ids
            .into_iter()
            .filter(|w| listed.contains(w))
            .collect())
    }

    /// 选中的作品中的全部条目（`library.select`），去重，保持顺序；已经不在库中的作品跳过。
    ///
    /// # Errors
    ///
    /// 参数无效、读写库失败。
    pub async fn select(&self, selection: WorkSelection) -> Result<Vec<MediaItemId>, CoreError> {
        let work_ids = match selection {
            WorkSelection::Works { work_ids } => work_ids,
            WorkSelection::Query { query } => {
                self.fresh_statuses().await?;
                self.db.read(move |c| query_ids(c, query)).await?
            }
        };
        self.items_of_works(work_ids).await
    }

    /// 还没有元数据快照的条目，以及登记它们的任务（v1 时登记的条目；从任务记录补录用）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn items_without_meta(
        &self,
    ) -> Result<Vec<(MediaItemId, bili23_domain::TaskId)>, CoreError> {
        self.db
            .read(|c| {
                let rows: Vec<(String, String)> = c
                    .prepare(
                        "SELECT i.item_id, v.task_id FROM items i
                         JOIN variants v ON v.item_id = i.item_id
                         WHERE v.task_id IS NOT NULL
                           AND NOT EXISTS (SELECT 1 FROM item_meta m WHERE m.item_id = i.item_id)
                         ORDER BY v.variant_id",
                    )
                    .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
                    .map_err(|e| err(&e))?;
                Ok(rows
                    .into_iter()
                    .filter_map(|(i, t)| Some((i.parse().ok()?, t.parse().ok()?)))
                    .collect())
            })
            .await
    }

    /// 写入元数据与分组：已知的字段覆盖旧值，未知的保留；已经不在库中的条目跳过。
    ///
    /// # Errors
    ///
    /// 写库失败。
    pub async fn backfill_meta(&self, patches: Vec<MetaPatch>) -> Result<Changes, CoreError> {
        let now = self.now();
        self.db
            .write_tx(move |tx| {
                let mut items = Vec::new();
                for p in patches {
                    let id = p.item_id.to_string();
                    if !item_exists(tx, &id)? {
                        continue;
                    }
                    if let Some(t) = p.title.filter(|t| !t.is_empty()) {
                        tx.execute(
                            "UPDATE items SET title = ?2 WHERE item_id = ?1",
                            params![id, t],
                        )
                        .map_err(|e| err(&e))?;
                    }
                    join_groups(tx, &id, &p.groups)?;
                    save_meta(tx, &id, p.meta, now)?;
                    items.push(p.item_id);
                }
                Ok(Changes {
                    items,
                    ..Changes::default()
                })
            })
            .await
    }
}
