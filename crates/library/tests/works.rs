//! 媒体库 L2 的测试（P6 清单第 1、2 项）：v1 → v2 迁移、元数据快照、按作品归并与查询、状态缓存。

// 每个场景一条完整的流程
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bili23_domain::{
    CheckScope, ContentKind, CoreError, ErrorCode, FileRole, ItemStatus, LibraryListQuery,
    LibraryWorksQuery, MediaItemId, MediaMeta, RemoveFiles, TaskId, VariantKind, VariantProfile,
    WorkKind, WorkSort,
};
use bili23_library::works::MetaPatch;
use bili23_library::{
    GroupRef, Library, LibraryConfig, Ports, RegFile, Registration, Reveal, Trash, VolumeId,
    VolumeProbe, schema,
};
use bili23_store::sqlite::{Db, DbSpec, rusqlite};
use tokio_util::sync::CancellationToken;

struct Plain;

impl VolumeProbe for Plain {
    fn volume_of(&self, _: &Path) -> Option<VolumeId> {
        Some(VolumeId {
            id: "local".into(),
            mount: "/".into(),
        })
    }
}
impl Trash for Plain {
    fn trash(&self, path: &Path) -> Result<(), CoreError> {
        std::fs::remove_file(path).unwrap();
        Ok(())
    }
}
impl Reveal for Plain {
    fn reveal_file(&self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
    fn open_dir(&self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
}

fn open(db: &Path) -> (Library, bili23_store::sqlite::OpenReport) {
    let p = Arc::new(Plain);
    Library::open(
        db,
        Ports {
            volume: p.clone(),
            trash: p.clone(),
            reveal: p,
        },
        LibraryConfig::default(),
    )
    .unwrap()
}

struct New<'a> {
    n: u128,
    key: &'a str,
    kind: ContentKind,
    title: &'a str,
    groups: Vec<GroupRef>,
    meta: MediaMeta,
}

/// 登记一个条目，主文件写在 `root/{n}.mp4`。
async fn add(lib: &Library, root: &Path, new: New<'_>) -> (MediaItemId, PathBuf) {
    let main = root.join(format!("{}.mp4", new.n));
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(&main, new.key).unwrap();
    let (out, _) = lib
        .register(Registration {
            task_id: TaskId::from_u128(new.n),
            source_key: new.key.into(),
            content_kind: new.kind,
            title: new.title.into(),
            groups: new.groups,
            meta: new.meta,
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: i64::try_from(new.n).unwrap(),
            download_root: root.to_path_buf(),
            files: vec![RegFile {
                path: main.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    (out.item_id, main)
}

fn group(key: &str, title: &str) -> GroupRef {
    GroupRef {
        group_key: key.into(),
        title: title.into(),
        ..GroupRef::default()
    }
}

fn titles(p: &bili23_domain::LibraryWorksPage) -> Vec<&str> {
    p.works.iter().map(|w| w.title.as_str()).collect()
}

/// 一季番剧两集、一个合集（其中一个稿件是多P）、一个单独的多P稿件、一个单个视频。
async fn sample(lib: &Library, root: &Path) -> Vec<(MediaItemId, PathBuf)> {
    let mut out = Vec::new();
    let season = GroupRef {
        meta: MediaMeta {
            cover: "poster".into(),
            description: "全季简介".into(),
            pubtime: 50,
            ..MediaMeta::default()
        },
        ..group("bili:pgc:season:1", "Beta 番剧")
    };
    for (n, ep, no) in [(1, 102, 2), (2, 101, 1)] {
        out.push(
            add(
                lib,
                root,
                New {
                    n,
                    key: &format!("bili:pgc:ep:{ep}"),
                    kind: ContentKind::Pgc,
                    title: &format!("第{no}话"),
                    groups: vec![season.clone()],
                    meta: MediaMeta {
                        cover: "ep".into(),
                        sort_no: no,
                        ..MediaMeta::default()
                    },
                },
            )
            .await,
        );
    }
    let coll = group("bili:ugc:collection:7", "alpha 合集");
    let archive = group("bili:ugc:archive:30", "多P稿件");
    // 先登记多P稿件的组，再登记合集：归入哪个组不看先后
    for (n, key, title, groups, pubtime, no) in [
        (
            3,
            "bili:ugc:30:2",
            "P2",
            vec![archive.clone(), coll.clone()],
            10,
            2,
        ),
        (4, "bili:ugc:30:1", "P1", vec![archive, coll.clone()], 10, 1),
        (5, "bili:ugc:20:1", "早一点的稿件", vec![coll], 5, 0),
        (
            6,
            "bili:ugc:40:1",
            "独立P1",
            vec![group("bili:ugc:archive:40", "Gamma 多P")],
            99,
            1,
        ),
        (7, "bili:ugc:50:1", "delta 单个", vec![], 70, 0),
    ] {
        out.push(
            add(
                lib,
                root,
                New {
                    n,
                    key,
                    kind: ContentKind::Ugc,
                    title,
                    groups,
                    meta: MediaMeta {
                        cover: format!("c{n}"),
                        uploader: if n == 7 { "Zoe".into() } else { "某UP".into() },
                        uploader_uid: 9,
                        pubtime,
                        sort_no: no,
                        duration: 60,
                        ..MediaMeta::default()
                    },
                },
            )
            .await,
        );
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn works_group_filter_sort_and_page() {
    let dir = tempfile::tempdir().unwrap();
    let (lib, _) = open(&dir.path().join("library.db"));
    let root = dir.path().join("dl");
    let items = sample(&lib, &root).await;
    let q = LibraryWorksQuery::default;

    let all = lib.works(q()).await.unwrap();
    assert_eq!(
        titles(&all),
        ["delta 单个", "Gamma 多P", "alpha 合集", "Beta 番剧"]
    );
    assert_eq!((all.total, all.library_items), (4, 7));
    let kinds: Vec<WorkKind> = all.works.iter().map(|w| w.kind).collect();
    assert_eq!(
        kinds,
        [
            WorkKind::Single,
            WorkKind::Archive,
            WorkKind::Collection,
            WorkKind::Season
        ]
    );
    let season = &all.works[3];
    assert_eq!(
        (season.cover.as_str(), season.item_count, season.pubtime),
        ("poster", 2, 50)
    );
    // 组没有自己的封面与 UP 主时，用第一个条目的
    let coll = &all.works[2];
    assert_eq!(
        (coll.cover.as_str(), coll.uploader.as_str(), coll.item_count),
        ("c3", "某UP", 3)
    );
    assert_eq!(all.works[0].item_id, Some(items[6].0));

    // 排序与反向；UP 主未知的（番剧）排在最后
    let sorted = |sort, reverse| {
        let lib = &lib;
        async move {
            let p = lib
                .works(LibraryWorksQuery {
                    sort,
                    reverse,
                    ..q()
                })
                .await
                .unwrap();
            p.works.into_iter().map(|w| w.title).collect::<Vec<_>>()
        }
    };
    let by_title = sorted(WorkSort::Title, false).await;
    assert_eq!(
        by_title,
        ["alpha 合集", "Beta 番剧", "delta 单个", "Gamma 多P"]
    );
    let mut rev = sorted(WorkSort::Title, true).await;
    rev.reverse();
    assert_eq!(rev, by_title);
    assert_eq!(
        sorted(WorkSort::Uploader, false).await,
        ["delta 单个", "Gamma 多P", "alpha 合集", "Beta 番剧"]
    );
    assert_eq!(
        sorted(WorkSort::Pubtime, false).await,
        ["Gamma 多P", "delta 单个", "Beta 番剧", "alpha 合集"]
    );

    // 文字：作品标题、条目标题、UP 主，不分大小写
    for (text, want) in [
        ("BETA", vec!["Beta 番剧"]),
        ("第2话", vec!["Beta 番剧"]),
        ("zoe", vec!["delta 单个"]),
        ("没有这个", vec![]),
    ] {
        let p = lib
            .works(LibraryWorksQuery {
                text: Some(text.into()),
                ..q()
            })
            .await
            .unwrap();
        assert_eq!(titles(&p), want, "{text}");
        assert_eq!(p.library_items, 7);
    }
    let pgc = lib
        .works(LibraryWorksQuery {
            content_kind: Some(ContentKind::Pgc),
            ..q()
        })
        .await
        .unwrap();
    assert_eq!(titles(&pgc), ["Beta 番剧"]);

    // 平铺与分页
    let flat = lib
        .works(LibraryWorksQuery {
            flat: true,
            offset: 5,
            limit: 5,
            ..q()
        })
        .await
        .unwrap();
    assert_eq!((flat.total, flat.works.len()), (7, 2));
    assert!(flat.works.iter().all(|w| w.kind == WorkKind::Single));
    assert_eq!(
        lib.works(LibraryWorksQuery { limit: 0, ..q() })
            .await
            .unwrap_err()
            .code,
        ErrorCode::ArgInvalid
    );

    // 详情：番剧按集号，合集按发布时间再按分P号
    let d = lib.work(&season.work_id).await.unwrap();
    let names: Vec<&str> = d.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(names, ["第1话", "第2话"]);
    assert_eq!(d.meta.description, "全季简介");
    let d = lib.work(&coll.work_id).await.unwrap();
    let names: Vec<&str> = d.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(names, ["早一点的稿件", "P1", "P2"]);
    assert_eq!(d.items[1].archive_title.as_deref(), Some("多P稿件"));
    assert_eq!(d.items[0].archive_title, None);
    let d = lib.work(&all.works[0].work_id).await.unwrap();
    assert_eq!((d.items.len(), d.work.uploader_uid), (1, 9));
    for (id, code) in [
        ("g:999", ErrorCode::LibNotFound),
        ("x", ErrorCode::ArgInvalid),
    ] {
        assert_eq!(lib.work(id).await.unwrap_err().code, code, "{id}");
    }
    let ids = lib
        .items_of_works(vec![season.work_id.clone(), all.works[0].work_id.clone()])
        .await
        .unwrap();
    assert_eq!(ids, [items[1].0, items[0].0, items[6].0]);
    // 已经不在的作品跳过，不影响其余的；作品 ID 无效仍然报错
    let gone = "i:med_0190f5a0000070008000000000000001";
    let ids = lib
        .items_of_works(vec!["g:999".into(), gone.into(), season.work_id.clone()])
        .await
        .unwrap();
    assert_eq!(ids, [items[1].0, items[0].0]);
    assert!(lib.items_of_works(vec!["x".into()]).await.is_err());
    // 列表变化后核对勾选：不在库中的、不再符合条件的都不算
    let pgc = LibraryWorksQuery {
        content_kind: Some(ContentKind::Pgc),
        ..q()
    };
    let picked = vec![coll.work_id.clone(), season.work_id.clone(), "g:999".into()];
    let left = lib.still_listed(pgc, picked).await.unwrap();
    assert_eq!(left, [season.work_id.as_str()]);
    // 按条件选取：不受查询中的页大小限制
    let q = LibraryWorksQuery {
        limit: 1,
        ..LibraryWorksQuery::default()
    };
    // 条目详情写明所属的作品
    let it = lib.item(&items[0].0.to_string()).await.unwrap();
    let w = lib.work(&it.work_id).await.unwrap();
    assert!(w.items.iter().any(|x| x.item_id == items[0].0));
    let ids = lib
        .select(bili23_domain::WorkSelection::Query { query: q })
        .await
        .unwrap();
    assert_eq!(ids.len(), items.len());
}

/// 状态缓存随文件状态、登记、删除更新；空了的组不留下。
#[tokio::test(flavor = "multi_thread")]
async fn status_cache_follows_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (lib, _) = open(&dir.path().join("library.db"));
    let root = dir.path().join("dl");
    let items = sample(&lib, &root).await;
    let works = |status| {
        let lib = &lib;
        async move {
            lib.works(LibraryWorksQuery {
                status,
                ..LibraryWorksQuery::default()
            })
            .await
            .unwrap()
        }
    };
    let before = works(None).await;
    assert_eq!((before.counts.all, before.counts.complete), (4, 4));

    std::fs::remove_file(&items[0].1).unwrap();
    lib.check(CheckScope::All, true, &CancellationToken::new(), &|_, _| {})
        .await
        .unwrap();
    let p = works(Some(ItemStatus::Missing)).await;
    assert_eq!(titles(&p), ["Beta 番剧"]);
    assert_eq!(
        (p.works[0].status, p.works[0].missing_count),
        (ItemStatus::Partial, 1)
    );
    // 各状态的数量不受状态条件影响
    assert_eq!(
        (p.counts.all, p.counts.complete, p.counts.missing),
        (4, 3, 1)
    );
    let list = lib.list(LibraryListQuery::default()).await.unwrap();
    let it = list.items.iter().find(|i| i.item_id == items[0].0).unwrap();
    assert_eq!(it.status, ItemStatus::Missing);

    // 文件回来
    std::fs::write(&items[0].1, "bili:pgc:ep:102").unwrap();
    lib.check(CheckScope::All, true, &CancellationToken::new(), &|_, _| {})
        .await
        .unwrap();
    assert_eq!(works(None).await.counts.complete, 4);

    // 删掉一季的全部条目，组也没有了
    let season = works(None).await.works[3].work_id.clone();
    lib.remove_records(vec![items[0].0, items[1].0], RemoveFiles::None)
        .await
        .unwrap();
    assert_eq!(works(None).await.total, 3);
    assert_eq!(
        lib.work(&season).await.unwrap_err().code,
        ErrorCode::LibNotFound
    );
}

/// 重新登记或补录时，未知的字段不冲掉旧值。
#[tokio::test(flavor = "multi_thread")]
async fn metadata_merges_and_backfills() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    let root = dir.path().join("dl");
    let (lib, _) = open(&db);
    let (id, _) = add(
        &lib,
        &root,
        New {
            n: 1,
            key: "bili:ugc:1:1",
            kind: ContentKind::Ugc,
            title: "t",
            groups: vec![],
            meta: MediaMeta {
                cover: "old".into(),
                description: "简介".into(),
                pubtime: 3,
                ..MediaMeta::default()
            },
        },
    )
    .await;
    assert!(lib.items_without_meta().await.unwrap().is_empty());
    let patch = |item_id, cover: &str| MetaPatch {
        item_id,
        title: Some(String::new()),
        meta: MediaMeta {
            cover: cover.into(),
            tags: vec!["标签".into()],
            ..MediaMeta::default()
        },
        groups: vec![group("bili:ugc:archive:1", "稿件")],
    };
    let ch = lib
        .backfill_meta(vec![
            patch(id, "new"),
            patch(MediaItemId::from_u128(77), "x"),
        ])
        .await
        .unwrap();
    assert_eq!(ch.items, [id]);
    let it = lib.item(&id.to_string()).await.unwrap();
    assert_eq!(it.title, "t");
    assert_eq!(
        (it.meta.cover.as_str(), it.meta.description.as_str()),
        ("new", "简介")
    );
    assert_eq!((it.meta.pubtime, it.meta.tags.len()), (3, 1));
    let w = lib.works(LibraryWorksQuery::default()).await.unwrap();
    assert_eq!(
        (w.works[0].kind, w.works[0].title.as_str()),
        (WorkKind::Archive, "稿件")
    );
}

/// 用 v1 的脚本建库并写入旧记录。
fn v1(db: &Path, sql: &str) {
    let spec = DbSpec {
        migrations: schema::SPEC.migrations.split_at(1).0,
        ..schema::SPEC
    };
    drop(Db::open(db, &spec).unwrap());
    rusqlite::Connection::open(db)
        .unwrap()
        .execute_batch(sql)
        .unwrap();
}

/// 升级：课程从番剧的组键下移出（含组级文件），番剧不受影响，状态在首次查询时算出。
#[tokio::test(flavor = "multi_thread")]
async fn v1_upgrade_moves_courses() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    let id = |n: u128| MediaItemId::from_u128(n).to_string();
    let task = TaskId::from_u128(5);
    let mut sql = String::from(
        "INSERT INTO roots (root_id, path, volume_id) VALUES (1, 'D:/x', 'local');
         INSERT INTO groups (group_id, group_key, title) VALUES
            (1, 'bili:pgc:season:10', '番剧'), (2, 'bili:pgc:season:20', '课堂'),
            (3, 'bili:pgc:season:30', '会员购');
         INSERT INTO files (file_id, root_id, rel_path, role, size, mtime, state) VALUES
            (1, 1, 'a.mp4', 'main', 1, 0, 'present'), (2, 1, 'tvshow.nfo', 'tvshow_nfo', 1, 0, 'present');
         INSERT INTO file_links (file_id, group_id) VALUES (2, 2);\n",
    );
    for (n, key, kind, g) in [
        (1, "bili:pgc:ep:1", "pgc", 1),
        (2, "bili:cheese:ep:2", "cheese", 2),
        (3, "bili:lesson:77:5", "lesson", 3),
        (4, "bili:lesson:77:6", "lesson", 3),
    ] {
        use std::fmt::Write as _;
        writeln!(
            sql,
            "INSERT INTO items (item_id, source_key, content_kind, title, first_added_at)
                 VALUES ('{0}', '{key}', '{kind}', 'i{n}', {n});
             INSERT INTO item_groups (item_id, group_id) VALUES ('{0}', {g});",
            id(n)
        )
        .unwrap();
    }
    v1(&db, &sql);
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO variants (variant_id, item_id, profile, embedded, completed_at, task_id)
                 VALUES (1, '{}', '{{\"kind\":\"av\"}}', '[]', 0, '{task}');
             INSERT INTO file_links (file_id, variant_id) VALUES (1, 1);",
            id(1)
        ))
        .unwrap();

    let (lib, report) = open(&db);
    assert!(!report.created);
    let page = lib
        .works(LibraryWorksQuery {
            sort: WorkSort::Title,
            ..LibraryWorksQuery::default()
        })
        .await
        .unwrap();
    let got: Vec<(&str, WorkKind, u32, ItemStatus)> = page
        .works
        .iter()
        .map(|w| (w.title.as_str(), w.kind, w.item_count, w.status))
        .collect();
    assert_eq!(
        got,
        [
            ("会员购", WorkKind::Course, 2, ItemStatus::Missing),
            ("番剧", WorkKind::Season, 1, ItemStatus::Complete),
            ("课堂", WorkKind::Course, 1, ItemStatus::Missing),
        ]
    );
    let course = lib.work(&page.works[2].work_id).await.unwrap();
    assert_eq!(course.files.len(), 1);
    assert_eq!(
        lib.items_without_meta().await.unwrap(),
        [(MediaItemId::from_u128(1), task)]
    );
    drop(lib);
    let keys: Vec<String> = rusqlite::Connection::open(&db)
        .unwrap()
        .prepare("SELECT group_key FROM groups ORDER BY group_key")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        keys,
        [
            "bili:cheese:season:20",
            "bili:lesson:course:77",
            "bili:pgc:season:10"
        ]
    );
}

/// 规模：1 万个条目、5 万个文件。预算（release）：首页与切换筛选各 100 ms 以内，查 1000 个来源键 50 ms 以内。
#[tokio::test(flavor = "multi_thread")]
async fn works_scale() {
    const ITEMS: u32 = 10_000;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    drop(open(&db));
    {
        let mut c = rusqlite::Connection::open(&db).unwrap();
        let tx = c.transaction().unwrap();
        tx.execute(
            "INSERT INTO roots (root_id, path, volume_id) VALUES (1, 'D:/x', 'local')",
            [],
        )
        .unwrap();
        for g in 0..ITEMS / 10 {
            tx.execute(
                "INSERT INTO groups (group_id, group_key, title) VALUES (?1, ?2, ?3)",
                rusqlite::params![g + 1, format!("bili:pgc:season:{g}"), format!("作品 {g}")],
            )
            .unwrap();
        }
        for n in 0..ITEMS {
            let id = MediaItemId::from_u128(u128::from(n) + 1).to_string();
            // 一半归入组，一半是单个条目
            let g = (n % 2 == 0).then_some(n / 10 + 1);
            tx.execute(
                "INSERT INTO items (item_id, source_key, content_kind, title, first_added_at, cover,
                     uploader, pubtime, primary_group)
                 VALUES (?1, ?2, 'ugc', ?3, ?4, 'https://example.invalid/cover.jpg', ?5, ?4, ?6)",
                rusqlite::params![
                    id,
                    format!("bili:ugc:{n}:1"),
                    format!("条目标题 {n}"),
                    n,
                    format!("UP {}", n % 97),
                    g
                ],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO variants (variant_id, item_id, profile, embedded, completed_at)
                 VALUES (?1, ?2, '{\"kind\":\"av\"}', '[]', 0)",
                rusqlite::params![n + 1, id],
            )
            .unwrap();
            for f in 0..5 {
                let fid = n * 5 + f + 1;
                let state = if n % 20 == 0 && f == 0 {
                    "missing"
                } else {
                    "present"
                };
                tx.execute(
                    "INSERT INTO files (file_id, root_id, rel_path, role, size, mtime, state)
                     VALUES (?1, 1, ?2, ?3, 1, 0, ?4)",
                    rusqlite::params![
                        fid,
                        format!("d/{n}/{f}.x"),
                        if f == 0 { "main" } else { "cover" },
                        state
                    ],
                )
                .unwrap();
                tx.execute(
                    "INSERT INTO file_links (file_id, variant_id) VALUES (?1, ?2)",
                    rusqlite::params![fid, n + 1],
                )
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }
    let (lib, _) = open(&db);
    let t = Instant::now();
    let first = lib.works(LibraryWorksQuery::default()).await.unwrap();
    let cold = t.elapsed();
    assert_eq!(first.library_items, ITEMS);
    assert_eq!(first.counts.missing, 500);

    let mut slowest = std::time::Duration::ZERO;
    for (name, q) in [
        ("首页", LibraryWorksQuery::default()),
        (
            "按状态",
            LibraryWorksQuery {
                status: Some(ItemStatus::Missing),
                ..LibraryWorksQuery::default()
            },
        ),
        (
            "搜索",
            LibraryWorksQuery {
                text: Some("标题 99".into()),
                sort: WorkSort::Uploader,
                ..LibraryWorksQuery::default()
            },
        ),
        (
            "平铺按标题",
            LibraryWorksQuery {
                flat: true,
                sort: WorkSort::Title,
                offset: 9000,
                ..LibraryWorksQuery::default()
            },
        ),
    ] {
        // 每种查询连测 5 次，按最慢的一次算
        let mut worst = std::time::Duration::ZERO;
        for _ in 0..5 {
            let t = Instant::now();
            lib.works(q.clone()).await.unwrap();
            worst = worst.max(t.elapsed());
        }
        println!("{name}：{worst:?}");
        slowest = slowest.max(worst);
    }
    // 与 `lookup_scale` 相同的口径：先查一次，再取 5 次中最快的；第一次的耗时另外打印
    let keys: Vec<String> = (0..1000).map(|n| format!("bili:ugc:{}:1", n * 7)).collect();
    let mut times = Vec::new();
    for _ in 0..6 {
        let t = Instant::now();
        lib.lookup(keys.clone()).await.unwrap();
        times.push(t.elapsed());
    }
    let best = times[1..].iter().min().copied().unwrap();
    println!(
        "状态缓存首次补算 {cold:?}；lookup 1000 键：第一次 {:?}，最快 {best:?}",
        times[0]
    );
    if !cfg!(debug_assertions) {
        assert!(slowest.as_millis() < 100, "{slowest:?}");
        assert!(best.as_millis() < 50, "{best:?}");
    }
}
