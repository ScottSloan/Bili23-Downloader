//! 命名变量的取值（草案 02 §4）：用真实录制回放解析，检查条目的变量表与命名上下文的分派。

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bili23_api::replay::ReplayTransport;
use bili23_app::naming_ops::add_create_vars;
use bili23_app::{App, AppOptions};
use bili23_domain::{ExpandPolicy, NamingContext, NodeView, Projection};
use bili23_naming::Value;
use bili23_platform::secret::MemoryStore;

async fn parsed(url: &str) -> (App, bili23_domain::SessionId, Vec<NodeView>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(ReplayTransport::open(&root).unwrap());
    let dir = tempfile::tempdir().unwrap().keep();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(t),
        ..AppOptions::default()
    })
    .unwrap();
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app.add_sources(s, vec![url.into()]).await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .unwrap();
    let snap = app
        .session_snapshot(s, Projection::Tree, None)
        .await
        .unwrap();
    let items = snap
        .nodes
        .into_iter()
        .filter(|n| n.item.is_some())
        .collect();
    (app, s, items)
}

fn text(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::Text(s)) => Some(s),
        _ => None,
    }
}

fn int(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Int(i)) => Some(*i),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bangumi_variables() {
    bili23_testkit::require_fixtures!("api/anon");
    let (app, s, items) = parsed("https://www.bilibili.com/bangumi/play/ss28324").await;
    let first = &items[0];
    let input = app.naming_input(s, first.node_id).unwrap();
    assert_eq!(input.context, NamingContext::Bangumi);
    let v = &input.vars;
    let it = &first.item.as_ref().unwrap().item;
    assert_eq!(text(v.get("leaf_title")), Some(it.title.as_str()));
    // R1 E21：番剧的 episode_title 就是条目标题；默认规则 `{season_title}/{episode_title}` 两层都有值
    assert_eq!(text(v.get("episode_title")), Some(it.title.as_str()));
    assert!(text(v.get("season_title")).is_some_and(|t| !t.is_empty()));
    assert_eq!(text(v.get("content_kind")), Some("pgc"));
    assert!(int(v.get("ep_id")).is_some());
    assert!(int(v.get("season_id")).is_some(), "{v:?}");
    assert!(int(v.get("season_number")).is_some());
    assert!(text(v.get("source_title")).is_some());
    assert!(matches!(v.get("pub_time"), Some(Value::Time(_)) | None));
    // 番剧不是分P：没有 p
    assert!(!v.contains_key("p"));
    assert!(input.meta.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn collection_and_part_variables() {
    bili23_testkit::require_fixtures!("api/anon");
    let (app, s, items) = parsed("https://www.bilibili.com/video/BV1NhWk6xEgR").await;
    // BV1NhWk6xEgR 是合集中的一个 3P 稿件
    let part = items
        .iter()
        .find(|n| n.item.as_ref().unwrap().item.bvid == "BV1NhWk6xEgR")
        .unwrap();
    let input = app.naming_input(s, part.node_id).unwrap();
    assert_eq!(input.context, NamingContext::Collection);
    let v = &input.vars;
    assert!(text(v.get("collection_title")).is_some(), "{v:?}");
    assert!(int(v.get("index_in_group")).is_some());
    assert!(int(v.get("order")).is_some());
    assert!(int(v.get("cid")).is_some());
    assert_eq!(text(v.get("bvid")), Some("BV1NhWk6xEgR"));
    assert!(int(v.get("p")).is_some(), "分P稿件有 p：{v:?}");
    // 不存在的节点
    assert!(
        app.naming_input(s, bili23_domain::NodeId::from_u128(1))
            .is_err()
    );
    let mut vars = v.clone();
    add_create_vars(&mut vars, 1_800_000_000, 3);
    assert_eq!(int(vars.get("create_ts")), Some(1_800_000_000));
    assert_eq!(int(vars.get("batch_index")), Some(3));
    assert!(matches!(vars.get("create_time"), Some(Value::Time(_))));
}
