//! `media.stream_options`（P3 清单 Q4）与 `parse.explore_interactive`（P3 清单第 4 项）的 app 层测试。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_app::{App, AppOptions};
use bili23_domain::{ErrorCode, ExpandPolicy, NodeId, Projection};
use bili23_platform::secret::MemoryStore;
use serde_json::{Value, json};

fn temp_dir(tag: &str) -> PathBuf {
    let stamp = format!("{:?}{}", std::time::SystemTime::now(), std::process::id())
        .replace([' ', ':', '.', '{', '}', '='], "");
    let d = std::env::temp_dir().join(format!("bili23-media-{tag}-{stamp}"));
    std::fs::create_dir_all(d.join("config")).unwrap();
    d
}

fn start(t: Arc<dyn Transport>, dir: &Path) -> App {
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n",
    )
    .unwrap();
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(t),
        ..AppOptions::default()
    })
    .unwrap()
}

type Route = dyn Fn(&WireRequest) -> Option<Value> + Send + Sync;

struct Fake {
    route: Box<Route>,
    seen: Mutex<Vec<WireRequest>>,
}

impl Fake {
    fn new(route: impl Fn(&WireRequest) -> Option<Value> + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            route: Box::new(route),
            seen: Mutex::new(Vec::new()),
        })
    }
    fn count(&self, endpoint: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.endpoint == endpoint)
            .count()
    }
}

impl Transport for Fake {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        self.seen.lock().unwrap().push(req.clone());
        let r = match (self.route)(req) {
            Some(v) => Ok(WireResponse::ok(Payload::Json(v))),
            None => Err(TransportError::new(
                bili23_api::net::TransportErrorKind::Other,
                false,
                format!("no route for {} {:?}", req.endpoint, req.query),
            )),
        };
        Box::pin(async move { r })
    }
}

fn nav() -> Value {
    json!({"code": -101, "data": {"isLogin": false, "wbi_img": {
        "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
        "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"}}})
}

fn view_two_parts() -> Value {
    json!({"code": 0, "data": {
        "bvid": "BV1xx411c7mQ", "aid": 1, "cid": 11, "title": "T", "pic": "", "pubdate": 1, "duration": 120,
        "desc": "", "tid": 1, "tid_v2": 2, "owner": {"name": "U", "mid": 9, "face": ""},
        "rights": {"is_stein_gate": 0}, "is_upower_exclusive": false,
        "pages": [
            {"cid": 11, "page": 1, "part": "P1", "duration": 60, "ctime": 1},
            {"cid": 12, "page": 2, "part": "P2", "duration": 60, "ctime": 1}
        ]
    }})
}

fn playurl() -> Value {
    json!({"code": 0, "data": {
        "timelength": 60_000,
        "support_formats": [{"quality": 80, "codecs": ["avc1.640032"]}, {"quality": 64, "codecs": ["avc1.64001F"]}],
        "dash": {
            "video": [
                {"id": 80, "codecid": 7, "codecs": "avc1.640032", "bandwidth": 1_000_000, "baseUrl": "https://a/v80"},
                {"id": 64, "codecid": 7, "codecs": "avc1.64001F", "bandwidth": 500_000, "baseUrl": "https://a/v64"}
            ],
            "audio": [{"id": 30280, "codecs": "mp4a.40.2", "bandwidth": 128_000, "baseUrl": "https://a/a"}]
        }
    }})
}

fn route(req: &WireRequest) -> Option<Value> {
    match req.endpoint {
        "L01" => Some(nav()),
        "P01" => Some(view_two_parts()),
        "S01" => Some(playurl()),
        _ => None,
    }
}

async fn finish(app: &App, op: bili23_domain::OperationId) {
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .expect("操作超时");
}

#[tokio::test(start_paused = true)]
async fn stream_options_cache_and_invalidation() {
    let fake = Fake::new(route);
    let dir = temp_dir("opts");
    let app = start(fake.clone(), &dir);
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec!["https://www.bilibili.com/video/BV1xx411c7mQ".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let items: Vec<NodeId> = snap
        .nodes
        .iter()
        .filter(|n| n.item.is_some())
        .map(|n| n.node_id)
        .collect();
    let group = snap
        .nodes
        .iter()
        .find(|n| n.item.is_none())
        .unwrap()
        .node_id;
    assert_eq!(items.len(), 2);

    let got = app
        .stream_options(s, vec![items[0], group], false)
        .await
        .unwrap();
    assert_eq!(fake.count("S01"), 1);
    let info = got[0].info.as_ref().unwrap();
    assert_eq!(info.video_qualities[0].qn, 80);
    // 自动选 80 + 30280：(1_000_000 + 128_000) bit/s × 60 s / 8
    assert_eq!(got[0].estimated_bytes, Some(8_460_000));
    assert_eq!(got[1].error.as_ref().unwrap().code, ErrorCode::ArgInvalid);
    assert!(got[1].info.is_none());

    // 有效期内走缓存；force 绕过缓存
    app.stream_options(s, vec![items[0]], false).await.unwrap();
    assert_eq!(fake.count("S01"), 1);
    app.stream_options(s, vec![items[0]], true).await.unwrap();
    assert_eq!(fake.count("S01"), 2);
    // 过期后重新取流
    tokio::time::advance(Duration::from_secs(601)).await;
    app.stream_options(s, vec![items[0]], false).await.unwrap();
    assert_eq!(fake.count("S01"), 3);
    // 刷新会话后缓存作废
    let op = app.refresh(s, None).await.unwrap();
    finish(&app, op).await;
    app.stream_options(s, vec![items[0]], false).await.unwrap();
    assert_eq!(fake.count("S01"), 4);
    // 休眠也让缓存作废（节点明细被释放，恢复后重新取流）
    app.make_dormant(s).await.unwrap();
    let op = app.refresh(s, None).await.unwrap();
    finish(&app, op).await;
    app.stream_options(s, vec![items[1]], false).await.unwrap();
    assert_eq!(fake.count("S01"), 5);

    let too_many = app.stream_options(s, vec![items[0]; 5], false).await;
    assert_eq!(too_many.unwrap_err().code, ErrorCode::ArgInvalid);
    let _ = std::fs::remove_dir_all(dir);
}

/// 互动视频（P2 推迟项）：用真实录制回放。可以探查 → 探查出全部节点 → 再次探查与刷新后节点 ID 不变；
/// 节点上限、取消与非剧情图节点。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)] // 一条完整的探查流程，按顺序写更好读
async fn explore_interactive_with_recordings() {
    use bili23_api::replay::ReplayTransport;
    use bili23_app::Filter;
    use bili23_domain::{EventKind, NodeKind, SourceState};
    bili23_testkit::require_fixtures!("api/anon");

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(ReplayTransport::open(&root).unwrap());
    let dir = temp_dir("stein");
    let app = start(t.clone(), &dir);
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let mut sub = app.subscribe(Filter::default(), None);
    let (op, _) = app
        .add_sources(
            s,
            vec!["https://www.bilibili.com/video/BV1fY4y197js".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert_eq!(snap.sources[0].state, SourceState::Loaded);
    assert_eq!(snap.nodes.len(), 1, "探查前只有剧情图根分组");
    let graph = snap.nodes[0].node_id;
    assert_eq!(snap.nodes[0].kind, NodeKind::InteractiveGraph);
    // 来源状态事件带"可以探查"的提示
    let hint = |ev: &bili23_app::Event, key: &str| -> Option<Value> {
        ev.payload["hints"]
            .as_array()
            .and_then(|h| h.iter().find_map(|x| x.get(key).cloned()))
    };
    let mut explorable = false;
    while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_millis(50), sub.recv()).await {
        if ev.kind == EventKind::SourceStateChanged && hint(&ev, "interactive_explorable").is_some()
        {
            explorable = true;
        }
    }
    assert!(explorable);

    // 不是剧情图的节点
    let bad = app.explore_interactive(s, NodeId::from_u128(1), None).await;
    assert_eq!(bad.unwrap_err().code, ErrorCode::ArgInvalid);

    // 上限 2：停在 2 个节点，提示"未探查完"
    let op = app.explore_interactive(s, graph, Some(2)).await.unwrap();
    finish(&app, op).await;
    let items_of = |snap: &bili23_domain::SessionSnapshot| -> Vec<(NodeId, String)> {
        snap.nodes
            .iter()
            .filter_map(|n| n.item.as_ref().map(|i| (n.node_id, i.item.title.clone())))
            .collect()
    };
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert_eq!(items_of(&snap).len(), 2);
    let mut explored = None;
    let mut appended = 0;
    while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_millis(50), sub.recv()).await {
        if ev.kind == EventKind::NodesAppended {
            appended += ev.payload["nodes"].as_array().map_or(0, Vec::len);
        }
        if let Some(h) = hint(&ev, "interactive_explored") {
            explored = Some(h);
        }
    }
    let explored = explored.expect("探查结束的提示");
    assert_eq!(explored["complete"], false);
    assert_eq!(explored["nodes"], 2);
    assert_eq!(appended, 2, "每发现一个节点追加一次");

    // 全部探查：6 个节点，前 2 个的节点 ID 不变
    let op = app.explore_interactive(s, graph, None).await.unwrap();
    finish(&app, op).await;
    let full = items_of(
        &app.session_snapshot(s, Projection::Tree, None)
            .await
            .unwrap(),
    );
    assert_eq!(full.len(), 6, "缺失的录制：{:?}", t.misses());
    assert_eq!(full[0].1, "开幕");
    assert_eq!(&full[..2], &items_of(&snap)[..]);
    let ids: Vec<NodeId> = full.iter().map(|x| x.0).collect();

    // 刷新后已探查的节点保留，ID 不变；再探查一遍结果相同
    let op = app.refresh(s, None).await.unwrap();
    finish(&app, op).await;
    let op = app.explore_interactive(s, graph, None).await.unwrap();
    finish(&app, op).await;
    let again: Vec<NodeId> = items_of(
        &app.session_snapshot(s, Projection::Tree, None)
            .await
            .unwrap(),
    )
    .iter()
    .map(|x| x.0)
    .collect();
    assert_eq!(again, ids);

    // 取消：操作结束，已有节点保留
    let op = app.explore_interactive(s, graph, None).await.unwrap();
    assert!(app.cancel_operation(op).await);
    finish(&app, op).await;
    let after = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(after.nodes.len(), 6);
    let _ = std::fs::remove_dir_all(dir);
}
