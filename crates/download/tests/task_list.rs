//! `task.list` 的排序、筛选与键集分页（ledger 第 4、5 行；P3 清单第 1 项）。

use std::time::{Duration, Instant};

use bili23_domain::{ContentKind, ErrorCode, TaskId, TaskListQuery, TaskSort, TaskState};
use bili23_download::{NewTask, TaskStore};
use serde_json::json;

const STATES: [TaskState; 4] = [
    TaskState::Queued,
    TaskState::Completed,
    TaskState::Failed,
    TaskState::CompletedWithWarnings,
];

fn task(i: u32) -> NewTask {
    NewTask {
        id: TaskId::from_u128(u128::from(i) + 1),
        state: TaskState::Queued,
        // 标题有大量重复，检验同键时按 rid 稳定排序；`%`、`_` 用来检验 LIKE 的转义
        title: format!(
            "{} 第{}集",
            ["Alpha", "beta", "Gamma_%"][i as usize % 3],
            i % 7
        ),
        content_kind: ContentKind::Ugc,
        source_key: format!("bili:ugc:{i}:1"),
        batch_id: None,
        created_at_ms: 1_000 + i64::from(i),
        preview_path: None,
        spec: json!({}),
    }
}

async fn seeded(n: u32) -> (tempfile::TempDir, TaskStore) {
    let dir = tempfile::tempdir().unwrap();
    let (store, report) = TaskStore::open(&dir.path().join("tasks.db")).unwrap();
    assert!(report.created);
    store.insert_many((0..n).map(task).collect()).await.unwrap();
    for i in 0..n {
        let state = STATES[i as usize % STATES.len()];
        if state != TaskState::Queued {
            // 完成时间有重复（每 5 个一组）
            let at = 50_000 + i64::from(i / 5);
            store
                .set_state(TaskId::from_u128(u128::from(i) + 1), state, at)
                .await
                .unwrap();
        }
    }
    (dir, store)
}

async fn collect_all(store: &TaskStore, base: TaskListQuery) -> Vec<String> {
    let mut out = Vec::new();
    let mut q = base;
    loop {
        let page = store.list(q.clone()).await.unwrap();
        assert!(page.items.len() <= q.limit as usize);
        out.extend(page.items.iter().map(|t| t.id.to_string()));
        match page.next {
            Some(next) => q.after = Some(next),
            None => break,
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn keyset_pages_cover_everything_once_in_order() {
    let (_dir, store) = seeded(233).await;
    for sort in [TaskSort::Created, TaskSort::Completed, TaskSort::Title] {
        for descending in [true, false] {
            for states in [
                vec![],
                vec![TaskState::Completed, TaskState::CompletedWithWarnings],
            ] {
                let full = TaskListQuery {
                    states: states.clone(),
                    sort,
                    descending,
                    limit: 1000,
                    ..TaskListQuery::default()
                };
                let expected = store.list(full.clone()).await.unwrap();
                assert!(expected.next.is_none());
                let paged = collect_all(&store, TaskListQuery { limit: 7, ..full }).await;
                let ids: Vec<String> = expected.items.iter().map(|t| t.id.to_string()).collect();
                assert_eq!(paged, ids, "{sort:?} desc={descending} states={states:?}");
                for w in expected.items.windows(2) {
                    let ord = match sort {
                        TaskSort::Created => w[0].created_at_ms.cmp(&w[1].created_at_ms),
                        TaskSort::Completed => w[0].completed_at_ms.cmp(&w[1].completed_at_ms),
                        TaskSort::Title => {
                            w[0].title.to_lowercase().cmp(&w[1].title.to_lowercase())
                        }
                    };
                    if descending {
                        assert_ne!(ord, std::cmp::Ordering::Less);
                    } else {
                        assert_ne!(ord, std::cmp::Ordering::Greater);
                    }
                }
                // 233 个任务中每 4 个有 2 个是"已完成"类：0..233 中 i % 4 ∈ {1, 3} 的个数
                let finished = (0..233u32).filter(|i| i % 4 == 1 || i % 4 == 3).count();
                let total = if sort == TaskSort::Completed || !states.is_empty() {
                    finished
                } else {
                    233
                };
                assert_eq!(ids.len(), total, "{sort:?} {states:?}");
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn filter_text_counts_get_and_errors() {
    let (_dir, store) = seeded(40).await;
    let page = store
        .list(TaskListQuery {
            text: Some("ma_%".into()),
            limit: 100,
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    assert!(!page.items.is_empty());
    assert!(page.items.iter().all(|t| t.title.starts_with("Gamma_%")));
    let page = store
        .list(TaskListQuery {
            text: Some("BETA".into()),
            limit: 100,
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    assert!(!page.items.is_empty());
    assert!(page.items.iter().all(|t| t.title.starts_with("beta")));

    let counts = store.counts().await.unwrap();
    assert_eq!(counts.values().sum::<u64>(), 40);
    assert_eq!(counts[&TaskState::Queued], 10);

    let one = store.get(TaskId::from_u128(2)).await.unwrap().unwrap();
    assert_eq!(one.state, TaskState::Completed);
    assert!(one.completed_at_ms.is_some());
    // 离开完成状态时清除完成时间
    store.set_state(one.id, TaskState::Queued, 9).await.unwrap();
    assert!(
        store
            .get(one.id)
            .await
            .unwrap()
            .unwrap()
            .completed_at_ms
            .is_none()
    );
    assert!(store.get(TaskId::from_u128(999)).await.unwrap().is_none());
    let err = store
        .set_state(TaskId::from_u128(999), TaskState::Failed, 1)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ArgInvalid);

    // 游标与查询不符、格式错误、limit 越界
    let first = store
        .list(TaskListQuery {
            limit: 5,
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    let err = store
        .list(TaskListQuery {
            sort: TaskSort::Title,
            after: first.next.clone(),
            limit: 5,
            ..TaskListQuery::default()
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ArgInvalid);
    for bad in ["x", r#"{"v":2,"s":"created","d":true,"k":1,"r":1}"#] {
        let err = store
            .list(TaskListQuery {
                after: Some(bad.into()),
                ..TaskListQuery::default()
            })
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::ArgInvalid);
    }
    let err = store
        .list(TaskListQuery {
            limit: 0,
            ..TaskListQuery::default()
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ArgInvalid);
    // ID 重复时整批回滚
    let err = store
        .insert_many(vec![task(100), task(0)])
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::IoDatabase);
    assert!(store.get(TaskId::from_u128(101)).await.unwrap().is_none());
}

async fn completed_first_page(n: u32) -> Duration {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = TaskStore::open(&dir.path().join("tasks.db")).unwrap();
    store
        .insert_many(
            (0..n)
                .map(|i| NewTask {
                    state: TaskState::Completed,
                    ..task(i)
                })
                .collect(),
        )
        .await
        .unwrap();
    store
        .db()
        .write(|c| {
            c.execute("UPDATE tasks SET completed_at = created_at", [])
                .map_err(|e| bili23_store::sqlite::db_err("tasks.db", &e))
        })
        .await
        .unwrap();
    let q = TaskListQuery {
        states: vec![TaskState::Completed, TaskState::CompletedWithWarnings],
        sort: TaskSort::Completed,
        limit: 100,
        ..TaskListQuery::default()
    };
    store.list(q.clone()).await.unwrap(); // 预热：打开读连接、准备语句
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let page = store.list(q.clone()).await.unwrap();
        best = best.min(t.elapsed());
        assert_eq!(page.items.len(), 100);
    }
    best
}

/// 1 万条已完成任务时首批 100 条的耗时（R7 §2.3 的 2.22 为 2.38 ms）。CI 上只做宽松断言。
#[tokio::test(flavor = "multi_thread")]
async fn first_page_of_10k_completed_is_fast() {
    let t = completed_first_page(10_000).await;
    assert!(t.as_millis() < 50, "首批 100 条用了 {t:?}");
}

/// 本机手动：1 万与 10 万两档的首批耗时，验证首屏与总量无关。
///
/// `cargo nextest run -p bili23-download --release --run-ignored only -E 'test(first_page_scaling)' --no-capture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "本机手动运行的性能对照"]
async fn first_page_scaling() {
    let small = completed_first_page(10_000).await;
    let large = completed_first_page(100_000).await;
    println!("首批 100 条：1 万条 {small:?}，10 万条 {large:?}");
    assert!(small.as_micros() <= 5_000);
    assert!(large.as_micros() <= 5_000);
}

/// 摘要中的 UP 主与页面地址取自任务规格：条目自己的 UP 主优先，没有时用来源元数据里的。
#[tokio::test]
async fn summary_reads_spec() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = TaskStore::open(&dir.path().join("tasks.db")).unwrap();
    let specs = [
        json!({"item": {"uploader": {"name": "条目作者", "uid": 1}, "url": "https://www.bilibili.com/video/BV1"},
               "meta": {"uploader": "来源作者"}}),
        json!({"item": {"uploader": null, "url": ""}, "meta": {"uploader": "来源作者"}}),
        json!({"item": {"uploader": {"name": "", "uid": 0}}, "meta": {"uploader": null}}),
    ];
    let tasks = (0..)
        .zip(specs)
        .map(|(i, spec)| NewTask { spec, ..task(i) });
    store.insert_many(tasks.collect()).await.unwrap();
    let page = store
        .list(TaskListQuery {
            descending: false,
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    let got: Vec<_> = page
        .items
        .iter()
        .map(|t| (t.uploader.as_deref(), t.url.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            (Some("条目作者"), Some("https://www.bilibili.com/video/BV1")),
            (Some("来源作者"), None),
            (None, None),
        ]
    );
}
