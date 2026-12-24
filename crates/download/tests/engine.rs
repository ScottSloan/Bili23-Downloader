//! 调度器的测试（P3 清单第 7 项）：名额、各种操作、自动重试、启动恢复、1600 个任务的事件频率、随机操作下的一致性。
//! 下载走本机回环上的假 CDN；合并与登记用假的流水线记录调用。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)] // 测试数据很小；场景写在一个函数里更好读

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_api::net::{BoxFuture, HttpConfig, ProxyConfig, Purpose, StreamClient};
use bili23_domain::{
    ContentKind, CoreError, ErrorCode, TaskId, TaskListQuery, TaskProgress, TaskState,
    TaskTransition,
};
use bili23_download::cdn::{Candidate, HostHealth, Tier};
use bili23_download::fallback::{FallbackOutcome, ResolveStep, StreamResolver};
use bili23_download::fetch::{FetchConfig, Fetcher, FileSpec};
use bili23_download::integrity::md5_hex;
use bili23_download::{
    Decision, Engine, EngineConfig, EngineObserver, NewTask, RateLimiter, ResolveOutcome,
    TaskContext, TaskPipeline, TaskRecord, TaskStore,
};
use bili23_testkit::fake_cdn::{Behavior, FakeCdn};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn client(purpose: Purpose) -> StreamClient {
    let mut cfg = HttpConfig::new(purpose, ProxyConfig::Disabled, "bili23-test");
    cfg.connect_timeout = Duration::from_secs(2);
    cfg.read_timeout = Duration::from_secs(2);
    if purpose == Purpose::Probe {
        cfg.total_timeout = Some(Duration::from_secs(2));
    }
    cfg.max_idle_per_host = 32;
    StreamClient::new(&cfg).unwrap()
}

fn fetcher() -> Fetcher {
    Fetcher::new(
        client(Purpose::Download),
        client(Purpose::Probe),
        Arc::new(HostHealth::default()),
        Arc::new(RateLimiter::new(None)),
    )
}

fn engine_cfg() -> EngineConfig {
    EngineConfig {
        max_downloads: 2,
        max_post: 1,
        auto_retry_max: 2,
        retry_base: Duration::from_millis(50),
        retry_cap: Duration::from_millis(200),
        fetch: FetchConfig {
            connections: 2,
            chunk_size: 16 * 1024,
            persist_interval: Duration::from_millis(50),
            retry_backoff: Duration::from_millis(10),
            ..FetchConfig::default()
        },
        other_codec: false,
        tick: Duration::from_millis(50),
        start_held: false,
    }
}

/// 解析器：只有第一步，给出一个文件。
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

#[derive(Default)]
struct Pipeline {
    cdn: Mutex<Option<FakeCdn>>,
    dir: PathBuf,
    resolve_failures: Mutex<HashMap<TaskId, u32>>,
    post_now: AtomicUsize,
    post_max: AtomicUsize,
    registered: Mutex<HashMap<TaskId, u32>>,
    discarded: Mutex<Vec<TaskId>>,
    post_delay: Mutex<Duration>,
}

impl Pipeline {
    fn new(cdn: &FakeCdn, dir: PathBuf) -> Self {
        Self {
            cdn: Mutex::new(Some(cdn.clone())),
            dir,
            ..Self::default()
        }
    }
}

impl TaskPipeline for Pipeline {
    fn resolve<'a>(
        &'a self,
        ctx: &'a TaskContext,
    ) -> BoxFuture<'a, Result<ResolveOutcome, CoreError>> {
        Box::pin(async move {
            let spec = &ctx.record.spec;
            let id = ctx.record.id;
            let fails = spec["resolve_fail"].as_u64().unwrap_or(0) as u32;
            {
                let mut m = self.resolve_failures.lock().unwrap();
                let n = m.entry(id).or_default();
                if *n < fails {
                    *n += 1;
                    let retryable = spec["retryable"].as_bool().unwrap_or(true);
                    return Err(CoreError::new(ErrorCode::NetTimeout, "fake").retryable(retryable));
                }
            }
            if spec["ask"].as_bool() == Some(true) {
                match ctx.decision.as_ref().and_then(|d| d["choice"].as_str()) {
                    None => {
                        return Ok(ResolveOutcome::Ask {
                            question: json!({"kind": "same_variant"}),
                        });
                    }
                    Some("skip") => {
                        return Ok(ResolveOutcome::Skip {
                            reason: json!({"kind": "exists"}),
                        });
                    }
                    Some(_) => {}
                }
            }
            let cdn = self.cdn.lock().unwrap().clone().unwrap();
            let object = spec["object"].as_str().unwrap().to_owned();
            let node = spec["node"].as_str().unwrap_or("a").to_owned();
            let file = FileSpec {
                key: "video".into(),
                part_path: self.dir.join(format!("{id}.part")),
                candidates: vec![Candidate::new(cdn.url(&node, &object), Tier::Original)],
                headers: vec![],
            };
            Ok(ResolveOutcome::Ready {
                resolver: Arc::new(OneFile(file)),
                final_path: Some(format!("out/{id}")),
                selected: Some(serde_json::json!({"video_quality": "1080P"})),
            })
        })
    }

    fn post_process<'a>(
        &'a self,
        ctx: &'a TaskContext,
        _files: &'a FallbackOutcome,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<CoreError>, CoreError>> {
        Box::pin(async move {
            let now = self.post_now.fetch_add(1, Ordering::SeqCst) + 1;
            self.post_max.fetch_max(now, Ordering::SeqCst);
            let delay = *self.post_delay.lock().unwrap();
            tokio::select! {
                () = cancel.cancelled() => {}
                () = tokio::time::sleep(delay) => {}
            }
            self.post_now.fetch_sub(1, Ordering::SeqCst);
            if ctx.record.spec["warn"].as_bool() == Some(true) {
                return Ok(vec![CoreError::new(ErrorCode::Risk412, "subtitle blocked")]);
            }
            Ok(vec![])
        })
    }

    fn register<'a>(&'a self, ctx: &'a TaskContext) -> BoxFuture<'a, Result<(), CoreError>> {
        Box::pin(async move {
            *self
                .registered
                .lock()
                .unwrap()
                .entry(ctx.record.id)
                .or_default() += 1;
            Ok(())
        })
    }

    fn discard<'a>(&'a self, record: &'a TaskRecord) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.discarded.lock().unwrap().push(record.id) })
    }
}

#[derive(Default)]
struct Observer {
    transitions: Mutex<Vec<TaskTransition>>,
    calls: Mutex<Vec<(Instant, &'static str)>>,
    progress: Mutex<Vec<TaskProgress>>,
    counts: Mutex<BTreeMap<TaskState, u64>>,
    removed: Mutex<Vec<TaskId>>,
    drained: AtomicUsize,
}

impl Observer {
    fn last_state(&self) -> HashMap<TaskId, TaskState> {
        let mut m = HashMap::new();
        for t in self.transitions.lock().unwrap().iter() {
            m.insert(t.id, t.to);
        }
        m
    }

    fn history(&self, id: TaskId) -> Vec<TaskState> {
        self.transitions
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.id == id)
            .map(|t| t.to)
            .collect()
    }
}

impl EngineObserver for Observer {
    fn transitions(&self, batch: Vec<TaskTransition>) {
        self.calls
            .lock()
            .unwrap()
            .push((Instant::now(), "transitions"));
        self.transitions.lock().unwrap().extend(batch);
    }
    fn progress(&self, batch: Vec<TaskProgress>) {
        self.calls
            .lock()
            .unwrap()
            .push((Instant::now(), "progress"));
        self.progress.lock().unwrap().extend(batch);
    }
    fn counts(&self, counts: BTreeMap<TaskState, u64>) {
        self.calls.lock().unwrap().push((Instant::now(), "counts"));
        *self.counts.lock().unwrap() = counts;
    }
    fn removed(&self, ids: Vec<TaskId>) {
        self.removed.lock().unwrap().extend(ids);
    }
    fn drained(&self) {
        self.drained.fetch_add(1, Ordering::SeqCst);
    }
}

fn new_task(i: u32, spec: Value) -> NewTask {
    NewTask {
        id: TaskId::from_u128(u128::from(i) + 1),
        state: TaskState::Queued,
        title: format!("t{i}"),
        content_kind: ContentKind::Ugc,
        source_key: format!("bili:ugc:{i}:1"),
        batch_id: Some("b1".into()),
        created_at_ms: i64::from(i),
        preview_path: None,
        spec,
    }
}

fn body(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed))
        .collect()
}

struct Env {
    _dir: tempfile::TempDir,
    dir: PathBuf,
    cdn: FakeCdn,
    store: TaskStore,
    pipeline: Arc<Pipeline>,
    observer: Arc<Observer>,
}

async fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let cdn = FakeCdn::start(&["a", "b"]).await;
    let (store, _) = TaskStore::open(&dir.join("tasks.db")).unwrap();
    let pipeline = Arc::new(Pipeline::new(&cdn, dir.join("parts")));
    Env {
        _dir: tmp,
        dir,
        cdn,
        store,
        pipeline,
        observer: Arc::new(Observer::default()),
    }
}

async fn start(e: &Env, cfg: EngineConfig) -> Engine {
    Engine::start(
        e.store.clone(),
        fetcher(),
        e.pipeline.clone(),
        e.observer.clone(),
        cfg,
    )
    .await
    .unwrap()
}

async fn wait_until(what: &str, timeout: Duration, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while !f() {
        assert!(Instant::now() < deadline, "等待超时：{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn max_concurrent(transitions: &[TaskTransition], states: &[TaskState]) -> usize {
    let mut current: HashMap<TaskId, TaskState> = HashMap::new();
    let mut max = 0;
    for t in transitions {
        current.insert(t.id, t.to);
        max = max.max(current.values().filter(|s| states.contains(s)).count());
    }
    max
}

#[tokio::test(flavor = "multi_thread")]
async fn happy_path_slots_events_and_persistence() {
    let e = env().await;
    *e.pipeline.post_delay.lock().unwrap() = Duration::from_millis(60);
    let n = 6u32;
    for i in 0..n {
        let b = body(40_000 + i as usize, i as u8);
        e.cdn.put(&format!("o{i}"), b.clone(), Some(md5_hex(&b)));
    }
    let engine = start(&e, engine_cfg()).await;
    let mut tasks: Vec<NewTask> = (0..n)
        .map(|i| new_task(i, json!({"object": format!("o{i}")})))
        .collect();
    tasks[2].spec["warn"] = json!(true);
    engine.create(tasks).await.unwrap();
    let obs = e.observer.clone();
    wait_until("全部完成", Duration::from_secs(20), || {
        obs.drained.load(Ordering::SeqCst) == 1
    })
    .await;

    let last = obs.last_state();
    for i in 0..n {
        let id = TaskId::from_u128(u128::from(i) + 1);
        let expected_last = if i == 2 {
            TaskState::CompletedWithWarnings
        } else {
            TaskState::Completed
        };
        assert_eq!(last[&id], expected_last);
        assert_eq!(
            obs.history(id),
            [
                TaskState::Queued,
                TaskState::Resolving,
                TaskState::Downloading,
                TaskState::PostProcessing,
                TaskState::Registering,
                expected_last
            ]
        );
        let b = body(40_000 + i as usize, i as u8);
        assert_eq!(
            std::fs::read(e.dir.join("parts").join(format!("{id}.part"))).unwrap(),
            b
        );
        assert_eq!(e.pipeline.registered.lock().unwrap()[&id], 1);
    }
    let transitions = obs.transitions.lock().unwrap().clone();
    assert!(
        max_concurrent(
            &transitions,
            &[TaskState::Resolving, TaskState::Downloading]
        ) <= 2
    );
    assert_eq!(e.pipeline.post_max.load(Ordering::SeqCst), 1);
    let warn = transitions
        .iter()
        .find(|t| t.to == TaskState::CompletedWithWarnings)
        .unwrap();
    assert_eq!(
        warn.detail.as_ref().unwrap()["warnings"][0]["code"],
        "RISK_412"
    );
    // 取流阶段给出的 selected：下载中、完成与完成有警告都带上
    assert_eq!(
        warn.detail.as_ref().unwrap()["selected"]["video_quality"],
        "1080P"
    );
    for to in [TaskState::Downloading, TaskState::Completed] {
        let t = transitions.iter().find(|t| t.to == to).unwrap();
        assert_eq!(
            t.detail.as_ref().unwrap()["selected"]["video_quality"],
            "1080P",
            "{to:?}"
        );
    }
    // 进度：最后一个值必定送达
    let progress = obs.progress.lock().unwrap().clone();
    for i in 0..n {
        let id = TaskId::from_u128(u128::from(i) + 1);
        let last = progress.iter().rev().find(|p| p.id == id).unwrap();
        assert_eq!(last.done, 40_000 + u64::from(i));
        assert_eq!(last.done, last.total);
    }
    // 计数与库一致
    tokio::time::sleep(Duration::from_millis(150)).await;
    let counts = obs.counts.lock().unwrap().clone();
    assert_eq!(counts.get(&TaskState::Completed), Some(&5));
    assert_eq!(counts.get(&TaskState::CompletedWithWarnings), Some(&1));
    assert_eq!(
        e.store.counts().await.unwrap(),
        counts.into_iter().filter(|(_, c)| *c > 0).collect()
    );
    let rec = e.store.record(TaskId::from_u128(1)).await.unwrap().unwrap();
    assert!(rec.registered);
    assert_eq!(
        rec.final_path.as_deref(),
        Some("out/tsk_00000000000000000000000000000001")
    );
    let page = e
        .store
        .list(TaskListQuery {
            states: vec![TaskState::Completed],
            ..TaskListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(page.items.len(), 5);
    assert!(
        page.items
            .iter()
            .all(|t| t.done_bytes == t.total_bytes.unwrap())
    );
    engine.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ask_decide_skip_pause_resume_cancel_remove() {
    let e = env().await;
    let b = body(64 * 1024, 1);
    e.cdn.put("big", b.clone(), None);
    e.cdn.put("small", body(1000, 2), None);
    e.cdn.set("a", "big", Behavior::Slow(64 * 1024));
    let engine = start(&e, engine_cfg()).await;
    engine
        .create(vec![
            new_task(0, json!({"object": "small", "ask": true})),
            new_task(1, json!({"object": "small", "ask": true})),
            new_task(2, json!({"object": "big"})),
        ])
        .await
        .unwrap();
    let id = |i: u128| TaskId::from_u128(i + 1);
    let obs = e.observer.clone();
    wait_until("两个任务等待回答", Duration::from_secs(10), || {
        let l = obs.last_state();
        l.get(&id(0)) == Some(&TaskState::AwaitingDecision)
            && l.get(&id(1)) == Some(&TaskState::AwaitingDecision)
    })
    .await;
    assert_eq!(
        obs.transitions
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.to == TaskState::AwaitingDecision)
            .unwrap()
            .detail,
        Some(json!({"kind": "same_variant"}))
    );
    let rejected = engine
        .decide(vec![
            Decision {
                id: id(0),
                answer: json!({"choice": "go"}),
            },
            Decision {
                id: id(1),
                answer: json!({"choice": "skip"}),
            },
            Decision {
                id: id(2),
                answer: json!({"choice": "go"}),
            },
        ])
        .await
        .unwrap();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].0, id(2));
    wait_until("回答后的结果", Duration::from_secs(10), || {
        let l = obs.last_state();
        l.get(&id(0)) == Some(&TaskState::Completed) && l.get(&id(1)) == Some(&TaskState::Skipped)
    })
    .await;

    // 暂停下载中的大任务，再继续：内容正确
    wait_until("大任务开始下载", Duration::from_secs(10), || {
        obs.last_state().get(&id(2)) == Some(&TaskState::Downloading)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(engine.pause(vec![id(2)]).await.unwrap().is_empty());
    assert_eq!(obs.last_state().get(&id(2)), Some(&TaskState::Downloading)); // 事件按 tick 推送
    wait_until("已暂停", Duration::from_secs(5), || {
        obs.last_state().get(&id(2)) == Some(&TaskState::Paused)
    })
    .await;
    // 暂停后立刻继续：上一个工作者退出后才会重新开始
    assert!(engine.resume(vec![id(2)]).await.unwrap().is_empty());
    e.cdn.set("a", "big", Behavior::Ok);
    wait_until("大任务完成", Duration::from_secs(10), || {
        obs.last_state().get(&id(2)) == Some(&TaskState::Completed)
    })
    .await;
    assert_eq!(
        std::fs::read(e.dir.join("parts").join(format!("{}.part", id(2)))).unwrap(),
        b
    );

    // 取消与删除
    e.cdn.set("a", "big", Behavior::Slow(16 * 1024));
    engine
        .create(vec![new_task(3, json!({"object": "big"}))])
        .await
        .unwrap();
    wait_until("开始下载", Duration::from_secs(10), || {
        obs.last_state().get(&id(3)) == Some(&TaskState::Downloading)
    })
    .await;
    // 运行中的任务不能直接删除
    let rejected = engine.remove(vec![id(3)]).await.unwrap();
    assert_eq!(rejected.len(), 1);
    assert!(engine.cancel(vec![id(3)]).await.unwrap().is_empty());
    wait_until("已取消", Duration::from_secs(5), || {
        obs.last_state().get(&id(3)) == Some(&TaskState::Cancelled)
    })
    .await;
    wait_until("已清理", Duration::from_secs(5), || {
        e.pipeline.discarded.lock().unwrap().contains(&id(3))
    })
    .await;
    // 终态的任务不能暂停、取消
    assert_eq!(engine.pause(vec![id(0)]).await.unwrap().len(), 1);
    assert_eq!(engine.cancel(vec![id(1)]).await.unwrap().len(), 1);
    assert_eq!(engine.resume(vec![id(0)]).await.unwrap().len(), 1);
    // 删除：只删记录。刚取消的任务要等工作者退出才能删，"已清理"时它可能还没退出，被拒绝就再试
    let rejected = engine.remove(vec![id(0), id(3)]).await.unwrap();
    assert!(rejected.iter().all(|r| r.0 == id(3)), "{rejected:?}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut left = !rejected.is_empty();
    while left {
        assert!(tokio::time::Instant::now() < deadline, "取消后一直不能删除");
        tokio::time::sleep(Duration::from_millis(10)).await;
        left = !engine.remove(vec![id(3)]).await.unwrap().is_empty();
    }
    assert!(e.store.record(id(0)).await.unwrap().is_none());
    assert!(e.dir.join("parts").join(format!("{}.part", id(0))).exists());
    assert_eq!(*obs.removed.lock().unwrap(), vec![id(0), id(3)]);
    engine.shutdown(Duration::from_secs(1)).await;
}

/// 回答过的查重问题，暂停后继续、重开程序之后都不再问一遍。
#[tokio::test(flavor = "multi_thread")]
async fn answer_survives_pause_and_restart() {
    let e = env().await;
    e.cdn.put("big", body(64 * 1024, 1), None);
    e.cdn.set("a", "big", Behavior::Slow(16 * 1024));
    let id = |i: u128| TaskId::from_u128(i + 1);
    let obs = e.observer.clone();
    let asked = |i: u128| {
        let l = obs.transitions.lock().unwrap();
        l.iter()
            .filter(|t| t.id == id(i) && t.to == TaskState::AwaitingDecision)
            .count()
    };
    let is = |i: u128, s: TaskState| obs.last_state().get(&id(i)) == Some(&s);
    let mut cfg = engine_cfg();
    cfg.max_downloads = 1;
    let engine = start(&e, cfg.clone()).await;
    let ask = json!({"object": "big", "ask": true});
    engine
        .create(vec![new_task(0, ask.clone()), new_task(1, ask)])
        .await
        .unwrap();
    wait_until("都在等待回答", Duration::from_secs(10), || {
        is(0, TaskState::AwaitingDecision) && is(1, TaskState::AwaitingDecision)
    })
    .await;
    let go = |i| Decision {
        id: id(i),
        answer: json!({"choice": "go"}),
    };
    engine.decide(vec![go(0)]).await.unwrap();
    wait_until("开始下载", Duration::from_secs(10), || {
        is(0, TaskState::Downloading)
    })
    .await;
    engine.pause(vec![id(0)]).await.unwrap();
    wait_until("已暂停", Duration::from_secs(5), || {
        is(0, TaskState::Paused)
    })
    .await;
    engine.resume(vec![id(0)]).await.unwrap();
    wait_until("继续下载", Duration::from_secs(10), || {
        is(0, TaskState::Downloading)
    })
    .await;
    // 名额只有一个：第二个任务回答了也轮不到，这时退出
    engine.decide(vec![go(1)]).await.unwrap();
    engine.shutdown(Duration::from_secs(2)).await;
    assert_eq!((asked(0), asked(1)), (1, 1));

    e.cdn.set("a", "big", Behavior::Ok);
    let _engine = start(&e, cfg).await;
    wait_until("重开后都下完", Duration::from_secs(10), || {
        is(0, TaskState::Completed) && is(1, TaskState::Completed)
    })
    .await;
    assert_eq!((asked(0), asked(1)), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn auto_retry_then_manual_retry() {
    let e = env().await;
    e.cdn.put("o", body(5000, 3), None);
    let engine = start(&e, engine_cfg()).await;
    engine
        .create(vec![
            // 前 2 次可重试的失败后成功（自动重试上限 2）
            new_task(0, json!({"object": "o", "resolve_fail": 2})),
            // 3 次失败：自动重试用完后停在 failed，手动重试成功
            new_task(1, json!({"object": "o", "resolve_fail": 3})),
            // 不可重试的失败：不自动重试
            new_task(
                2,
                json!({"object": "o", "resolve_fail": 1, "retryable": false}),
            ),
        ])
        .await
        .unwrap();
    let id = |i: u128| TaskId::from_u128(i + 1);
    let obs = e.observer.clone();
    wait_until("结果", Duration::from_secs(10), || {
        let l = obs.last_state();
        l.get(&id(0)) == Some(&TaskState::Completed)
            && l.get(&id(2)) == Some(&TaskState::Failed)
            && obs
                .history(id(1))
                .iter()
                .filter(|s| **s == TaskState::Failed)
                .count()
                == 3
    })
    .await;
    let fails: Vec<TaskTransition> = obs
        .transitions
        .lock()
        .unwrap()
        .iter()
        .filter(|t| t.id == id(1) && t.to == TaskState::Failed)
        .cloned()
        .collect();
    assert_eq!(fails[0].detail.as_ref().unwrap()["attempt"], 1);
    assert!(
        fails[0].detail.as_ref().unwrap()["auto_retry_at_ms"]
            .as_i64()
            .is_some_and(|t| t > 0)
    );
    assert_eq!(fails[1].detail.as_ref().unwrap()["attempt"], 2);
    assert!(fails[2].detail.as_ref().unwrap().get("attempt").is_none());
    assert_eq!(
        fails[2].detail.as_ref().unwrap()["error"]["code"],
        "NET_TIMEOUT"
    );
    let f2 = obs
        .transitions
        .lock()
        .unwrap()
        .iter()
        .rfind(|t| t.id == id(2))
        .cloned()
        .unwrap();
    assert!(f2.detail.unwrap().get("auto_retry_in_secs").is_none());
    // 手动重试（失败的任务已不在内存中，从库中取回）
    assert!(engine.retry(vec![id(1)]).await.unwrap().is_empty());
    wait_until("手动重试成功", Duration::from_secs(10), || {
        obs.last_state().get(&id(1)) == Some(&TaskState::Completed)
    })
    .await;
    assert_eq!(engine.retry(vec![id(1)]).await.unwrap().len(), 1);
    engine.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_and_restart_resumes() {
    let e = env().await;
    let b = body(256 * 1024, 4);
    e.cdn.put("big", b.clone(), Some(md5_hex(&b)));
    e.cdn.set("a", "big", Behavior::Slow(128 * 1024));
    let engine = start(&e, engine_cfg()).await;
    engine
        .create(vec![
            new_task(0, json!({"object": "big"})),
            new_task(1, json!({"object": "big"})),
        ])
        .await
        .unwrap();
    let id = |i: u128| TaskId::from_u128(i + 1);
    let obs = e.observer.clone();
    wait_until("有进度", Duration::from_secs(10), || {
        obs.progress
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.id == id(0) && p.done > 32 * 1024)
    })
    .await;
    let t = Instant::now();
    engine.shutdown(Duration::from_secs(3)).await;
    assert!(t.elapsed() < Duration::from_secs(3));
    // 退出后：进行中的任务以 queued 落盘，续传状态已保存
    let rec = e.store.record(id(0)).await.unwrap().unwrap();
    assert_eq!(rec.state, TaskState::Queued);
    let saved = e.store.load_resume(id(0)).await.unwrap()["video"].clone();
    assert!(saved.done() > 0 && saved.done() < b.len() as u64);
    // 已关闭的调度器拒绝新操作
    assert!(
        engine
            .create(vec![new_task(9, json!({"object": "big"}))])
            .await
            .is_err()
    );

    // 重新启动：从断点继续，内容正确
    e.cdn.set("a", "big", Behavior::Ok);
    let obs2 = Arc::new(Observer::default());
    let engine = Engine::start(
        e.store.clone(),
        fetcher(),
        e.pipeline.clone(),
        obs2.clone(),
        engine_cfg(),
    )
    .await
    .unwrap();
    wait_until("恢复后完成", Duration::from_secs(20), || {
        obs2.drained.load(Ordering::SeqCst) == 1
    })
    .await;
    for i in 0..2 {
        assert_eq!(obs2.last_state()[&id(i)], TaskState::Completed);
        assert_eq!(
            std::fs::read(e.dir.join("parts").join(format!("{}.part", id(i)))).unwrap(),
            b
        );
    }
    // 第一个任务确实续传了：恢复后的第一条进度就不是 0
    let first = obs2
        .progress
        .lock()
        .unwrap()
        .iter()
        .find(|p| p.id == id(0))
        .copied()
        .unwrap();
    assert!(first.done >= saved.done(), "{first:?} {saved:?}");
    engine.shutdown(Duration::from_secs(1)).await;
}

/// ADR-006 验证方式（P3）：1600 个任务同时运行时，事件总频率在上限之内，每个任务的最终状态都送达。
#[tokio::test(flavor = "multi_thread")]
async fn sixteen_hundred_tasks_event_rate_and_final_states() {
    let e = env().await;
    for k in 0..8 {
        e.cdn.put(&format!("o{k}"), body(2048, k as u8), None);
    }
    let mut cfg = engine_cfg();
    cfg.max_downloads = 16;
    cfg.max_post = 4;
    cfg.tick = Duration::from_millis(250);
    let engine = start(&e, cfg).await;
    let n = 1600u32;
    let t0 = Instant::now();
    engine
        .create((0..n).map(|i| new_task(i, json!({"object": format!("o{}", i % 8), "node": if i % 2 == 0 { "a" } else { "b" }}))).collect())
        .await
        .unwrap();
    let obs = e.observer.clone();
    wait_until("1600 个任务完成", Duration::from_secs(240), || {
        obs.drained.load(Ordering::SeqCst) == 1
    })
    .await;
    let elapsed = t0.elapsed();
    let last = obs.last_state();
    assert_eq!(last.len(), n as usize);
    assert!(last.values().all(|s| *s == TaskState::Completed));
    // 每个 tick 至多 3 条事件（迁移、进度、计数各一），即 4 Hz × 3 = 12 条/秒；总数不超过 3 × (tick 数 + 2)
    let calls = obs.calls.lock().unwrap().clone();
    let ticks = elapsed.as_secs_f64() / 0.25;
    let rate = calls.len() as f64 / elapsed.as_secs_f64().max(0.001);
    println!(
        "1600 个任务：{elapsed:?}，事件 {} 条，平均 {rate:.1} 条/秒",
        calls.len()
    );
    assert!(
        (calls.len() as f64) <= 3.0 * (ticks + 2.0),
        "{} 条事件，{ticks:.1} 个 tick",
        calls.len()
    );
    // 任意 1 秒窗口内也不超过 15 条
    for (i, (t, _)) in calls.iter().enumerate() {
        let in_window = calls[i..]
            .iter()
            .take_while(|(u, _)| u.duration_since(*t) < Duration::from_secs(1))
            .count();
        assert!(in_window <= 15, "1 秒内 {in_window} 条");
    }
    assert_eq!(
        e.store.counts().await.unwrap().get(&TaskState::Completed),
        Some(&u64::from(n))
    );
    engine.shutdown(Duration::from_secs(2)).await;
}

/// 随机操作下的一致性：反复暂停、继续、取消，最后每个任务都停在终态，库与事件一致，完成的文件内容正确。
#[tokio::test(flavor = "multi_thread")]
async fn random_operations_stay_consistent() {
    let e = env().await;
    let b = body(48 * 1024, 5);
    e.cdn.put("o", b.clone(), Some(md5_hex(&b)));
    e.cdn.set("a", "o", Behavior::Slow(96 * 1024));
    let mut cfg = engine_cfg();
    cfg.max_downloads = 4;
    let engine = start(&e, cfg).await;
    let n = 40u32;
    engine
        .create(
            (0..n)
                .map(|i| new_task(i, json!({"object": "o"})))
                .collect(),
        )
        .await
        .unwrap();
    // 简单的线性同余随机数，保证可复现
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        seed >> 33
    };
    for _ in 0..200 {
        let id = TaskId::from_u128(u128::from(next() % u64::from(n)) + 1);
        match next() % 10 {
            0..=4 => drop(engine.pause(vec![id]).await.unwrap()),
            5..=8 => drop(engine.resume(vec![id]).await.unwrap()),
            _ => drop(engine.cancel(vec![id]).await.unwrap()),
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    e.cdn.set("a", "o", Behavior::Ok);
    let all: Vec<TaskId> = (0..n)
        .map(|i| TaskId::from_u128(u128::from(i) + 1))
        .collect();
    engine.resume(all.clone()).await.unwrap();
    let obs = e.observer.clone();
    wait_until("全部到达终态", Duration::from_secs(30), || {
        let l = obs.last_state();
        all.iter()
            .all(|id| l.get(id).is_some_and(|s| s.is_terminal()))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let last = obs.last_state();
    for id in &all {
        let rec = e.store.record(*id).await.unwrap().unwrap();
        assert_eq!(rec.state, last[id], "{id}");
        assert!(
            matches!(rec.state, TaskState::Completed | TaskState::Cancelled),
            "{id}: {}",
            rec.state
        );
        if rec.state == TaskState::Completed {
            assert_eq!(
                std::fs::read(e.dir.join("parts").join(format!("{id}.part"))).unwrap(),
                b
            );
            assert_eq!(e.pipeline.registered.lock().unwrap()[id], 1);
        }
    }
    engine.shutdown(Duration::from_secs(1)).await;
}

/// 暂停派发（P4 清单 Q2、Q3）：`start_held` 时排队的任务不开始，放开后照常完成。
#[tokio::test(flavor = "multi_thread")]
async fn held_engine_does_not_dispatch_until_released() {
    let e = env().await;
    let b = body(20_000, 3);
    e.cdn.put("o0", b.clone(), Some(md5_hex(&b)));
    let engine = start(
        &e,
        EngineConfig {
            start_held: true,
            ..engine_cfg()
        },
    )
    .await;
    engine
        .create(vec![new_task(0, json!({"object": "o0"}))])
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    let id = TaskId::from_u128(1);
    assert_eq!(e.observer.last_state().get(&id), Some(&TaskState::Queued));
    engine.set_held(false);
    let obs = e.observer.clone();
    wait_until("放开后完成", Duration::from_secs(20), || {
        obs.last_state().get(&id) == Some(&TaskState::Completed)
    })
    .await;
    // 再次暂停派发：新建的任务保持排队
    engine.set_held(true);
    e.cdn.put("o1", b.clone(), Some(md5_hex(&b)));
    engine
        .create(vec![new_task(1, json!({"object": "o1"}))])
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        e.observer.last_state().get(&TaskId::from_u128(2)),
        Some(&TaskState::Queued)
    );
    engine.shutdown(Duration::from_secs(2)).await;
}
