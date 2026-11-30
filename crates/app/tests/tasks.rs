//! App 层的任务用例（P3 清单第 7 项）：任务服务的启动、`task.*`、事件封套、退出。
//! 流水线用假的实现（取流给出假 CDN 上的一个文件；合并与入库只记录调用），正式流水线的端到端测试在第 B9 批。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bili23_api::net::BoxFuture;
use bili23_app::tasks::ConflictDecision;
use bili23_app::{App, AppOptions, Filter, MemorySecrets};
use bili23_domain::{
    ContentKind, CoreError, EventKind, TaskId, TaskListQuery, TaskSort, TaskState,
};
use bili23_download::fallback::{FallbackOutcome, ResolveStep, StreamResolver};
use bili23_download::{
    Candidate, FileSpec, NewTask, ResolveOutcome, TaskContext, TaskPipeline, TaskRecord, Tier,
};
use bili23_testkit::fake_cdn::FakeCdn;
use serde_json::json;
use tokio_util::sync::CancellationToken;

struct OneFile(FileSpec);

impl StreamResolver for OneFile {
    fn resolve(
        &self,
        step: ResolveStep,
    ) -> BoxFuture<'_, Result<Option<Vec<FileSpec>>, CoreError>> {
        let out = (step == ResolveStep::Initial).then(|| vec![self.0.clone()]);
        Box::pin(async move { Ok(out) })
    }
}

struct Pipeline {
    cdn: FakeCdn,
    dir: PathBuf,
}

impl TaskPipeline for Pipeline {
    fn resolve<'a>(
        &'a self,
        ctx: &'a TaskContext,
    ) -> BoxFuture<'a, Result<ResolveOutcome, CoreError>> {
        Box::pin(async move {
            if ctx.record.spec["ask"] == json!(true) && ctx.decision.is_none() {
                return Ok(ResolveOutcome::Ask {
                    question: json!({"kind": "same_variant"}),
                });
            }
            let id = ctx.record.id;
            Ok(ResolveOutcome::Ready {
                resolver: Arc::new(OneFile(FileSpec {
                    key: "video".into(),
                    part_path: self.dir.join(format!("{id}.part")),
                    candidates: vec![Candidate::new(self.cdn.url("a", "o"), Tier::Original)],
                    headers: vec![],
                })),
                final_path: None,
            })
        })
    }

    fn post_process<'a>(
        &'a self,
        _ctx: &'a TaskContext,
        _files: &'a FallbackOutcome,
        _cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<CoreError>, CoreError>> {
        Box::pin(async { Ok(vec![]) })
    }

    fn register<'a>(&'a self, _ctx: &'a TaskContext) -> BoxFuture<'a, Result<(), CoreError>> {
        Box::pin(async { Ok(()) })
    }

    fn discard<'a>(&'a self, _record: &'a TaskRecord) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

fn app(dir: &Path) -> App {
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[download]\nmax_concurrent_tasks = 3\n",
    )
    .unwrap();
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemorySecrets::default())),
        transport: None,
    })
    .unwrap()
}

fn task(i: u32, ask: bool) -> NewTask {
    NewTask {
        id: TaskId::from_u128(u128::from(i) + 1),
        state: TaskState::Queued,
        title: format!("第 {i} 集"),
        content_kind: ContentKind::Ugc,
        source_key: format!("bili:ugc:{i}:1"),
        batch_id: None,
        created_at_ms: i64::from(i),
        preview_path: None,
        spec: json!({"ask": ask}),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 一个生命周期场景按顺序走完更好读
async fn task_service_lifecycle_and_events() {
    let tmp = tempfile::tempdir().unwrap();
    let cdn = FakeCdn::start(&["a"]).await;
    cdn.put("o", vec![7u8; 30_000], None);
    let app = app(tmp.path());
    // 没启动任务服务时，task.* 报内部错误而不是崩溃
    assert!(app.task_counts().await.is_err());
    let pipeline = Arc::new(Pipeline {
        cdn: cdn.clone(),
        dir: tmp.path().join("parts"),
    });
    app.start_tasks(pipeline.clone()).await.unwrap();
    app.start_tasks(pipeline).await.unwrap(); // 重复启动无效果
    let mut sub = app.subscribe(
        Filter {
            kinds: vec![
                EventKind::TasksCreated,
                EventKind::TaskStateChanged,
                EventKind::TaskProgress,
                EventKind::TaskCountsChanged,
                EventKind::TaskQueueDrained,
                EventKind::TasksRemoved,
            ],
            ..Filter::default()
        },
        None,
    );
    let mut tasks: Vec<NewTask> = (0..5).map(|i| task(i, false)).collect();
    tasks.push(task(5, true));
    app.create_tasks(tasks).await.unwrap();

    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let e = tokio::time::timeout(Duration::from_secs(10), sub.recv())
            .await
            .unwrap()
            .unwrap();
        seen.push(e.kind);
        if e.kind == EventKind::TaskStateChanged
            && e.payload["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["to"] == "awaiting_decision")
        {
            // 回答查重问题后，它也会完成
            let r = app
                .task_resolve_conflicts(vec![ConflictDecision {
                    id: TaskId::from_u128(6),
                    answer: json!({"choice": "redownload"}),
                }])
                .await
                .unwrap();
            assert!(r.is_empty());
        }
        if e.kind == EventKind::TaskQueueDrained {
            let counts = app.task_counts().await.unwrap();
            if counts.get(&TaskState::Completed) == Some(&6) {
                break;
            }
        }
        assert!(Instant::now() < deadline);
    }
    assert_eq!(seen[0], EventKind::TasksCreated);
    assert!(seen.contains(&EventKind::TaskProgress));
    assert!(seen.contains(&EventKind::TaskCountsChanged));

    let page = app
        .task_list(TaskListQuery {
            sort: TaskSort::Title,
            descending: false,
            limit: 4,
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(page.items.len(), 4);
    assert_eq!(page.items[0].title, "第 0 集");
    assert!(page.next.is_some());
    assert_eq!(page.items[0].done_bytes, 30_000);
    let one = app.task_get(TaskId::from_u128(1)).await.unwrap().unwrap();
    assert_eq!(one.state, TaskState::Completed);

    // 已完成的任务不能暂停；删除只删记录
    let r = app.task_pause(vec![TaskId::from_u128(1)]).await.unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].error.context["state"], "completed");
    let one = vec![TaskId::from_u128(1)];
    assert_eq!(app.task_resume(one.clone()).await.unwrap().len(), 1);
    assert_eq!(app.task_cancel(one.clone()).await.unwrap().len(), 1);
    assert_eq!(app.task_retry(one).await.unwrap().len(), 1);
    assert!(
        app.task_remove(vec![TaskId::from_u128(1)])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(app.task_get(TaskId::from_u128(1)).await.unwrap().is_none());
    assert!(
        tmp.path()
            .join("parts")
            .join(format!("{}.part", TaskId::from_u128(1)))
            .exists()
    );
    let e = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let e = sub.recv().await.unwrap();
            if e.kind == EventKind::TasksRemoved {
                return e;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(e.payload["ids"][0], TaskId::from_u128(1).to_string());

    app.task_apply_limits();
    let t = Instant::now();
    app.shutdown(Duration::from_secs(2)).await;
    assert!(t.elapsed() < Duration::from_secs(3));
}
