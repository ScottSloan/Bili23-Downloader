//! 性能对照（R7 §2.2"core 解析 1282 集"），只在本机手动运行：
//!
//! ```text
//! cargo nextest run --release -p bili23-app --test perf --run-ignored only --no-capture
//! ```
//!
//! 回放 2.22 基线用的同一份录制（名侦探柯南（中配）`ss33415`，1282 集；P0 由 `tools/perf-baseline` 录在
//! `.cache/perf-recordings/anon/`，不进仓库），走完整的会话路径：`add_sources`（解析 + 建节点 + 目标定位）
//! 再取一次树投影的快照。与 2.22 相同：每个进程解析 6 次，第 1 次单列，其余取中位数。
//! 录制目录可用环境变量 `BILI23_PERF_RECORDINGS` 指定；找不到时跳过。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bili23_api::replay::ReplayTransport;
use bili23_app::{App, AppOptions};
use bili23_domain::{ExpandPolicy, Projection};
use bili23_platform::secret::MemoryStore;

const URL: &str = "https://www.bilibili.com/bangumi/play/ss33415";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "性能对照，本机手动运行（R7 §2.2）"]
async fn parse_1282_episodes() {
    let rec = std::env::var_os("BILI23_PERF_RECORDINGS").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/perf-recordings/anon"),
        PathBuf::from,
    );
    if !rec.exists() {
        eprintln!("没有录制 {}，跳过", rec.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("bili23-perf-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/config.toml"), "schema_version = 1\n").unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.clone()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(Arc::new(ReplayTransport::open(&rec).unwrap())),
        ..AppOptions::default()
    })
    .unwrap();
    let mut times = Vec::new();
    for _ in 0..6 {
        let s = app.open_session(None, ExpandPolicy::Natural).await;
        let t = Instant::now();
        let (op, _) = app.add_sources(s, vec![URL.into()]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(60), app.wait_operation(op))
            .await
            .unwrap();
        let snap = app
            .session_snapshot(s, Projection::Tree, None)
            .await
            .unwrap();
        times.push(t.elapsed());
        let items = snap.nodes.iter().filter(|n| n.item.is_some()).count();
        assert_eq!(items, 1282, "{:?}", snap.sources[0].error);
        app.close_session(s).await.unwrap();
    }
    let mut rest: Vec<Duration> = times[1..].to_vec();
    rest.sort();
    eprintln!(
        "parse_1282_episodes: first = {:.1} ms, median(5) = {:.1} ms",
        times[0].as_secs_f64() * 1000.0,
        rest[2].as_secs_f64() * 1000.0
    );
    let _ = std::fs::remove_dir_all(dir);
}
