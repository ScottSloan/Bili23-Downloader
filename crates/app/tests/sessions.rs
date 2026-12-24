//! `bili23-app` 的验收测试（P2 清单第 8 项；Plan 8.1"多会话并发解析互不干扰"）。
//!
//! 多会话隔离用录制回放（注入随机延迟）；批量、目标定位、风控暂停、恢复、封面等用按端点作答的模拟传输层。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_api::replay::ReplayTransport;
use bili23_app::{App, AppOptions, Filter, SizeClass};
use bili23_domain::{
    EventKind, ExpandPolicy, NodeKind, Projection, SessionId, SourceState, TargetState,
};
use bili23_platform::secret::{MemoryStore, SecretStore};
use serde_json::{Value, json};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bili23-app-{tag}-{}", uuid_like()));
    std::fs::create_dir_all(d.join("config")).unwrap();
    d
}

fn uuid_like() -> String {
    format!("{:?}{}", std::time::SystemTime::now(), std::process::id())
        .replace([' ', ':', '.', '{', '}', '='], "")
}

const FAST: &str = "[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n";

fn start(t: Arc<dyn Transport>, dir: &Path, extra: &str, secrets: Arc<MemoryStore>) -> App {
    std::fs::write(
        dir.join("config").join("config.toml"),
        format!("schema_version = 1\n{FAST}{extra}"),
    )
    .unwrap();
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(secrets),
        transport: Some(t),
        ..AppOptions::default()
    })
    .unwrap()
}

/// 回放 + 随机延迟（0～3 ms），让两个会话的请求真正交错。
struct Jitter {
    inner: ReplayTransport,
    n: AtomicUsize,
}

impl Transport for Jitter {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(async move {
            let k = self.n.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_micros(((k * 7919) % 3000) as u64)).await;
            self.inner.execute(req).await
        })
    }
}

/// 按端点作答的模拟传输层。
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
        let r = if req.endpoint == "D04" {
            Ok(WireResponse::ok(Payload::Bytes(vec![0xFF, 0xD8, 1, 2])))
        } else {
            match (self.route)(req) {
                Some(Value::String(to)) => Ok(WireResponse::ok(Payload::Redirect(to))),
                Some(v) => Ok(WireResponse::ok(Payload::Json(v))),
                None => Err(TransportError::new(
                    bili23_api::net::TransportErrorKind::Other,
                    false,
                    format!("no route for {} {:?}", req.endpoint, req.query),
                )),
            }
        };
        Box::pin(async move { r })
    }
}

fn q<'a>(req: &'a WireRequest, k: &str) -> Option<&'a str> {
    req.query
        .iter()
        .find(|(kk, _)| kk == k)
        .map(|(_, v)| v.as_str())
}

fn nav() -> Value {
    json!({"code": -101, "data": {"isLogin": false, "wbi_img": {
        "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
        "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"}}})
}

/// 测试中的稿件代号（`BVa`、`BVb`、`BVc`、`BVz`、列表中的 `BV<n>`）对应的合法 BV 号：解析之前会在本地校验
/// BV 号的格式（ADR-006"CLI 易用性补丁第 2 轮"第 5 条），代号本身不是合法的 BV 号。标题、简介仍用代号。
fn bv(name: &str) -> String {
    let aid = match name {
        "BVa" => 1,
        "BVb" => 2,
        "BVc" => 3,
        "BVz" => 999,
        n => 100 + n[2..].parse::<u64>().unwrap(),
    };
    bili23_api::bvid::aid_to_bvid(aid).unwrap()
}

/// [`bv`] 的反向：合法的 BV 号 → 代号。
fn name_of(bvid: &str) -> String {
    match bili23_api::bvid::bvid_to_aid(bvid).unwrap() {
        1 => "BVa".into(),
        2 => "BVb".into(),
        3 => "BVc".into(),
        999 => "BVz".into(),
        aid => format!("BV{}", aid - 100),
    }
}

/// 一个合集：三个稿件，BVa 是两P的稿件；不同稿件的简介、UP 主不同（#498 的场景）。`bvid` 是合法的 BV 号。
fn view(bvid: &str) -> Value {
    let ep = |b: &str, aid: u64, pages: u64| {
        let ps: Vec<Value> = (1..=pages).map(|p| json!({"cid": aid * 10 + p, "page": p, "part": format!("{b}-P{p}"), "duration": 60})).collect();
        json!({"bvid": bv(b), "aid": aid, "cid": aid * 10 + 1, "title": b, "attribute": 0, "pages": ps, "arc": {"pic": "https://i0.hdslb.com/bfs/a.jpg", "pubdate": 1, "duration": 60}})
    };
    let name = name_of(bvid);
    let aid = match name.as_str() {
        "BVa" => 1,
        "BVb" => 2,
        _ => 3,
    };
    let pages: Vec<Value> = (1..=if name == "BVa" { 2 } else { 1 }).map(|p| json!({"cid": aid * 10 + p, "page": p, "part": format!("P{p}"), "duration": 60, "ctime": 1})).collect();
    json!({"code": 0, "data": {
        "bvid": bvid, "aid": aid, "cid": aid * 10 + 1, "title": name, "pic": "", "pubdate": 1, "duration": 60,
        "desc": format!("简介 {name}"), "tid": 1, "tid_v2": 2,
        "owner": {"name": format!("UP {name}"), "mid": aid, "face": ""},
        "rights": {"is_stein_gate": 0}, "is_upower_exclusive": false, "pages": pages,
        "ugc_season": {"id": 7, "mid": 9, "title": "合集C", "sections": [
            {"title": "S1", "episodes": [ep("BVa", 1, 2), ep("BVb", 2, 1)]},
            {"title": "S2", "episodes": [ep("BVc", 3, 1)]}
        ]}
    }})
}

fn collection_route(req: &WireRequest) -> Option<Value> {
    match req.endpoint {
        "L01" => Some(nav()),
        "P01" => Some(view(q(req, "bvid")?)),
        _ => None,
    }
}

async fn finish(app: &App, op: bili23_domain::OperationId) {
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .expect("操作超时");
}

fn items(snap: &bili23_domain::SessionSnapshot) -> Vec<&bili23_domain::NodeView> {
    snap.nodes.iter().filter(|n| n.item.is_some()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_sessions_are_isolated() {
    bili23_testkit::require_fixtures!("api/anon");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(Jitter {
        inner: ReplayTransport::open(&root).unwrap(),
        n: AtomicUsize::new(0),
    });
    let dir = temp_dir("iso");
    let app = start(t, &dir, "", Arc::new(MemoryStore::default()));
    for round in 0..30 {
        let a = app.open_session(None, ExpandPolicy::Natural).await;
        let b = app.open_session(None, ExpandPolicy::Natural).await;
        let mut sa = app.subscribe(Filter::session(a), Some(0));
        let mut sb = app.subscribe(Filter::session(b), Some(0));
        let (op_a, _) = app
            .add_sources(
                a,
                vec!["https://www.bilibili.com/video/BV1SXYt6jEWs".into()],
            )
            .await
            .unwrap();
        let (op_b, _) = app
            .add_sources(
                b,
                vec!["https://www.bilibili.com/bangumi/play/ss28324".into()],
            )
            .await
            .unwrap();
        // 快照与增量：B 进行中取快照，之后的增量与快照合起来恰好是最终结果，不缺不重
        let snap0 = app
            .session_snapshot(b, Projection::Tree, None)
            .await
            .unwrap();
        let mut after = app.subscribe(Filter::session(b), Some(snap0.seq));
        finish(&app, op_a).await;
        finish(&app, op_b).await;
        for (sub, me) in [(&mut sa, a), (&mut sb, b)] {
            let evs = sub.drain();
            assert!(!evs.is_empty());
            assert!(
                evs.iter().all(|e| e.scope.session_id == Some(me)),
                "第 {round} 轮：收到了别的会话的事件"
            );
            let seqs: Vec<u64> = evs.iter().map(|e| e.seq).collect();
            assert_eq!(
                seqs,
                (1..=seqs.len() as u64).collect::<Vec<_>>(),
                "第 {round} 轮：seq 不连续"
            );
            assert!(evs.iter().any(|e| e.kind == EventKind::OperationFinished));
        }
        let fin = app
            .session_snapshot(b, Projection::Tree, None)
            .await
            .unwrap();
        let mut known: HashSet<_> = snap0.nodes.iter().map(|n| n.node_id).collect();
        for e in after.drain() {
            assert!(e.seq > snap0.seq);
            if e.kind == EventKind::NodesAppended {
                for n in e.payload["nodes"].as_array().unwrap() {
                    let id: bili23_domain::NodeId =
                        serde_json::from_value(n["node_id"].clone()).unwrap();
                    assert!(known.insert(id), "第 {round} 轮：增量与快照重复");
                }
            }
        }
        let final_ids: HashSet<_> = fin.nodes.iter().map(|n| n.node_id).collect();
        assert_eq!(known, final_ids, "第 {round} 轮：快照 + 增量 ≠ 最终结果");
        let sa_snap = app
            .session_snapshot(a, Projection::Items, None)
            .await
            .unwrap();
        assert_eq!(sa_snap.total_nodes, 70);
        assert_eq!(items(&fin).len(), 169);
        // 关闭 A 不影响 B
        app.close_session(a).await.unwrap();
        assert!(
            app.session_snapshot(a, Projection::Tree, None)
                .await
                .is_err()
        );
        assert_eq!(
            app.session_snapshot(b, Projection::Items, None)
                .await
                .unwrap()
                .total_nodes,
            169
        );
        app.close_session(b).await.unwrap();
    }
    assert!(app.list_sessions().await.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn batch_target_only_and_metadata_isolation() {
    let t = Fake::new(collection_route);
    let dir = temp_dir("batch");
    let app = start(t, &dir, "", Arc::new(MemoryStore::default()));
    // 批量（TargetOnly）：只保留两个目标稿件，BVa 保留全部分P；不展开整个合集
    let s = app.open_session(None, ExpandPolicy::TargetOnly).await;
    let (op, srcs) = app
        .add_sources(
            s,
            vec![
                format!("https://www.bilibili.com/video/{}", bv("BVa")),
                format!("https://www.bilibili.com/video/{}", bv("BVb")),
            ],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let by_source = |id| {
        snap.nodes
            .iter()
            .filter(|n| n.source_id == id && n.item.is_some())
            .collect::<Vec<_>>()
    };
    let a_items = by_source(srcs[0]);
    let b_items = by_source(srcs[1]);
    assert_eq!(
        a_items.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(),
        ["BVa-P1", "BVa-P2"]
    );
    assert_eq!(
        b_items.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(),
        ["BVb"]
    );
    // 空章节（S2）不保留
    assert!(
        !snap
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Section && n.title == "S2")
    );
    // 元数据隔离（#498）：每个来源的简介、UP 主都是自己的
    let (_, meta_a) = app.node_detail(s, a_items[0].node_id).await.unwrap();
    let (_, meta_b) = app.node_detail(s, b_items[0].node_id).await.unwrap();
    assert_eq!(meta_a.unwrap()["description"], "简介 BVa");
    assert_eq!(meta_b.unwrap()["description"], "简介 BVb");
    for src in &snap.sources {
        assert!(matches!(&src.target, TargetState::Located { node_ids } if !node_ids.is_empty()));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn single_link_locates_target() {
    let t = Fake::new(collection_route);
    let dir = temp_dir("target");
    let app = start(t, &dir, "", Arc::new(MemoryStore::default()));
    // 不带 p=：合集中的多P稿件 → 定位到它的全部分P（#497 前半，BV1NhWk6xEgR 的形态）
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec![format!("https://www.bilibili.com/video/{}", bv("BVa"))],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert_eq!(items(&snap).len(), 4, "单链接按接口结构列出整个合集");
    let TargetState::Located { node_ids } = &snap.sources[0].target else {
        panic!("{:?}", snap.sources[0].target)
    };
    let titles: Vec<&str> = snap
        .nodes
        .iter()
        .filter(|n| node_ids.contains(&n.node_id))
        .map(|n| n.title.as_str())
        .collect();
    assert_eq!(titles, ["BVa-P1", "BVa-P2"]);
    assert_eq!(&snap.sources[0].suggested, node_ids);
    // 带 p=2：只有那一P
    let (op, _) = app
        .add_sources(
            s,
            vec![format!("https://www.bilibili.com/video/{}?p=2", bv("BVa"))],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let TargetState::Located { node_ids } = &snap.sources[1].target else {
        panic!()
    };
    assert_eq!(node_ids.len(), 1);
    // 单P稿件（BV1XrHy6BERF 的形态）
    let (op, _) = app
        .add_sources(
            s,
            vec![format!("https://www.bilibili.com/video/{}", bv("BVb"))],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let TargetState::Located { node_ids } = &snap.sources[2].target else {
        panic!()
    };
    assert_eq!(node_ids.len(), 1);
    // 同一会话中重复的条目被标记（建任务时去重）
    assert!(
        items(&snap)
            .iter()
            .any(|n| n.item.as_ref().unwrap().duplicate_in_session)
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// 列表播放页：合集有 3 页，目标在第 3 页；第 2 页的第一次请求按 `fail_page2` 返回 -412。
fn list_route(
    fail_page2: Arc<AtomicUsize>,
) -> impl Fn(&WireRequest) -> Option<Value> + Send + Sync {
    move |req| match req.endpoint {
        "L01" => Some(nav()),
        "P01" => Some(
            json!({"code": 0, "data": {"bvid": q(req, "bvid")?, "ugc_season": {"id": 7, "mid": 9}}}),
        ),
        // sid 不是系列（系列接口对非系列的 id 返回非 0 的 code）
        "P17" => Some(json!({"code": -400, "message": "not a series"})),
        "P18" => {
            let page: u64 = q(req, "page_num")?.parse().ok()?;
            if page == 2 && fail_page2.load(Ordering::SeqCst) > 0 {
                fail_page2.fetch_sub(1, Ordering::SeqCst);
                return Some(json!({"code": -412, "message": "请求被拦截"}));
            }
            let archives: Vec<Value> = (0..30)
                .map(|i| {
                    let n = (page - 1) * 30 + i;
                    let b = if page == 3 && i == 5 { bv("BVz") } else { bv(&format!("BV{n}")) };
                    json!({"aid": 100 + n, "bvid": b, "title": format!("t{n}"), "pic": "", "pubdate": 1, "duration": 1})
                })
                .collect();
            Some(
                json!({"code": 0, "data": {"meta": {"title": "合集L"}, "archives": archives, "page": {"total": 90}}}),
            )
        }
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn target_on_later_page_is_located_by_auto_loading() {
    let t = Fake::new(list_route(Arc::new(AtomicUsize::new(0))));
    let dir = temp_dir("later");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let mut sub = app.subscribe(Filter::session(s), Some(0));
    let (op, _) = app
        .add_sources(
            s,
            vec![format!(
                "https://www.bilibili.com/list/9?sid=7&bvid={}",
                bv("BVz")
            )],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(snap.total_nodes, 90);
    assert_eq!(snap.sources[0].loaded_pages, [1, 2, 3]);
    let TargetState::Located { node_ids } = &snap.sources[0].target else {
        panic!("{:?}", snap.sources[0].target)
    };
    let hit = snap
        .nodes
        .iter()
        .find(|n| n.node_id == node_ids[0])
        .unwrap();
    // 跨页序号连续（W7-4）
    assert_eq!(hit.item.as_ref().unwrap().item.order, 66);
    let orders: Vec<u64> = snap
        .nodes
        .iter()
        .map(|n| n.item.as_ref().unwrap().item.order)
        .collect();
    assert_eq!(orders, (1..=90).collect::<Vec<_>>());
    let kinds: Vec<EventKind> = sub.drain().iter().map(|e| e.kind).collect();
    let pending = kinds
        .iter()
        .position(|k| *k == EventKind::TargetPending)
        .unwrap();
    let located = kinds
        .iter()
        .position(|k| *k == EventKind::TargetLocated)
        .unwrap();
    assert!(pending < located);
    assert_eq!(t.count("P18"), 3);
    // 选择表达式：跨页的序号范围与 all
    let sel = app.resolve_selection(s, "1,3-5 !4").await.unwrap();
    assert_eq!(sel.node_ids.len(), 3);
    assert_eq!(sel.unresolved.len(), 3, "列表条目尚未展开");
    let sel = app.resolve_selection(s, "all page:3 target").await.unwrap();
    assert_eq!(sel.node_ids, node_ids.clone());
    assert!(sel.needs_loading.is_empty(), "已全部加载");
    assert!(app.resolve_selection(s, "bogus").await.is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn risk_control_pauses_automatic_loading_everywhere() {
    let fail = Arc::new(AtomicUsize::new(1));
    let t = Fake::new(list_route(fail.clone()));
    let dir = temp_dir("risk");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let mut global = app.subscribe(Filter::default(), None);
    // 会话 B 先正常加载了第 1 页
    let b = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, b_srcs) = app
        .add_sources(b, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    // 会话 A 的自动定位在第 2 页遇到 412：暂停，不重试
    let a = app.open_session(None, ExpandPolicy::Natural).await;
    let before_a = t.count("P18");
    let (op, srcs) = app
        .add_sources(
            a,
            vec![format!(
                "https://www.bilibili.com/list/9?sid=7&bvid={}",
                bv("BVz")
            )],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    assert!(app.risk_paused());
    let snap = app
        .session_snapshot(a, Projection::Tree, None)
        .await
        .unwrap();
    assert_eq!(snap.sources[0].state, SourceState::Paused);
    assert_eq!(t.count("P18") - before_a, 2, "412 之后不重试");
    assert!(
        global
            .drain()
            .iter()
            .any(|e| e.kind == EventKind::Notice && e.payload["code"] == "RISK_412")
    );
    assert_eq!(app.notices_pending().len(), 1);
    // 会话 B 的连续加载也暂停：不发请求
    let before = t.count("P18");
    let op = app.load_range(b, b_srcs[0], 2, 3).await.unwrap();
    finish(&app, op).await;
    assert_eq!(t.count("P18"), before, "风控暂停期间自动加载不发请求");
    assert_eq!(
        app.session_snapshot(b, Projection::Tree, None)
            .await
            .unwrap()
            .sources[0]
            .state,
        SourceState::Paused
    );
    // 用户手动重试：放行，成功后清除暂停
    let op = app.load_page(a, srcs[0], 2).await.unwrap();
    finish(&app, op).await;
    assert!(!app.risk_paused());
    assert!(app.notices_pending().is_empty(), "解除暂停后撤回通知");
    assert_eq!(
        app.session_snapshot(a, Projection::Tree, None)
            .await
            .unwrap()
            .sources[0]
            .state,
        SourceState::Loaded
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dormant_refresh_and_restore_sessions() {
    let secrets = Arc::new(MemoryStore::default());
    let dir = temp_dir("restore");
    let app = start(
        Fake::new(list_route(Arc::new(AtomicUsize::new(0)))),
        &dir,
        "restore_sessions = true\n",
        secrets.clone(),
    );
    assert!(app.restore_sessions().await.is_empty());
    let s = app
        .open_session(Some("标签一".into()), ExpandPolicy::Natural)
        .await;
    let (op, srcs) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    // 不属于界面的会话（MCP）：不在标签列表里，重启后也不恢复
    let private = app
        .open_private_session(ExpandPolicy::Natural, Vec::new())
        .await;
    let (op, _) = app
        .add_sources(
            private,
            vec!["https://www.bilibili.com/list/9?sid=7".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let listed: Vec<_> = app
        .list_sessions()
        .await
        .iter()
        .map(|x| x.session_id)
        .collect();
    assert_eq!(listed, [s]);
    let op = app.load_more(s, srcs[0]).await.unwrap();
    finish(&app, op).await;
    let before = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    // 休眠：释放节点，保留查询与页码
    app.make_dormant(s).await.unwrap();
    let d = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert!(d.dormant && d.nodes.is_empty());
    assert_eq!(d.sources[0].loaded_pages, [1, 2]);
    let op = app.refresh(s, None).await.unwrap();
    finish(&app, op).await;
    let after = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert!(!after.dormant);
    assert_eq!(
        before.nodes.iter().map(|n| n.node_id).collect::<Vec<_>>(),
        after.nodes.iter().map(|n| n.node_id).collect::<Vec<_>>(),
        "刷新后节点 ID 不变"
    );
    app.shutdown(Duration::from_secs(5)).await;
    // 重启：只恢复查询、页码与标签顺序
    let app2 = start(
        Fake::new(list_route(Arc::new(AtomicUsize::new(0)))),
        &dir,
        "restore_sessions = true\n",
        secrets,
    );
    let restored = app2.restore_sessions().await;
    assert_eq!(restored.len(), 1);
    let snap = app2
        .session_snapshot(restored[0], Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(snap.title, "标签一");
    assert_eq!(snap.sources[0].loaded_pages, [1, 2]);
    assert_eq!(snap.total_nodes, 60);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resolve_unresolved_items_keeps_node_ids() {
    let route = list_route(Arc::new(AtomicUsize::new(0)));
    let t = Fake::new(move |req| {
        if req.endpoint == "D05" {
            return Some(
                json!({"code": 0, "data": [{"tag_id": 1, "tag_name": "标签甲"}, {"tag_id": 2, "tag_name": "标签乙"}]}),
            );
        }
        if req.endpoint == "P01" && q(req, "bvid") == Some(bv("BV0").as_str()) {
            // 两P的普通稿件（不属于合集）
            let mut v = view(&bv("BVa"));
            v["data"]["ugc_season"] = Value::Null;
            v["data"]["bvid"] = json!(bv("BV0"));
            return Some(v);
        }
        route(req)
    });
    let dir = temp_dir("resolve");
    let app = start(t, &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let first = snap.nodes[0].node_id;
    assert!(snap.nodes[0].item.as_ref().unwrap().item.unresolved);
    let op = app.resolve_nodes(s, vec![first]).await.unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let node = snap.nodes.iter().find(|n| n.node_id == first).unwrap();
    assert_eq!(node.kind, NodeKind::MultiPart, "多P稿件展开为分组，ID 不变");
    assert_eq!(
        snap.nodes
            .iter()
            .filter(|n| n.parent_id == Some(first))
            .count(),
        2
    );
    // 详情：列表的元数据之上补上稿件自己的简介与 UP 主；标签单独取
    let part = snap
        .nodes
        .iter()
        .find(|n| n.parent_id == Some(first))
        .unwrap()
        .node_id;
    let meta = app.node_detail(s, part).await.unwrap().1.unwrap();
    assert_eq!(meta["description"], "简介 BVa");
    assert_eq!(meta["uploader"], "UP BVa");
    // 命名用的是同一份元数据：列表里展开的条目也有 UP 主
    assert_eq!(
        app.naming_input(s, part).unwrap().vars.get("uploader"),
        bili23_naming::Value::text("UP BVa").as_ref()
    );
    assert_eq!(app.node_tags(s, part).await.unwrap(), ["标签甲", "标签乙"]);
    assert!(app.node_tags(s, first).await.unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// 点选的条目换成可以下载的条目：没有展开的列出来，展开后的多P换成各分P，重复的只留一个。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn expand_nodes_replaces_groups_with_their_items() {
    let route = list_route(Arc::new(AtomicUsize::new(0)));
    let t = Fake::new(move |req| {
        if req.endpoint == "P01" {
            let mut v = view(&bv("BVa"));
            v["data"]["ugc_season"] = Value::Null;
            v["data"]["bvid"] = json!(bv("BV0"));
            return Some(v);
        }
        route(req)
    });
    let dir = temp_dir("expand");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let first = snap.nodes[0].node_id;
    let r = app.expand_nodes(s, &[first, first]).await.unwrap();
    assert_eq!((r.node_ids, r.unresolved), (vec![], vec![first]));
    assert_eq!(t.count("P01"), 0, "不发请求");
    let op = app.resolve_nodes(s, vec![first]).await.unwrap();
    finish(&app, op).await;
    let r = app.expand_nodes(s, &[first]).await.unwrap();
    assert_eq!((r.node_ids.len(), r.unresolved.len()), (2, 0));
    let again = app.expand_nodes(s, &[r.node_ids[1], first]).await.unwrap();
    assert_eq!(again.node_ids, [r.node_ids[1], r.node_ids[0]]);
    let e = app
        .expand_nodes(s, &[bili23_domain::NodeId::from_u128(1)])
        .await
        .unwrap_err();
    assert_eq!(e.code, bili23_domain::ErrorCode::ArgInvalid);
    let _ = std::fs::remove_dir_all(dir);
}

/// 不允许读取的链接类型（MCP 的历史记录开关）：直接的链接不发请求，短链展开后也不行。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn denied_link_kinds_are_not_read() {
    use bili23_domain::LinkKind;
    let lists = list_route(Arc::new(AtomicUsize::new(0)));
    let t = Fake::new(move |req| match req.endpoint {
        "P23" => Some(json!("https://www.bilibili.com/list/9?sid=7")),
        _ => lists(req),
    });
    let dir = temp_dir("denied");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let s = app
        .open_private_session(
            ExpandPolicy::Natural,
            vec![LinkKind::History, LinkKind::WatchLater],
        )
        .await;
    let (op, _) = app
        .add_sources(
            s,
            vec!["bili23://history".into(), "bili23://watch_later".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(snap.sources.len(), 2);
    for x in &snap.sources {
        assert_eq!(x.state, SourceState::Failed);
        assert_eq!(
            x.error.as_ref().unwrap().context["reason"],
            "link_kind_denied"
        );
    }
    assert!(t.seen.lock().unwrap().is_empty(), "不应发出请求");

    // 短链要展开后才知道类型：解析结果丢弃
    let s = app
        .open_private_session(ExpandPolicy::Natural, vec![LinkKind::List])
        .await;
    let (op, _) = app
        .add_sources(s, vec!["https://b23.tv/abc".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let e = snap.sources[0].error.as_ref().unwrap();
    assert_eq!(e.context["reason"], "link_kind_denied", "{e:?}");
    assert!(snap.nodes.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn favorite_cover_and_thumbnail_cache() {
    let t = Fake::new(|req| match req.endpoint {
        "P14" => Some(json!({"code": 0, "data": {"cover": ""}})),
        "P10" => Some(
            json!({"code": 0, "data": {"medias": [{"cover": "http://i0.hdslb.com/bfs/archive/first.jpg"}]}}),
        ),
        _ => None,
    });
    let dir = temp_dir("cover");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let p = app
        .favorite_cover(1, SizeClass::Small)
        .await
        .unwrap()
        .unwrap();
    assert!(p.is_file());
    assert!(p.starts_with(std::path::Path::new(&app.paths().cache).join("covers")));
    // 第二次命中缓存，不再下载图片
    let again = app
        .cover_thumbnail(
            "http://i0.hdslb.com/bfs/archive/first.jpg",
            SizeClass::Small,
        )
        .await
        .unwrap();
    assert_eq!(again, p);
    assert_eq!(t.count("D04"), 1);
    let img = t
        .seen
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.endpoint == "D04")
        .unwrap()
        .url
        .clone();
    assert!(img.ends_with("@160w_100h_1c.webp") && img.starts_with("https://"));
    // 另存：格式由扩展名决定，由图床转换；不支持的扩展名不发请求
    let url = "http://i0.hdslb.com/bfs/archive/first.jpg";
    let out = dir.join("封面.PNG");
    app.save_cover(url, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), [0xFF, 0xD8, 1, 2]);
    let last = t.seen.lock().unwrap().last().unwrap().url.clone();
    assert_eq!(last, "https://i0.hdslb.com/bfs/archive/first.jpg@.png");
    let seen = t.count("D04");
    let err = app
        .save_cover(url, &dir.join("cover.txt"))
        .await
        .unwrap_err();
    assert_eq!(err.code, bili23_domain::ErrorCode::ArgInvalid);
    assert!(
        app.save_cover("https://example.com/a.jpg", &dir.join("x.jpg"))
            .await
            .is_err()
    );
    assert_eq!(t.count("D04"), seen);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cookie_login_persists_and_logout_clears() {
    let logged_in = json!({"code": 0, "data": {"isLogin": true, "mid": 42, "uname": "测试", "face": "", "vipStatus": 0,
        "wbi_img": {"img_url": "https://i0.hdslb.com/bfs/wbi/a.png", "sub_url": "https://i0.hdslb.com/bfs/wbi/b.png"}}});
    let state = Arc::new(Mutex::new(true));
    let st = state.clone();
    let t = Fake::new(move |req| match req.endpoint {
        "L01" => Some(if *st.lock().unwrap() {
            logged_in.clone()
        } else {
            nav()
        }),
        "L07" => Some(json!({"code": 0})),
        _ => None,
    });
    let secrets = Arc::new(MemoryStore::default());
    let dir = temp_dir("login");
    let app = start(t.clone(), &dir, "", secrets.clone());
    let mut sub = app.subscribe(Filter::default(), None);
    let status = app
        .login_cookie_import("SESSDATA=s; bili_jct=j; DedeUserID=42; DedeUserID__ckMd5=m")
        .await
        .unwrap();
    assert!(status.logged_in && status.uid == Some(42));
    assert!(
        secrets.get("account:42").unwrap().is_some(),
        "凭据存进凭据库"
    );
    assert!(
        sub.drain()
            .iter()
            .any(|e| e.kind == EventKind::AuthStateChanged)
    );
    // 重启后凭据从凭据库恢复
    let app2 = start(t.clone(), &dir, "", secrets.clone());
    assert!(app2.login_status().await.unwrap().logged_in);
    let cookie = t
        .seen
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .header("Cookie")
        .unwrap_or_default()
        .to_owned();
    assert!(cookie.contains("SESSDATA=s"));
    // 登出：清空本地凭据并删除凭据库条目
    *state.lock().unwrap() = false;
    app2.logout().await.unwrap();
    assert!(secrets.get("account:42").unwrap().is_none());
    assert!(!app2.login_status().await.unwrap().logged_in);
    let _ = std::fs::remove_dir_all(dir);
}

/// 同一个数据目录上的几个进程（这里用几个 App 实例模拟）互不覆盖：命令行退出时不改界面的登录状态与标签页
/// （P7 清单 F1、F2）；一直开着的 MCP 在用到之前读到新的配置与账号（F3）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)] // 一个用例按时间顺序走完登录、重新登录、换号、退出
async fn processes_do_not_overwrite_each_other() {
    let cookie = |uid: u32, sess: &str| {
        format!("SESSDATA={sess}; bili_jct=j; DedeUserID={uid}; DedeUserID__ckMd5=m")
    };
    let route = |req: &WireRequest| match req.endpoint {
        "L01" => Some(
            if req
                .header("Cookie")
                .unwrap_or_default()
                .contains("SESSDATA")
            {
                json!({"code": 0, "data": {"isLogin": true, "mid": 42, "uname": "测试", "face": "", "vipStatus": 1,
                "wbi_img": {"img_url": "https://i0.hdslb.com/bfs/wbi/a.png", "sub_url": "https://i0.hdslb.com/bfs/wbi/b.png"}}})
            } else {
                nav()
            },
        ),
        "L07" => Some(json!({"code": 0})),
        _ => list_route(Arc::new(AtomicUsize::new(0)))(req),
    };
    let secrets = Arc::new(MemoryStore::default());
    let dir = temp_dir("processes");
    let conf = "restore_sessions = true\n";
    let fake = || Fake::new(route);
    let sent = |t: &Fake| {
        t.seen
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .header("Cookie")
            .unwrap_or_default()
            .to_owned()
    };
    let state = |name: &str| std::fs::read_to_string(dir.join("data/state").join(name)).unwrap();

    // 三个进程都在登录之前启动
    let cli = start(fake(), &dir, conf, secrets.clone());
    let mcp_net = fake();
    let mcp = start(mcp_net.clone(), &dir, conf, secrets.clone());
    let gui = start(fake(), &dir, conf, secrets.clone());
    gui.restore_sessions().await;
    let tab = gui
        .open_session(Some("界面的标签".into()), ExpandPolicy::Natural)
        .await;
    let (op, _) = gui
        .add_sources(tab, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&gui, op).await;
    gui.login_cookie_import(&cookie(42, "one")).await.unwrap();
    assert!(state("device.json").contains("\"42\""));

    // F1：命令行初始化风控参数、退出，都不改登录状态
    cli.open_session(Some("命令行的".into()), ExpandPolicy::Natural)
        .await;
    cli.bootstrap().await;
    cli.shutdown(Duration::from_secs(5)).await;
    assert!(state("device.json").contains("\"42\""));
    // F2：界面先退出、保存了标签页，之后退出的命令行不换掉它
    let late = start(fake(), &dir, conf, secrets.clone());
    late.open_session(Some("命令行的".into()), ExpandPolicy::Natural)
        .await;
    gui.shutdown(Duration::from_secs(5)).await;
    late.shutdown(Duration::from_secs(5)).await;
    let saved = state("sessions.json");
    assert!(
        saved.contains("界面的标签") && !saved.contains("命令行的"),
        "{saved}"
    );

    // F3：一直开着的进程发现登录、同一个账号重新登录、换号、退出
    assert!(!mcp.login_status().await.unwrap().logged_in);
    mcp.reload_external().await;
    mcp.ensure_account().await;
    assert!(sent(&mcp_net).contains("SESSDATA=one"));
    let gui = start(fake(), &dir, conf, secrets.clone());
    gui.login_cookie_import(&cookie(42, "two")).await.unwrap();
    mcp.reload_external().await;
    assert!(mcp.login_status().await.unwrap().logged_in);
    assert!(sent(&mcp_net).contains("SESSDATA=two"));
    gui.login_cookie_import(&cookie(43, "three")).await.unwrap();
    mcp.bootstrap().await;
    assert!(state("device.json").contains("\"43\""));
    mcp.reload_external().await;
    mcp.login_status().await.unwrap();
    assert!(sent(&mcp_net).contains("SESSDATA=three"));
    gui.logout().await.unwrap();
    mcp.reload_external().await;
    assert!(!mcp.login_status().await.unwrap().logged_in);

    // 配置：改动读得到；文件暂时不合法时沿用原来的
    assert_eq!(
        mcp.config_get(Some("mcp.read_only")).await.unwrap(),
        json!(false)
    );
    gui.config_set("mcp.read_only", json!(true)).await.unwrap();
    mcp.reload_external().await;
    assert_eq!(
        mcp.config_get(Some("mcp.read_only")).await.unwrap(),
        json!(true)
    );
    std::fs::write(gui.config_path(), "[mcp\n").unwrap();
    mcp.reload_external().await;
    assert_eq!(
        mcp.config_get(Some("mcp.read_only")).await.unwrap(),
        json!(true)
    );

    // 退出登录时，别的进程已经换成另一个账号：不动它
    start(fake(), &dir, conf, secrets.clone())
        .login_cookie_import(&cookie(42, "four"))
        .await
        .unwrap();
    let old = start(fake(), &dir, conf, secrets.clone());
    gui.login_cookie_import(&cookie(43, "five")).await.unwrap();
    old.logout().await.unwrap();
    assert!(state("device.json").contains("\"43\""));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_on_bangumi_and_sweep() {
    bili23_testkit::require_fixtures!("api/anon");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(ReplayTransport::open(&root).unwrap());
    let dir = temp_dir("sel");
    let app = start(
        t,
        &dir,
        "dormant_after_minutes = 0\n",
        Arc::new(MemoryStore::default()),
    );
    let s: SessionId = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec!["https://www.bilibili.com/bangumi/play/ss28324".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let all = app
        .resolve_selection(s, "loaded")
        .await
        .unwrap()
        .node_ids
        .len();
    let main = app
        .resolve_selection(s, "main")
        .await
        .unwrap()
        .node_ids
        .len();
    let named = app
        .resolve_selection(s, "section:\"正片\"")
        .await
        .unwrap()
        .node_ids
        .len();
    assert_eq!(all, 169);
    assert!(main > 0 && main < all, "main = {main}");
    assert_eq!(main, named);
    assert_eq!(
        app.resolve_selection(s, "available !main")
            .await
            .unwrap()
            .node_ids
            .len()
            + main,
        all
    );
    let first_section = app
        .resolve_selection(s, "section:1")
        .await
        .unwrap()
        .node_ids
        .len();
    assert_eq!(first_section, main);
    // 媒体库为空：`not-in-library` 不去掉任何条目，媒体库可用（P3 接入后）
    let all = app
        .resolve_selection(s, "all")
        .await
        .unwrap()
        .node_ids
        .len();
    let r = app.resolve_selection(s, "not-in-library").await.unwrap();
    assert!(!r.library_unavailable);
    assert_eq!(r.node_ids.len(), all);
    // 空闲超过阈值（0 分钟）的会话转为休眠
    assert_eq!(app.sweep_dormant().await, 1);
    assert!(app.list_sessions().await[0].dormant);
    let _ = std::fs::remove_dir_all(dir);
}

/// #497 / `21829991` 的验收用例，用第 10 项补录的真实录制回放（BV1NhWk6xEgR：合集中的多P稿件，在合集第 2 页；
/// BV1XrHy6BERF：合集中的单P稿件）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn issue_497_with_recordings() {
    bili23_testkit::require_fixtures!("api/anon");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(ReplayTransport::open(&root).unwrap());
    let dir = temp_dir("497");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let located = |snap: &bili23_domain::SessionSnapshot, i: usize| -> Vec<String> {
        let TargetState::Located { node_ids } = &snap.sources[i].target else {
            panic!("{:?}；缺失的录制：{:?}", snap.sources[i].target, t.misses())
        };
        snap.nodes
            .iter()
            .filter(|n| node_ids.contains(&n.node_id))
            .map(|n| n.item.as_ref().unwrap().item.bvid.clone())
            .collect()
    };

    // 单链接（#497 前半）：列出整个合集，定位到目标稿件（多P稿件定位到它的全部分P）
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    for url in [
        "https://www.bilibili.com/video/BV1NhWk6xEgR",
        "https://www.bilibili.com/video/BV1XrHy6BERF",
    ] {
        let (op, _) = app.add_sources(s, vec![url.into()]).await.unwrap();
        finish(&app, op).await;
    }
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    assert_eq!(located(&snap, 0), ["BV1NhWk6xEgR"; 3]);
    assert_eq!(located(&snap, 1), ["BV1XrHy6BERF"]);
    assert_eq!(items(&snap).len(), 96 + 19, "单链接按接口结构列出整个合集");

    // 列表播放页，目标在合集第 2 页：自动加载第 2 页后定位，跨页序号连续
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec!["https://www.bilibili.com/list/476537935?sid=8537223&bvid=BV1NhWk6xEgR".into()],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(snap.sources[0].loaded_pages, [1, 2]);
    assert_eq!(located(&snap, 0), ["BV1NhWk6xEgR"]);
    let orders: Vec<u64> = snap
        .nodes
        .iter()
        .map(|n| n.item.as_ref().unwrap().item.order)
        .collect();
    assert_eq!(orders, (1..=32).collect::<Vec<_>>());

    // 批量（#497 后半）：每条链接只保留目标稿件，多P保留全部分P
    let s = app.open_session(None, ExpandPolicy::TargetOnly).await;
    let (op, _) = app
        .add_sources(
            s,
            vec![
                "https://www.bilibili.com/video/BV1NhWk6xEgR".into(),
                "https://www.bilibili.com/video/BV1XrHy6BERF".into(),
            ],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let bvids: Vec<&str> = items(&snap)
        .iter()
        .map(|n| n.item.as_ref().unwrap().item.bvid.as_str())
        .collect();
    assert_eq!(
        bvids,
        [
            "BV1NhWk6xEgR",
            "BV1NhWk6xEgR",
            "BV1NhWk6xEgR",
            "BV1XrHy6BERF"
        ]
    );
    assert!(t.misses().is_empty(), "缺失的录制：{:?}", t.misses());
    let _ = std::fs::remove_dir_all(dir);
}

/// 条目的库内状态与任务状态（P5-18）：没有展开的稿件按分P汇总，展开后按分P；变化时只通知有变化的节点。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)] // 一条完整的状态变化链
async fn item_states_follow_library_and_tasks() {
    use bili23_domain::{
        CheckScope, ContentKind, FileRole, ItemStatus, TaskId, TaskState, VariantKind,
        VariantProfile,
    };
    use bili23_library::{RegFile, Registration};

    let route = list_route(Arc::new(AtomicUsize::new(0)));
    let dir = temp_dir("states");
    let app = start(Fake::new(route), &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let snapshot = || async {
        app.session_snapshot(s, Projection::Items, None)
            .await
            .unwrap()
            .nodes
    };
    let nodes = snapshot().await;
    let key = |i: usize| {
        let it = nodes[i].item.as_ref().unwrap();
        it.source_key.as_ref().unwrap().to_string()
    };

    // 媒体库里有第 0 个稿件的一个分P
    let file = dir.join("dl").join("v.mp4");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"video").unwrap();
    app.library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: format!("{}:77", key(0)),
            content_kind: ContentKind::Ugc,
            title: "v".into(),
            groups: vec![],
            meta: bili23_domain::MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: dir.join("dl"),
            files: vec![RegFile {
                path: file.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();
    let state = |nodes: &[bili23_domain::NodeView], i: usize| {
        let it = nodes[i].item.clone().unwrap();
        (it.library_state, it.task_state)
    };
    assert_eq!(state(&snapshot().await, 0), (None, None), "没有启用时不带");

    app.track_item_states();
    let now = snapshot().await;
    let lib = state(&now, 0).0.unwrap();
    assert_eq!(
        (lib.status, lib.parts_complete),
        (ItemStatus::Partial, Some(1)),
        "分P总数未知"
    );
    assert_eq!(state(&now, 1), (None, None));
    // 分P总数未知的稿件不算"已下载"，`not-in-library` 仍然选上
    let sel = app.resolve_selection(s, "not-in-library").await.unwrap();
    assert!(sel.node_ids.contains(&now[0].node_id));

    let mut sub = app.subscribe(
        Filter {
            kinds: vec![EventKind::NodesUpdated],
            ..Filter::session(s)
        },
        None,
    );
    let mut updated = async || {
        tokio::time::timeout(Duration::from_secs(10), sub.recv())
            .await
            .expect("没有收到 parse.nodes_updated")
            .unwrap()
            .payload["node_ids"]
            .clone()
    };

    // 第 1 个稿件的分P排队：只通知这个节点
    app.ensure_tasks_mode(bili23_app::tasks::TaskMode::Manage)
        .await
        .unwrap();
    let task = TaskId::from_u128(2);
    app.create_tasks(vec![bili23_download::NewTask {
        id: task,
        state: TaskState::Queued,
        title: "t".into(),
        content_kind: ContentKind::Ugc,
        source_key: format!("{}:88", key(1)),
        batch_id: None,
        created_at_ms: 1,
        preview_path: None,
        spec: json!({}),
    }])
    .await
    .unwrap();
    assert_eq!(updated().await, json!([nodes[1].node_id]));
    let t = state(&snapshot().await, 1).1.unwrap();
    assert_eq!((t.task_id, t.state), (task, TaskState::Queued));
    // 取消后任务已结束，状态去掉
    app.task_cancel(vec![task]).await.unwrap();
    assert_eq!(updated().await, json!([nodes[1].node_id]));
    assert_eq!(state(&snapshot().await, 1), (None, None));

    // 文件被删掉：检查之后第 0 个稿件不再是已下载
    std::fs::remove_file(&file).unwrap();
    let op = app.library_check(CheckScope::All, true).await.unwrap();
    app.wait_operation(op).await;
    assert_eq!(updated().await, json!([nodes[0].node_id]));
    assert_eq!(state(&snapshot().await, 0), (None, None));
    let _ = std::fs::remove_dir_all(dir);
}

/// 条目能不能下载取决于当前账号（G16b）：登录大会员后，"大会员"的剧集变为可以下载，并通知前端；
/// 选择表达式 `available` 用同一套判断，还没有查过账号时先查一次。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn item_access_follows_account() {
    use bili23_domain::ItemAccess;
    let vip = json!({"code": 0, "data": {"isLogin": true, "mid": 42, "uname": "测试", "face": "", "vipStatus": 1,
        "wbi_img": {"img_url": "https://i0.hdslb.com/bfs/wbi/a.png", "sub_url": "https://i0.hdslb.com/bfs/wbi/b.png"}}});
    let t = Fake::new(move |req| match req.endpoint {
        "L01" => Some(vip.clone()),
        "L07" => Some(json!({"code": 0})),
        "P04" => {
            let ep = |n: u64, badge: &str| json!({"ep_id": n, "aid": n, "bvid": bv("BVa"), "cid": n, "title": n.to_string(), "show_title": format!("第{n}话"), "duration": 1000, "badge": badge});
            Some(
                json!({"code": 0, "result": {"season_id": 1, "season_title": "番", "type": 1,
                "episodes": [ep(1, ""), ep(2, "会员"), ep(3, "付费")]}}),
            )
        }
        _ => None,
    });
    let secrets = Arc::new(MemoryStore::default());
    let dir = temp_dir("access");
    let app = start(t.clone(), &dir, "", secrets.clone());
    app.track_item_states();
    let open = async |app: &App| {
        let s = app.open_session(None, ExpandPolicy::Natural).await;
        let (op, _) = app
            .add_sources(s, vec!["https://www.bilibili.com/bangumi/play/ss1".into()])
            .await
            .unwrap();
        finish(app, op).await;
        s
    };
    let s = open(&app).await;
    let access = async || {
        let snap = app
            .session_snapshot(s, Projection::Items, None)
            .await
            .unwrap();
        items(&snap)
            .iter()
            .map(|n| n.item.as_ref().unwrap().access)
            .collect::<Vec<_>>()
    };
    let (yes, maybe) = (ItemAccess::Allowed, ItemAccess::Restricted);
    assert_eq!(access().await, [yes, maybe, maybe]);
    let count = async |app: &App, s| {
        let r = app.resolve_selection(s, "available").await.unwrap();
        r.node_ids.len()
    };
    assert_eq!(count(&app, s).await, 1);
    assert_eq!(t.count("L01"), 0, "没有凭据时不查账号");

    let mut sub = app.subscribe(
        Filter {
            kinds: vec![EventKind::NodesUpdated],
            ..Filter::session(s)
        },
        None,
    );
    app.login_cookie_import("SESSDATA=s; bili_jct=j; DedeUserID=42; DedeUserID__ckMd5=m")
        .await
        .unwrap();
    let e = tokio::time::timeout(Duration::from_secs(10), sub.recv())
        .await
        .expect("没有收到 parse.nodes_updated")
        .unwrap();
    assert_eq!(e.payload["node_ids"].as_array().unwrap().len(), 1);
    assert_eq!(e.payload["nodes"][0]["item"]["access"], "allowed");
    assert_eq!(access().await, [yes, yes, maybe], "大会员不等于买过");

    // 重新启动后还没有查过账号（CLI 就是这样）：`available` 先查一次
    let app2 = start(t.clone(), &dir, "", secrets);
    let s2 = open(&app2).await;
    assert_eq!(count(&app2, s2).await, 2);
    app.logout().await.unwrap();
    assert_eq!(access().await, [yes, maybe, maybe]);
    let _ = std::fs::remove_dir_all(dir);
}

/// 空闲时在后台展开（`parse.background_resolve`）：默认不做；打开后每次展开一个，失败的不再重试。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn background_resolve_is_opt_in_and_does_not_retry() {
    let t = Fake::new(|req| match req.endpoint {
        "L01" => Some(nav()),
        "P17" => Some(json!({"code": -400, "message": "not a series"})),
        "P18" => {
            let a = |b: &str, aid: u64| json!({"aid": aid, "bvid": bv(b), "title": b, "pic": "", "pubdate": 1, "duration": 1});
            Some(
                json!({"code": 0, "data": {"meta": {"title": "合集"}, "archives": [a("BVz", 999), a("BVb", 2)], "page": {"total": 2}}}),
            )
        }
        "P01" if q(req, "bvid") == Some(&bv("BVb")) => Some(view(&bv("BVb"))),
        "P01" => Some(json!({"code": -404, "message": "啥都木有"})),
        _ => None,
    });
    let dir = temp_dir("bg");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let unresolved = async || {
        let snap = app
            .session_snapshot(s, Projection::Items, None)
            .await
            .unwrap();
        items(&snap)
            .iter()
            .filter(|n| n.item.as_ref().unwrap().item.unresolved)
            .count()
    };
    assert_eq!(unresolved().await, 2);
    let before = t.count("P01");
    assert_eq!(
        app.list_sessions().await[0].title,
        "合集",
        "标签标题换成解析到的标题"
    );
    assert!(!app.background_resolve_step().await, "默认关闭");
    assert_eq!(t.count("P01"), before);

    app.config_set("parse.background_resolve", json!(true))
        .await
        .unwrap();
    assert!(app.background_resolve_step().await);
    assert_eq!(unresolved().await, 2, "第一个已失效，展开失败");
    assert!(app.background_resolve_step().await);
    assert_eq!(unresolved().await, 1);
    let after = t.count("P01");
    assert!(!app.background_resolve_step().await, "失败过的不再重试");
    assert_eq!(t.count("P01"), after);
    let _ = std::fs::remove_dir_all(dir);
}

/// 互动视频：cid 10 → 11、12（12 回到 10），`graph_version` 为 7。
fn interactive_route(req: &WireRequest) -> Option<Value> {
    let choice = |id: u64, cid: u64| json!({"id": id, "option": format!("选{id}"), "cid": cid});
    match req.endpoint {
        "L01" => Some(nav()),
        "P01" => {
            let mut v = view(q(req, "bvid")?);
            let data = v["data"].as_object_mut().unwrap();
            data.remove("ugc_season");
            data["rights"]["is_stein_gate"] = json!(1);
            data["cid"] = json!(10);
            Some(v)
        }
        "D02" => Some(json!({"code": 0, "data": {"interaction": {"graph_version": 7}}})),
        "P02" => {
            let (title, choices) = match q(req, "edge_id")? {
                "0" => ("起点", vec![choice(1, 11), choice(2, 12)]),
                "1" => ("左", vec![]),
                "2" => ("右", vec![choice(3, 10)]),
                _ => ("起点", vec![]),
            };
            Some(
                json!({"code": 0, "data": {"title": title, "edges": {"questions": [{"choices": choices}]}}}),
            )
        }
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interactive_state_is_visible_in_snapshots() {
    use bili23_domain::ExploreStatus;
    let t = Fake::new(interactive_route);
    let dir = temp_dir("interactive");
    let app = start(t.clone(), &dir, "", Arc::new(MemoryStore::default()));
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, srcs) = app
        .add_sources(
            s,
            vec![format!("https://www.bilibili.com/video/{}", bv("BVb"))],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let snap = || async {
        app.session_snapshot(s, Projection::Tree, None)
            .await
            .unwrap()
    };
    let state =
        |x: &bili23_domain::SessionSnapshot| x.sources[0].interactive.clone().expect("互动视频");
    // 解析后只有根分组；快照里能看出还没有探查，不会自动发探查请求
    let before = snap().await;
    assert_eq!(state(&before).status, ExploreStatus::Unexplored);
    assert_eq!(state(&before).node_id, before.nodes[0].node_id);
    assert!(items(&before).is_empty());
    assert_eq!(t.count("P02"), 0);

    // 上限 1：只探查了一部分
    let root = state(&before).node_id;
    let op = app.explore_interactive(s, root, Some(1)).await.unwrap();
    finish(&app, op).await;
    let part = snap().await;
    assert_eq!(state(&part).status, ExploreStatus::Partial);
    assert_eq!(state(&part).operation_id, None);
    assert_eq!(items(&part).len(), 1);

    // 继续：探查完，已有的节点 ID 不变
    let op = app.explore_interactive(s, root, None).await.unwrap();
    finish(&app, op).await;
    let full = snap().await;
    assert_eq!(state(&full).status, ExploreStatus::Complete);
    assert_eq!(items(&full).len(), 3);
    assert_eq!(items(&full)[0].node_id, items(&part)[0].node_id);

    // 刷新后保留；休眠再恢复后要重新探查
    let op = app.refresh(s, Some(srcs[0])).await.unwrap();
    finish(&app, op).await;
    assert_eq!(state(&snap().await).status, ExploreStatus::Complete);
    app.make_dormant(s).await.unwrap();
    assert!(snap().await.sources[0].interactive.is_none());
    let op = app.refresh(s, None).await.unwrap();
    finish(&app, op).await;
    assert_eq!(state(&snap().await).status, ExploreStatus::Unexplored);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interactive_exploration_can_be_cancelled_and_reports_errors() {
    use bili23_domain::ExploreStatus;
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let broken = fail.clone();
    let t = Fake::new(move |req| {
        if req.endpoint == "D02" && broken.load(Ordering::SeqCst) {
            return Some(json!({"code": 0, "data": {}}));
        }
        interactive_route(req)
    });
    let dir = temp_dir("interactive-cancel");
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 5000\n",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.clone()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(t),
        ..AppOptions::default()
    })
    .unwrap();
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec![format!("https://www.bilibili.com/video/{}", bv("BVb"))],
        )
        .await
        .unwrap();
    finish(&app, op).await;
    let state = || async {
        app.session_snapshot(s, Projection::Tree, None)
            .await
            .unwrap()
            .sources[0]
            .interactive
            .clone()
            .unwrap()
    };
    let root = state().await.node_id;
    let mut sub = app.subscribe(Filter::session(s), Some(0));
    let op = app.explore_interactive(s, root, None).await.unwrap();
    // 进行中：快照给出操作，重复调用返回同一个操作
    let running = state().await;
    assert_eq!(running.status, ExploreStatus::Exploring);
    assert_eq!(running.operation_id, Some(op));
    assert_eq!(app.explore_interactive(s, root, None).await.unwrap(), op);
    // 第一个节点出现后取消，已探查到的保留
    tokio::time::timeout(Duration::from_secs(4), async {
        while app
            .session_snapshot(s, Projection::Items, None)
            .await
            .unwrap()
            .total_nodes
            == 0
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("没有探查到节点");
    assert!(app.cancel_operation(op).await);
    finish(&app, op).await;
    let after = state().await;
    assert_eq!(after.status, ExploreStatus::Partial);
    assert_eq!(after.operation_id, None);
    assert!(sub.drain().iter().any(|e| {
        e.kind == EventKind::SourceStateChanged
            && e.payload["hints"][0]["interactive_explored"]["cancelled"] == true
    }));

    // 接口出错：操作以错误结束，状态不会停在"探查中"
    fail.store(true, Ordering::SeqCst);
    let op = app.explore_interactive(s, root, None).await.unwrap();
    finish(&app, op).await;
    assert_eq!(state().await.status, ExploreStatus::Partial);
    assert!(
        sub.drain()
            .iter()
            .any(|e| { e.kind == EventKind::OperationFinished && e.payload["ok"] == false })
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn load_range_skips_loaded_pages_and_can_be_cancelled() {
    /// 第 3 页一直不返回，等着被取消
    struct Stall(Arc<Fake>);
    impl Transport for Stall {
        fn execute<'a>(
            &'a self,
            req: &'a WireRequest,
        ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
            if req.endpoint == "P18" && q(req, "page_num") == Some("3") {
                self.0.seen.lock().unwrap().push(req.clone());
                return Box::pin(std::future::pending());
            }
            self.0.execute(req)
        }
    }
    let t = Fake::new(list_route(Arc::new(AtomicUsize::new(0))));
    let dir = temp_dir("range");
    let app = start(
        Arc::new(Stall(t.clone())),
        &dir,
        "",
        Arc::new(MemoryStore::default()),
    );
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, srcs) = app
        .add_sources(s, vec!["https://www.bilibili.com/list/9?sid=7".into()])
        .await
        .unwrap();
    finish(&app, op).await;
    let first = t.count("P18");
    // 第 1 页已加载，只请求第 2 页
    let op = app.load_range(s, srcs[0], 1, 2).await.unwrap();
    finish(&app, op).await;
    assert_eq!(t.count("P18"), first + 1);
    // 共 3 页，第 4 页以后不请求；第 3 页请求途中取消，已加载的两页还在
    let op = app.load_range(s, srcs[0], 1, 9).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while t.count("P18") < first + 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("没有请求第 3 页");
    assert!(app.cancel_operation(op).await);
    finish(&app, op).await;
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    assert_eq!(snap.sources[0].loaded_pages, [1, 2]);
    assert_eq!(snap.sources[0].state, SourceState::Loaded);
    assert!(snap.sources[0].error.is_none());
    assert_eq!(snap.total_nodes, 60);
    assert_eq!(t.count("P18"), first + 2);
    let _ = std::fs::remove_dir_all(dir);
}
