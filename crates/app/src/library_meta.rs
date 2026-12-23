//! 由任务参数得出媒体库的分组与元数据快照（草案 03 §2；P6 清单第 1、2 项）。
//!
//! 下载完成登记时用一次；v1 时登记的条目没有快照，启动后用任务记录里的参数补录（[`App::library_backfill`]），
//! 不联网。

use std::collections::BTreeMap;

use bili23_domain::{ContentKind, CoreError, MediaItemId, MediaMeta, ParsedItem, TaskId};
use bili23_library::GroupRef;
use bili23_library::works::MetaPatch;
use bili23_naming::Value as NValue;
use serde_json::Value as Json;

use crate::App;
use crate::pipeline::{TaskSpec, spec_of};

/// 一批补录多少个条目：写库按批进行，不长时间占住写连接。
const BACKFILL_BATCH: usize = 500;

/// 任务参数中与媒体库有关的部分。
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    /// 命名变量
    vars: &'a BTreeMap<String, NValue>,
    /// 稿件级、季级元数据
    meta: Option<&'a Json>,
    /// 条目
    item: Option<&'a ParsedItem>,
    /// 封面地址
    cover: &'a str,
}

impl<'a> Source<'a> {
    pub(crate) fn of(spec: &'a TaskSpec) -> Self {
        Self {
            vars: &spec.naming.vars,
            meta: spec.meta.as_ref(),
            item: spec.item.as_ref(),
            cover: &spec.cover,
        }
    }

    /// 刚解析出的条目（刷新元数据时）。
    pub(crate) const fn parsed(
        vars: &'a BTreeMap<String, NValue>,
        meta: Option<&'a Json>,
        item: &'a ParsedItem,
    ) -> Self {
        Self {
            vars,
            meta,
            item: Some(item),
            cover: "",
        }
    }
}

fn text(meta: Option<&Json>, key: &str) -> String {
    meta.and_then(|m| m.get(key))
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(meta: Option<&Json>, key: &str) -> u64 {
    meta.and_then(|m| m.get(key))
        .and_then(Json::as_u64)
        .unwrap_or_default()
}

fn styles(meta: Option<&Json>) -> Vec<String> {
    meta.and_then(|m| m.get("styles"))
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn var_text(vars: &BTreeMap<String, NValue>, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| match vars.get(*k) {
            Some(NValue::Text(t)) if !t.is_empty() => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// 作品级元数据：番剧、课程取季的，其余取稿件的。
fn season_meta(meta: Option<&Json>) -> MediaMeta {
    MediaMeta {
        cover: text(meta, "poster"),
        uploader: text(meta, "uploader"),
        uploader_uid: number(meta, "uploader_uid"),
        description: text(meta, "description"),
        pubtime: i64::try_from(number(meta, "premiered")).unwrap_or_default(),
        tags: styles(meta),
        ..MediaMeta::default()
    }
}

/// 条目所属的组（草案 03 §2）：番剧、课堂按季，会员购课程按课程，投稿按合集与多P稿件。
/// 同时属于合集与多P稿件的分P两个组都登记，海报墙归入合集。
pub(crate) fn groups_of(kind: ContentKind, src: Source<'_>) -> Vec<GroupRef> {
    let Source {
        vars, meta, item, ..
    } = src;
    let season = |prefix: &str| match vars.get("season_id") {
        Some(NValue::Int(id)) if *id > 0 => Some(format!("{prefix}{id}")),
        _ => None,
    };
    let key = match kind {
        ContentKind::Pgc => season("bili:pgc:season:"),
        ContentKind::Cheese => season("bili:cheese:season:"),
        ContentKind::Lesson => item
            .and_then(|i| i.lesson)
            .map(|l| format!("bili:lesson:course:{}", l.course_id)),
        ContentKind::Ugc => return item.map(|i| ugc_groups(i, src)).unwrap_or_default(),
        ContentKind::Audio => None,
    };
    key.map(|group_key| GroupRef {
        group_key,
        title: var_text(vars, &["season_title", "source_title"]),
        meta: season_meta(meta),
    })
    .into_iter()
    .collect()
}

fn ugc_groups(item: &ParsedItem, src: Source<'_>) -> Vec<GroupRef> {
    let Source { vars, meta, .. } = src;
    let uploader = item.uploader.clone();
    let name = uploader
        .as_ref()
        .map_or_else(|| text(meta, "uploader"), |u| u.name.clone());
    let uid = uploader.map_or_else(|| number(meta, "uploader_uid"), |u| u.uid);
    let mut out = Vec::new();
    if item.collection_id > 0 {
        let own = meta
            .and_then(|m| m.get("collection"))
            .filter(|c| number(Some(c), "id") == item.collection_id);
        out.push(GroupRef {
            group_key: format!("bili:ugc:collection:{}", item.collection_id),
            title: var_text(vars, &["collection_title"]),
            meta: MediaMeta {
                cover: text(own, "cover"),
                description: text(own, "description"),
                uploader: name.clone(),
                uploader_uid: uid,
                ..MediaMeta::default()
            },
        });
    }
    let parent = item
        .titles
        .get("parent_title")
        .cloned()
        .unwrap_or_else(|| var_text(vars, &["parent_title"]));
    if item.part_number > 0 && item.aid > 0 && !parent.is_empty() {
        out.push(GroupRef {
            group_key: format!("bili:ugc:archive:{}", item.aid),
            title: parent,
            meta: MediaMeta {
                cover: item.cover.clone(),
                description: own_description(item, meta),
                uploader: name,
                uploader_uid: uid,
                pubtime: item.pubtime,
                ..MediaMeta::default()
            },
        });
    }
    out
}

/// 稿件自己的简介。解析合集时，全部条目共用打开的那个稿件的元数据，其中的简介未必属于这个条目，不采用。
fn own_description(item: &ParsedItem, meta: Option<&Json>) -> String {
    if item.in_collection {
        String::new()
    } else {
        text(meta, "description")
    }
}

/// 条目的元数据快照。
pub(crate) fn item_meta(kind: ContentKind, src: Source<'_>) -> MediaMeta {
    let meta = src.meta;
    let Some(item) = src.item else {
        return MediaMeta {
            cover: src.cover.to_owned(),
            uploader: text(meta, "uploader"),
            uploader_uid: number(meta, "uploader_uid"),
            ..MediaMeta::default()
        };
    };
    let ugc = kind == ContentKind::Ugc;
    let uploader = item.uploader.as_ref();
    MediaMeta {
        cover: if item.cover.is_empty() {
            src.cover.to_owned()
        } else {
            item.cover.clone()
        },
        uploader: uploader.map_or_else(|| text(meta, "uploader"), |u| u.name.clone()),
        uploader_uid: uploader.map_or_else(|| number(meta, "uploader_uid"), |u| u.uid),
        // 番剧、课程的简介是整季的，只记在组上
        description: if ugc {
            own_description(item, meta)
        } else {
            String::new()
        },
        pubtime: item.pubtime,
        duration: item.duration,
        sort_no: if ugc {
            item.part_number
        } else {
            item.episode_number
        },
        url: item.url.clone(),
        tags: Vec::new(),
        lesson: item.lesson,
    }
}

impl App {
    /// 给没有元数据快照的条目（v1 时登记的）补上快照与分组：数据来自登记它们的任务的参数，不联网。
    /// 任务记录已经删除的条目补不了，留给"刷新元数据"。返回补上的条目数。
    ///
    /// 旧任务的参数里没有合集的编号，这些条目只补多P稿件的分组。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）、读写库失败。
    pub async fn library_backfill(&self) -> Result<usize, CoreError> {
        let missing = self.inner.library.items_without_meta().await?;
        if missing.is_empty() {
            return Ok(0);
        }
        self.acquire_engine()?;
        // 同一条目有多个变体时用最后登记的那个任务
        let tasks: BTreeMap<MediaItemId, TaskId> = missing.into_iter().collect();
        let store = self.task_store().await?;
        let mut patches = Vec::new();
        for (item_id, task) in tasks {
            let Some(record) = store.record(task).await? else {
                continue;
            };
            let Ok(spec) = spec_of(&record) else {
                continue;
            };
            patches.push(MetaPatch {
                item_id,
                title: None,
                meta: item_meta(record.content_kind, Source::of(&spec)),
                groups: groups_of(record.content_kind, Source::of(&spec)),
            });
        }
        let mut done = 0;
        while !patches.is_empty() {
            let rest = patches.split_off(patches.len().min(BACKFILL_BATCH));
            let changes = self.inner.library.backfill_meta(patches).await?;
            done += changes.items.len();
            self.publish_library_changes(None, &changes);
            patches = rest;
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use bili23_domain::{LessonIds, Uploader};
    use serde_json::json;

    use super::*;

    fn keys(kind: ContentKind, src: Source<'_>) -> Vec<(String, String)> {
        groups_of(kind, src)
            .into_iter()
            .map(|g| (g.group_key, g.title))
            .collect()
    }

    fn vars(list: &[(&str, NValue)]) -> BTreeMap<String, NValue> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    #[test]
    fn season_and_course_groups() {
        let v = vars(&[
            ("season_id", NValue::Int(9)),
            ("source_title", NValue::Text("标题".into())),
        ]);
        let meta = json!({"poster": "p", "description": "d", "premiered": 5, "styles": ["奇幻"],
                          "uploader": "u", "uploader_uid": 3});
        let item = ParsedItem {
            episode_number: 4,
            cover: "ep".into(),
            lesson: Some(LessonIds {
                course_id: 77,
                lesson_id: 9,
                item_id: 1,
                section_id: 2,
            }),
            ..ParsedItem::default()
        };
        let src = Source {
            vars: &v,
            meta: Some(&meta),
            item: Some(&item),
            cover: "",
        };
        for (kind, key) in [
            (ContentKind::Pgc, "bili:pgc:season:9"),
            (ContentKind::Cheese, "bili:cheese:season:9"),
            // 会员购的 season_id 其实是 lesson_id，按课程归组
            (ContentKind::Lesson, "bili:lesson:course:77"),
        ] {
            assert_eq!(keys(kind, src), [(key.to_owned(), "标题".to_owned())]);
        }
        assert!(keys(ContentKind::Audio, src).is_empty());
        let g = groups_of(ContentKind::Pgc, src).remove(0).meta;
        assert_eq!((g.cover.as_str(), g.pubtime, g.uploader_uid), ("p", 5, 3));
        assert_eq!(g.tags, ["奇幻"]);
        let m = item_meta(ContentKind::Pgc, src);
        assert_eq!((m.cover.as_str(), m.sort_no), ("ep", 4));
        // 全季的简介不记在单集上
        assert_eq!(m.description, "");
    }

    #[test]
    fn ugc_groups_and_meta() {
        let v = vars(&[("collection_title", NValue::Text("合集".into()))]);
        let meta = json!({"description": "稿件简介", "uploader": "u", "uploader_uid": 3,
                          "collection": {"id": 7, "cover": "cc", "description": "合集简介"}});
        let part = ParsedItem {
            aid: 30,
            collection_id: 7,
            in_collection: true,
            part_number: 2,
            titles: [("parent_title".to_owned(), "稿件".to_owned())].into(),
            ..ParsedItem::default()
        };
        let of = |item| Source {
            vars: &v,
            meta: Some(&meta),
            item: Some(item),
            cover: "fallback",
        };
        let got = groups_of(ContentKind::Ugc, of(&part));
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].group_key.as_str(), got[0].title.as_str()),
            ("bili:ugc:collection:7", "合集")
        );
        assert_eq!(got[0].meta.description, "合集简介");
        assert_eq!(
            (got[1].group_key.as_str(), got[1].title.as_str()),
            ("bili:ugc:archive:30", "稿件")
        );
        // 合集里的条目共用打开的那个稿件的元数据，简介不能算到它头上
        let m = item_meta(ContentKind::Ugc, of(&part));
        assert_eq!((m.description.as_str(), m.sort_no), ("", 2));
        assert_eq!(m.cover, "fallback");

        // 元数据里是另一个合集时，不拿它的封面
        let other = ParsedItem {
            collection_id: 8,
            ..part.clone()
        };
        assert_eq!(
            groups_of(ContentKind::Ugc, of(&other))[0].meta.cover,
            String::new()
        );

        let single = ParsedItem {
            aid: 1,
            uploader: Some(Uploader {
                name: "x".into(),
                uid: 5,
            }),
            ..ParsedItem::default()
        };
        assert!(groups_of(ContentKind::Ugc, of(&single)).is_empty());
        let m = item_meta(ContentKind::Ugc, of(&single));
        assert_eq!(
            (m.description.as_str(), m.uploader.as_str(), m.uploader_uid),
            ("稿件简介", "x", 5)
        );
    }
}
