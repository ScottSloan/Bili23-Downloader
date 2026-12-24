//! 引擎的让出与交接（P7 清单第 3 项，ADR-010 方案 C）。
//!
//! 需要两个真实进程的用例把本测试程序再启动一次：子进程运行 [`holder_process`]，扮演 `bili23 mcp`；父进程扮演界面。
//! 两边用同一个数据目录与假 CDN 的不同节点，所以能分别数出各自下载了多少。

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bili23_api::net::BoxFuture;
use bili23_app::handoff::MCP_PROGRAM;
use bili23_app::{App, AppOptions, MemorySecrets};
use bili23_domain::{ContentKind, CoreError, ErrorCode, ExpandPolicy, TaskId, TaskState};
use bili23_download::fallback::{FallbackOutcome, ResolveStep, StreamResolver};
use bili23_download::{
    Candidate, FileSpec, NewTask, ResolveOutcome, TaskContext, TaskPipeline, TaskRecord, Tier,
};
use bili23_testkit::fake_cdn::{Behavior, FakeCdn};
use serde_json::json;
use tokio_util::sync::CancellationToken;

const DIR: &str = "BILI23_TEST_HANDOFF_DIR";
const URL: &str = "BILI23_TEST_HANDOFF_URL";
const SIZE: usize = 8 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(20);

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

/// 下载一个文件，不合并。`hang` 为真时取流一直不返回，模拟没有响应的网络请求。
struct Pipeline {
    url: String,
    dir: PathBuf,
    hang: bool,
}

impl TaskPipeline for Pipeline {
    fn resolve<'a>(
        &'a self,
        ctx: &'a TaskContext,
    ) -> BoxFuture<'a, Result<ResolveOutcome, CoreError>> {
        Box::pin(async move {
            if self.hang {
                std::future::pending::<()>().await;
            }
            Ok(ResolveOutcome::Ready {
                resolver: Arc::new(OneFile(FileSpec {
                    key: "video".into(),
                    part_path: part(&self.dir, ctx.record.id),
                    candidates: vec![Candidate::new(self.url.clone(), Tier::Original)],
                    headers: vec![],
                })),
                final_path: None,
                selected: None,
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

fn part(dir: &Path, id: TaskId) -> PathBuf {
    dir.join(format!("{id}.part"))
}

fn pipeline(dir: &Path, url: String) -> Arc<Pipeline> {
    Arc::new(Pipeline {
        url,
        dir: dir.to_path_buf(),
        hang: false,
    })
}

fn app(dir: &Path, program: &str) -> App {
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemorySecrets::default())),
        program: program.into(),
        ..AppOptions::default()
    })
    .unwrap()
}

fn id(i: u32) -> TaskId {
    TaskId::from_u128(u128::from(i) + 1)
}

fn task(i: u32) -> NewTask {
    NewTask {
        id: id(i),
        state: TaskState::Queued,
        title: format!("第 {i} 集"),
        content_kind: ContentKind::Ugc,
        source_key: format!("bili:ugc:{i}:1"),
        batch_id: None,
        created_at_ms: i64::from(i),
        preview_path: None,
        spec: json!({}),
    }
}

#[allow(clippy::cast_possible_truncation)] // 余数小于 251
fn data() -> Vec<u8> {
    (0..SIZE).map(|i| (i * 31 % 251) as u8).collect()
}

async fn until(what: &str, mut f: impl AsyncFnMut() -> bool) {
    let start = Instant::now();
    while !f().await {
        assert!(start.elapsed() < WAIT, "等不到：{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn state(app: &App, i: u32) -> TaskState {
    app.task_get(id(i)).await.unwrap().unwrap().state
}

/// 子进程：占着引擎下载，愿意让出，直到标准输入关闭。单独运行时什么也不做。
#[tokio::test(flavor = "multi_thread")]
async fn holder_process() {
    let (Ok(dir), Ok(url)) = (std::env::var(DIR), std::env::var(URL)) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let a = app(&dir, MCP_PROGRAM);
    a.share_engine(Duration::from_secs(60));
    let session = a.open_session(None, ExpandPolicy::Natural).await;
    a.start_tasks(pipeline(&dir, url)).await.unwrap();
    a.create_tasks(vec![task(0), task(1)]).await.unwrap();
    println!("\nready");
    tokio::task::spawn_blocking(|| std::io::stdin().read_line(&mut String::new()))
        .await
        .unwrap()
        .unwrap();
    // 让出之后解析会话还在
    assert!(
        a.list_sessions()
            .await
            .iter()
            .any(|s| s.session_id == session)
    );
    println!("\nsessions kept");
    a.shutdown(Duration::from_secs(5)).await;
}

/// 扮演 `bili23 mcp` 的子进程。
struct Holder {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
}

impl Holder {
    fn start(dir: &Path, url: &str) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["holder_process", "--exact", "--nocapture"])
            .env(DIR, dir)
            .env(URL, url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut h = Self { child, out };
        h.expect("ready");
        h
    }

    fn expect(&mut self, wanted: &str) {
        let mut line = String::new();
        while self.out.read_line(&mut line).unwrap() > 0 {
            if line.trim() == wanted {
                return;
            }
            line.clear();
        }
        panic!("子进程没有输出 {wanted}");
    }

    fn finish(mut self) {
        self.child
            .stdin
            .take()
            .unwrap()
            .write_all(b"done\n")
            .unwrap();
        self.expect("sessions kept");
        assert!(self.child.wait().unwrap().success());
    }

    fn kill(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 子进程用慢的节点 a，父进程用快的节点 b。
async fn cdn() -> FakeCdn {
    let cdn = FakeCdn::start(&["a", "b"]).await;
    cdn.put("o", data(), Some("e".into()));
    cdn.set("a", "o", Behavior::Slow(512 * 1024));
    cdn
}

/// 子进程下载途中界面启动：几秒内交接，从断点接着下载，不重复下载；子进程继续运行，但不再管下载。
#[tokio::test(flavor = "multi_thread")]
async fn hands_over_mid_download() {
    let tmp = tempfile::tempdir().unwrap();
    let cdn = cdn().await;
    let holder = Holder::start(tmp.path(), &cdn.url("a", "o"));
    until("下载到一部分", async || {
        cdn.sent("a") > SIZE as u64 / 8
    })
    .await;

    let gui = app(tmp.path(), "bili23-gui");
    assert_eq!(gui.engine_holder().unwrap().1, MCP_PROGRAM);
    let start = Instant::now();
    gui.take_over_with(pipeline(tmp.path(), cdn.url("b", "o")), WAIT)
        .await
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(5), "{start:?}");
    assert_eq!(gui.engine_holder().unwrap().0, std::process::id());
    assert!(
        !tmp.path()
            .join("data")
            .join(bili23_platform::lock::REQUEST_FILE)
            .exists()
    );
    let first = cdn.sent("a");
    assert!(first < SIZE as u64, "交接之前就下载完了，测不出续传");

    until("两个任务都完成", async || {
        state(&gui, 0).await == TaskState::Completed && state(&gui, 1).await == TaskState::Completed
    })
    .await;
    // 子进程没有继续下载
    assert!(cdn.sent("a") - first < 256 * 1024);
    for i in 0..2 {
        assert_eq!(std::fs::read(part(tmp.path(), id(i))).unwrap(), data());
    }
    // 两边加起来只比两个文件多出交接瞬间在途的数据
    let total = cdn.sent("a") + cdn.sent("b");
    let extra = total - 2 * SIZE as u64;
    assert!(extra < 1024 * 1024, "多下载了 {extra} 字节");

    holder.finish();
    gui.shutdown(Duration::from_secs(5)).await;
}

/// 子进程在下载途中被强行结束：锁由系统释放，界面马上能启动，接着下载。
#[tokio::test(flavor = "multi_thread")]
async fn starts_after_the_holder_is_killed() {
    let tmp = tempfile::tempdir().unwrap();
    let cdn = cdn().await;
    let mut holder = Holder::start(tmp.path(), &cdn.url("a", "o"));
    until("下载到一部分", async || {
        cdn.sent("a") > SIZE as u64 / 8
    })
    .await;
    holder.kill();

    let gui = app(tmp.path(), "bili23-gui");
    let start = Instant::now();
    gui.take_over_with(pipeline(tmp.path(), cdn.url("b", "o")), WAIT)
        .await
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(2), "{start:?}");
    until("两个任务都完成", async || {
        state(&gui, 0).await == TaskState::Completed && state(&gui, 1).await == TaskState::Completed
    })
    .await;
    for i in 0..2 {
        assert_eq!(std::fs::read(part(tmp.path(), id(i))).unwrap(), data());
    }
    gui.shutdown(Duration::from_secs(5)).await;
}

/// 没有响应的请求不会让交接一直等下去；途中不愿意让出的程序不受请求影响。
#[tokio::test(flavor = "multi_thread")]
async fn stuck_workers_are_aborted_and_other_programs_keep_the_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let cdn = cdn().await;
    let gui = app(tmp.path(), "bili23-gui");
    let fast = || pipeline(tmp.path(), cdn.url("b", "o"));

    // 命令行正在下载：马上报错，不请求，也不打断它
    let cli = app(tmp.path(), "bili23");
    cli.acquire_engine().unwrap();
    let start = Instant::now();
    let e = gui.take_over_with(fast(), WAIT).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::IoEngineBusy);
    assert_eq!(e.context["program"], "bili23");
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(
        !tmp.path()
            .join("data")
            .join(bili23_platform::lock::REQUEST_FILE)
            .exists()
    );
    cli.shutdown(Duration::from_secs(1)).await;

    let mcp = app(tmp.path(), MCP_PROGRAM);
    mcp.share_engine(Duration::from_secs(60));
    mcp.start_tasks(Arc::new(Pipeline {
        url: String::new(),
        dir: tmp.path().to_path_buf(),
        hang: true,
    }))
    .await
    .unwrap();
    mcp.create_tasks(vec![task(0)]).await.unwrap();
    until("开始取流", async || {
        state(&mcp, 0).await == TaskState::Resolving
    })
    .await;
    let start = Instant::now();
    gui.take_over_with(fast(), WAIT).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(8), "{start:?}");
    until("任务完成", async || {
        state(&gui, 0).await == TaskState::Completed
    })
    .await;
    // 让出的一方查询照常，要改任务时说明谁在管
    assert_eq!(state(&mcp, 0).await, TaskState::Completed);
    let e = mcp.task_pause(vec![id(0)]).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::IoEngineBusy);
    assert_eq!(e.context["program"], "bili23-gui");
    mcp.shutdown(Duration::from_secs(5)).await;
    gui.shutdown(Duration::from_secs(5)).await;
}

/// 全部任务结束一段时间后自动释放，之后还能再下载；正在请求交接时不抢锁。
#[tokio::test(flavor = "multi_thread")]
async fn releases_when_idle_and_starts_again() {
    let tmp = tempfile::tempdir().unwrap();
    let cdn = cdn().await;
    let mcp = app(tmp.path(), MCP_PROGRAM);
    let idle = Duration::from_millis(800);
    mcp.share_engine(idle);
    let fast = || pipeline(tmp.path(), cdn.url("b", "o"));
    for i in 0..2 {
        mcp.start_tasks(fast()).await.unwrap();
        mcp.create_tasks(vec![task(i)]).await.unwrap();
        until("任务完成", async || {
            state(&mcp, i).await == TaskState::Completed
        })
        .await;
        let done = Instant::now();
        assert!(mcp.engine_holder().is_some(), "刚完成时还占着");
        until("释放", async || mcp.engine_holder().is_none()).await;
        assert!(done.elapsed() > idle / 2);
    }

    // 暂停的任务不用占着引擎；慢的下载进行中不释放
    cdn.set("b", "o", Behavior::Slow(512 * 1024));
    mcp.start_tasks(fast()).await.unwrap();
    mcp.create_tasks(vec![task(2)]).await.unwrap();
    until("开始下载", async || {
        state(&mcp, 2).await == TaskState::Downloading
    })
    .await;
    tokio::time::sleep(idle * 2).await;
    assert!(mcp.engine_holder().is_some());
    assert!(mcp.task_pause(vec![id(2)]).await.unwrap().is_empty());
    until("释放", async || mcp.engine_holder().is_none()).await;

    bili23_platform::lock::request_handoff(
        &tmp.path().join("data"),
        "bili23-gui",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
            .try_into()
            .unwrap(),
    )
    .unwrap();
    let e = mcp.acquire_engine().unwrap_err();
    assert_eq!(e.context["program"], "bili23-gui");
    mcp.shutdown(Duration::from_secs(5)).await;
}
