//! 13 个工具：每个都有正常与出错的情况（P7 清单第 1 项的验收标准）。

mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_app::{App, AppOptions, Filter};
use bili23_domain::{
    ContentKind, ErrorCode, EventKind, FileRole, MediaMeta, TaskId, VariantKind, VariantProfile,
};
use bili23_library::{RegFile, Registration};
use bili23_rpc::catalog;
use bili23_rpc::tools::{Call, MAX_SESSIONS, ToolError};
use common::{GONE, LIST, TWO_PARTS, World, call, len};
use serde_json::{Value, json};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

fn now() -> Call {
    let mut c = call();
    c.deadline = Instant::now() + Duration::from_millis(50);
    c
}

/// 界面在 MCP 运行期间登录、改设置：下一次调用就按新的来（P7 清单 F3）；解析之前先查明账号，否则大会员的条目会被标成不能下载。
#[tokio::test(flavor = "multi_thread")]
async fn follows_the_gui() {
    let w = World::new("");
    let gui = App::start(AppOptions {
        data_dir: Some(w.dir.path().to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(w.secrets.clone()),
        transport: Some(w.net.clone()),
        ..AppOptions::default()
    })
    .unwrap();
    w.net.logged_in.store(true, Ordering::SeqCst);
    gui.login_cookie_import("SESSDATA=s; bili_jct=j; DedeUserID=42; DedeUserID__ckMd5=m")
        .await
        .unwrap();
    let mut events = w.app.subscribe(Filter::default(), None);
    let before = w.net.count("L01");
    w.parse(LIST).await;
    assert!(
        events
            .drain()
            .iter()
            .any(|e| e.kind == EventKind::AuthStateChanged && e.payload["status"]["vip"] == true)
    );
    // 只查一次
    w.parse(LIST).await;
    assert_eq!(w.net.count("L01"), before + 1);

    gui.config_set("mcp.read_only", json!(true)).await.unwrap();
    let e = w
        .err(
            "pause_tasks",
            json!({"task_ids": [TaskId::from_u128(1).to_string()]}),
        )
        .await;
    assert_eq!(e.code, ErrorCode::PolicyBlocked);
}

#[tokio::test(flavor = "multi_thread")]
async fn parse_and_list_items() {
    let w = World::new("");
    let r = w.ok("parse_url", json!({"url": LIST})).await;
    assert_eq!((len(&r["items"]), &r["total"]), (30, &json!(30)));
    assert_eq!(r["items"][0]["title"], "稿件1");
    assert_eq!(r["items"][0]["index"], 1);
    assert_eq!(r["items"][0]["unexpanded"], true);
    assert_eq!(r["sources"][0]["has_more_pages"], true);
    assert_eq!(r["sources"][0]["total_items"], 90);
    let s = &r["session_id"];
    // 界面的标签页里没有它
    assert!(w.app.list_sessions().await.is_empty());

    // 只列出已经加载的，不发请求
    let before = w.net.count("P18");
    let page = w
        .ok(
            "get_items",
            json!({"session_id": s, "offset": 10, "limit": 5}),
        )
        .await;
    assert_eq!((len(&page["items"]), &page["next_offset"]), (5, &json!(15)));
    assert_eq!(page["items"][0]["title"], "稿件11");
    assert_eq!(w.net.count("P18"), before);

    let more = w
        .ok(
            "get_items",
            json!({"session_id": s, "load_pages": 20, "select": "all", "limit": 100}),
        )
        .await;
    assert_eq!((&more["total"], len(&more["items"])), (&json!(90), 90));
    assert_eq!(more["sources"][0]["has_more_pages"], false);
    assert!(more.get("next_offset").is_none());
    let some = w
        .ok("get_items", json!({"session_id": s, "select": "31-33 !32"}))
        .await;
    assert_eq!(some["total"], 2);

    // 多P：条目带所属分组的标题
    let r = w.ok("parse_url", json!({"url": TWO_PARTS})).await;
    assert_eq!(len(&r["items"]), 2);
    assert_eq!(r["items"][0]["group"], "中文标题 🎬");
    assert_eq!(r["items"][0]["title"], "第1话");

    for (args, code) in [
        (
            json!({"session_id": s, "select": "what"}),
            ErrorCode::ArgBadSelection,
        ),
        (json!({"session_id": s, "limit": 0}), ErrorCode::ArgInvalid),
        (
            json!({"session_id": s, "limit": 101}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "load_pages": 21}),
            ErrorCode::ArgInvalid,
        ),
        (json!({"session_id": "nope"}), ErrorCode::ArgInvalid),
        (
            json!({"session_id": format!("ses_{}", "0".repeat(32))}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "load_pages": 1, "source_id": format!("src_{}", "0".repeat(32))}),
            ErrorCode::ArgInvalid,
        ),
        (json!({}), ErrorCode::ArgInvalid),
    ] {
        assert_eq!(w.err("get_items", args.clone()).await.code, code, "{args}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn parse_errors_close_the_session() {
    let w = World::new("");
    for url in ["", "   ", "not a link", "https://example.com/"] {
        let e = w.err("parse_url", json!({"url": url})).await;
        assert!(e.code.as_str().starts_with("ARG_"), "{url}: {e:?}");
    }
    let many = [TWO_PARTS; 11].join("\n");
    assert_eq!(
        w.err("parse_url", json!({"url": many})).await.code,
        ErrorCode::ArgInvalid
    );
    // 稿件不存在
    let gone = format!(
        "https://www.bilibili.com/video/{}",
        common::bv(100 + GONE as u64 - 1)
    );
    w.err("parse_url", json!({"url": gone})).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn history_needs_a_switch() {
    let w = World::new("");
    for url in ["bili23://history", "bili23://watch_later"] {
        let e = w.err("parse_url", json!({"url": url})).await;
        assert_eq!(e.context["reason"], "link_kind_denied", "{url}: {e:?}");
    }
    let w = World::new("[mcp]\nallow_history = true\n");
    // 放行之后失败的原因是没有登录或没有录制，不再是设置
    let e = w.err("parse_url", json!({"url": "bili23://history"})).await;
    assert!(e.context.get("reason").is_none(), "{e:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn oldest_session_is_closed() {
    let w = World::new("");
    let mut open = Vec::new();
    for _ in 0..MAX_SESSIONS {
        open.push(w.parse(TWO_PARTS).await.0);
    }
    // 用过第一个，最久没用的就变成第二个
    w.ok("get_items", json!({"session_id": open[0]})).await;
    w.parse(TWO_PARTS).await;
    w.ok("get_items", json!({"session_id": open[0]})).await;
    let e = w.err("get_items", json!({"session_id": open[1]})).await;
    assert!(e.dev_message.contains("parse_url"), "{e:?}");
    // 界面自己的会话访问不到
    let gui = w
        .app
        .open_session(None, bili23_domain::ExpandPolicy::Natural)
        .await;
    w.err("get_items", json!({"session_id": gui.to_string()}))
        .await;
}

/// 到时间就返回 `in_progress`，加载在后台继续，再次调用接着等；取消请求时一并取消加载。
#[tokio::test(flavor = "multi_thread")]
async fn long_operations_do_not_block_the_call() {
    let w = World::new("");
    w.net.hang_lists.store(true, Ordering::SeqCst);
    let r = w
        .raw("parse_url", json!({"url": LIST}), &now())
        .await
        .unwrap();
    assert_eq!((&r["status"], len(&r["items"])), (&json!("in_progress"), 0));
    let s = r["session_id"].clone();
    let r = w
        .raw(
            "get_items",
            json!({"session_id": s, "load_pages": 1}),
            &now(),
        )
        .await
        .unwrap();
    assert_eq!(r["status"], "in_progress");
    let r = w
        .raw(
            "create_download",
            json!({"session_id": s, "select": "all"}),
            &now(),
        )
        .await
        .unwrap();
    assert_eq!(
        (&r["status"], len(&r["created"])),
        (&json!("in_progress"), 0)
    );

    let cancel = CancellationToken::new();
    let c = Call::new(cancel.clone(), None);
    cancel.cancel();
    let r = w.raw("get_items", json!({"session_id": s}), &c).await;
    assert!(matches!(r, Err(ToolError::Cancelled)), "{r:?}");
    // 被取消的操作不再等
    let r = w.ok("get_items", json!({"session_id": s})).await;
    assert_eq!(r["status"], "ready");
}

#[tokio::test(flavor = "multi_thread")]
async fn progress_is_reported_in_order() {
    let w = World::new("");
    let (s, _) = w.parse(LIST).await;
    let seen: Arc<Mutex<Vec<u64>>> = Arc::default();
    let sink = seen.clone();
    let c = Call::new(
        CancellationToken::new(),
        Some(Box::new(move |n, m| {
            assert!(!m.is_empty());
            sink.lock().unwrap().push(n);
        })),
    );
    w.raw("get_items", json!({"session_id": s, "load_pages": 5}), &c)
        .await
        .unwrap();
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty());
    assert!(seen.windows(2).all(|p| p[0] < p[1]), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_options() {
    let w = World::new("");
    let (s, items) = w.parse(LIST).await;
    // 没有展开的条目自动展开
    let r = w
        .ok(
            "get_stream_options",
            json!({"session_id": s, "item_ids": [items[0]], "include_subtitles": true}),
        )
        .await;
    let it = &r["items"][0];
    assert_eq!(it["video_qualities"], json!(["1080P", "720P"]), "{r}");
    assert_eq!(it["audio_qualities"], json!(["192K"]));
    assert_eq!(it["video_streams"][0]["codec"], "AVC");
    // 不给出播放地址
    assert!(!r.to_string().contains("https://a/"));

    let five: Vec<_> = items.iter().take(5).collect();
    for bad in [json!([]), json!(five), json!(["x"])] {
        let e = w
            .err(
                "get_stream_options",
                json!({"session_id": s, "item_ids": bad}),
            )
            .await;
        assert_eq!(e.code, ErrorCode::ArgInvalid);
    }
    // 稿件不存在：报原因
    let e = w
        .err(
            "get_stream_options",
            json!({"session_id": s, "item_ids": [items[GONE - 1]]}),
        )
        .await;
    assert_eq!(e.code, ErrorCode::ResNotFound, "{e:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // 一条完整的任务流程
async fn create_and_manage_downloads() {
    let w = World::new("");
    w.net.hang_streams.store(true, Ordering::SeqCst);
    let (s, items) = w.parse(TWO_PARTS).await;
    let r = w
        .ok(
            "create_download",
            json!({"session_id": s, "item_ids": [items[0]], "video_quality": "720P"}),
        )
        .await;
    assert_eq!(
        (&r["status"], len(&r["created"])),
        (&json!("created"), 1),
        "{r}"
    );
    let id = r["created"][0]["task_id"].as_str().unwrap().to_owned();
    let one = json!({"task_ids": [id]});

    let r = w.ok("pause_tasks", one.clone()).await;
    assert_eq!(r["tasks"][0]["state"], "paused", "{r}");

    // 换选项再建：旧任务原样保留，不新建（F4）
    let r = w
        .ok(
            "create_download",
            json!({"session_id": s, "select": "1", "video_quality": "1080P"}),
        )
        .await;
    assert_eq!(len(&r["created"]), 0);
    assert_eq!(r["kept_existing"][0]["task_id"], id.as_str());
    assert_eq!(r["kept_existing"][0]["state"], "paused", "{r}");
    let list = w.ok("list_tasks", json!({})).await;
    assert_eq!(
        (len(&list["tasks"]), &list["counts"]),
        (1, &json!({"paused": 1}))
    );
    // 选项相同：继续原来的任务
    let r = w
        .ok(
            "create_download",
            json!({"session_id": s, "item_ids": [items[0]], "video_quality": "720P"}),
        )
        .await;
    assert_eq!(r["continued"][0]["task_id"], id.as_str(), "{r}");
    assert_ne!(r["continued"][0]["state"], "paused", "{r}");

    w.ok("pause_tasks", one.clone()).await;
    let r = w.ok("resume_tasks", one.clone()).await;
    assert_ne!(r["tasks"][0]["state"], "paused", "{r}");
    // 没有失败的任务不能重试
    let r = w.ok("retry_tasks", one.clone()).await;
    assert_eq!(r["rejected"][0]["task_id"], id.as_str(), "{r}");
    let d = w.ok("get_task", json!({"task_id": id})).await;
    assert_eq!(d["task_id"], id.as_str());
    let r = w.ok("cancel_tasks", one.clone()).await;
    assert_eq!(r["tasks"][0]["state"], "cancelled", "{r}");
    let r = w.ok("pause_tasks", one).await;
    assert_eq!(len(&r["rejected"]), 1, "{r}");
    assert_eq!(
        r["rejected"][0]["error"]["details"]["state"], "cancelled",
        "{r}"
    );

    // 取不到流：任务失败，能看到原因，可以重试
    w.net.hang_streams.store(false, Ordering::SeqCst);
    let r = w
        .ok(
            "create_download",
            json!({"session_id": s, "item_ids": [items[1]], "streams": "none",
            "extras": {"danmaku_formats": ["xml"], "cover": false}}),
        )
        .await;
    let id = r["created"][0]["task_id"].clone();
    let done = async {
        loop {
            let t = w.ok("get_task", json!({"task_id": id})).await;
            if ["failed", "completed", "completed_with_warnings"]
                .contains(&t["state"].as_str().unwrap())
            {
                return t;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let Ok(t) = tokio::time::timeout(Duration::from_secs(20), done).await else {
        let t = w.ok("get_task", json!({"task_id": id})).await;
        panic!("任务没有结束：{t}\n{:?}", w.net.seen.lock().unwrap());
    };
    assert!(
        t.get("error").is_some() || len(&t["warnings"]) > 0,
        "弹幕接口没有录制，应当有错误或警告：{t}"
    );
    let found = w
        .ok(
            "list_tasks",
            json!({"states": [t["state"]], "text": "第2话"}),
        )
        .await;
    assert_eq!(len(&found["tasks"]), 1, "{found}");

    let bad = json!({"task_ids": []});
    for op in ["pause_tasks", "resume_tasks", "cancel_tasks", "retry_tasks"] {
        assert_eq!(w.err(op, bad.clone()).await.code, ErrorCode::ArgInvalid);
        let many: Vec<_> = (0..201).map(|i| format!("tsk_{i:032x}")).collect();
        assert_eq!(
            w.err(op, json!({"task_ids": many})).await.code,
            ErrorCode::ArgInvalid
        );
        // 不存在的任务逐个报告
        let r = w
            .ok(op, json!({"task_ids": [TaskId::from_u128(5).to_string()]}))
            .await;
        assert_eq!((len(&r["tasks"]), len(&r["rejected"])), (0, 1), "{op}: {r}");
        assert_eq!(
            r["rejected"][0]["error"]["message"], "task not found",
            "{op}: {r}"
        );
    }
    w.err(
        "get_task",
        json!({"task_id": TaskId::from_u128(5).to_string()}),
    )
    .await;
    w.err("get_task", json!({"task_id": 5})).await;
    w.err("list_tasks", json!({"limit": 1000})).await;
    w.err("list_tasks", json!({"states": ["nope"]})).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn create_download_checks_its_input() {
    let w = World::new("");
    w.net.hang_streams.store(true, Ordering::SeqCst);
    let (s, items) = w.parse(LIST).await;
    let many = vec![items[0].clone(); 201];
    for (args, code) in [
        (json!({"session_id": s}), ErrorCode::ArgInvalid),
        (
            json!({"session_id": s, "item_ids": []}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "item_ids": [items[0]], "select": "1"}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "item_ids": many}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "select": "500"}),
            ErrorCode::ArgBadSelection,
        ),
        (
            json!({"session_id": s, "item_ids": [items[0]], "video_quality": "9K"}),
            ErrorCode::ArgInvalid,
        ),
        (
            json!({"session_id": s, "item_ids": [items[0]], "on_exists": "overwrite"}),
            ErrorCode::ArgInvalid,
        ),
    ] {
        assert_eq!(
            w.err("create_download", args.clone()).await.code,
            code,
            "{args}"
        );
    }
    // 已下架的稿件不影响其他条目
    let r = w
        .ok(
            "create_download",
            json!({"session_id": s, "item_ids": items[..3]}),
        )
        .await;
    assert_eq!(len(&r["created"]), 2, "{r}");
    assert_eq!(r["failed_item_ids"], json!([items[GONE - 1]]));
    assert_eq!(r["lookup_error"]["code"], "RES_NOT_FOUND");
    // 全部都没有
    let e = w
        .err(
            "create_download",
            json!({"session_id": s, "item_ids": [items[GONE - 1]]}),
        )
        .await;
    assert_eq!(e.code, ErrorCode::ResNotFound);
}

/// 没有任何参数能决定文件保存在哪里、叫什么，也没有参数能覆盖或删除文件。
#[tokio::test(flavor = "multi_thread")]
async fn no_parameter_controls_the_save_path() {
    fn names(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(Value::Object(p)) = m.get("properties") {
                    out.extend(p.keys().cloned());
                }
                m.values().for_each(|x| names(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| names(x, out)),
            _ => {}
        }
    }
    for t in catalog::all() {
        let mut found = Vec::new();
        names(&Value::Object((*t.input).clone()), &mut found);
        for n in found {
            for word in [
                "path",
                "dir",
                "folder",
                "output",
                "file",
                "name",
                "template",
                "rule",
                "overwrite",
                "delete",
            ] {
                assert!(!n.contains(word), "{}: {n}", t.name);
            }
        }
    }
    let w = World::new("");
    let (s, items) = w.parse(TWO_PARTS).await;
    for k in ["output_dir", "path", "naming_rule", "file_name"] {
        let e = w
            .err(
                "create_download",
                json!({"session_id": s, "item_ids": [items[0]], k: "C:/x"}),
            )
            .await;
        assert_eq!(e.code, ErrorCode::ArgInvalid);
    }
    assert_eq!(len(&w.ok("list_tasks", json!({})).await["tasks"]), 0);
}

/// 风控暂停时不发请求，也不解除暂停；查询类工具照常。
#[tokio::test(flavor = "multi_thread")]
async fn risk_control_is_respected() {
    let w = World::new("");
    let (s, items) = w.parse(LIST).await;
    w.net.risk.store(true, Ordering::SeqCst);
    let r = w
        .ok("get_items", json!({"session_id": s, "load_pages": 1}))
        .await;
    assert_eq!(r["load_error"]["code"], "RISK_412", "{r}");
    assert!(w.app.risk_paused());
    w.net.risk.store(false, Ordering::SeqCst);
    let before = w.net.seen.lock().unwrap().len();
    let task = json!({"task_ids": [TaskId::from_u128(5).to_string()]});
    for (name, args) in [
        ("parse_url", json!({"url": TWO_PARTS})),
        ("get_items", json!({"session_id": s, "load_pages": 1})),
        (
            "get_stream_options",
            json!({"session_id": s, "item_ids": [items[0]]}),
        ),
        (
            "create_download",
            json!({"session_id": s, "item_ids": [items[0]]}),
        ),
        ("resume_tasks", task.clone()),
        ("retry_tasks", task),
        ("get_login_status", json!({})),
    ] {
        let e = w.err(name, args).await;
        assert_eq!(
            (e.code, &e.context["paused"]),
            (ErrorCode::Risk412, &json!(true)),
            "{name}"
        );
    }
    assert!(w.app.risk_paused());
    assert_eq!(w.net.seen.lock().unwrap().len(), before);
    assert_eq!(
        len(&w.ok("get_items", json!({"session_id": s})).await["items"]),
        30
    );
    assert_eq!(
        w.ok("list_tasks", json!({})).await["held_by_risk_control"],
        true
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn login_status() {
    let w = World::new("");
    let r = w.ok("get_login_status", json!({})).await;
    assert_eq!(r, json!({"logged_in": false, "vip": false}));
    w.err("get_login_status", json!({"x": 1})).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn library() {
    let w = World::new("");
    w.net.hang_streams.store(true, Ordering::SeqCst);
    let (s, items) = w.parse(TWO_PARTS).await;
    let session = s.parse().unwrap();
    let snap = w
        .app
        .session_snapshot(session, bili23_domain::Projection::Items, None)
        .await
        .unwrap();
    let key = snap.nodes[0]
        .item
        .as_ref()
        .unwrap()
        .source_key
        .as_ref()
        .unwrap()
        .to_string();
    let file = w.dir.path().join("dl").join("视频.mp4");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"video").unwrap();
    w.app
        .library()
        .register(Registration {
            task_id: TaskId::from_u128(1),
            source_key: key,
            content_kind: ContentKind::Ugc,
            title: "中文作品".into(),
            groups: vec![],
            meta: MediaMeta::default(),
            profile: VariantProfile::of_kind(VariantKind::Av),
            embedded: vec![],
            completed_at_ms: 1,
            download_root: w.dir.path().join("dl"),
            files: vec![RegFile {
                path: file.clone(),
                role: FileRole::Main,
                group_key: None,
            }],
        })
        .await
        .unwrap();

    let r = w.ok("search_library", json!({"text": "中文"})).await;
    assert_eq!(
        (&r["total"], &r["works"][0]["title"]),
        (&json!(1), &json!("中文作品")),
        "{r}"
    );
    assert_eq!(
        w.ok("search_library", json!({"text": "没有"})).await["total"],
        0
    );
    let id = &r["works"][0]["work_id"];
    let r = w.ok("get_library_work", json!({"work_id": id})).await;
    let path = r["items"][0]["versions"][0]["files"][0]["path"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    assert!(path.ends_with("视频.mp4"), "{path}");
    let e = w.err("get_library_work", json!({"work_id": "nope"})).await;
    assert!(
        e.code.as_str().starts_with("LIB_") || e.code == ErrorCode::ArgInvalid,
        "{e:?}"
    );
    w.err("search_library", json!({"content_kind": "x"})).await;
    w.err("search_library", json!({"limit": 0})).await;

    // 已在库中：默认跳过；要求两份都留时照常下载
    let one = |on: &str| json!({"session_id": s, "item_ids": [items[0]], "on_exists": on});
    let r = w.ok("create_download", one("skip")).await;
    assert_eq!(
        (len(&r["created"]), len(&r["already_downloaded"])),
        (0, 1),
        "{r}"
    );
    let r = w.ok("create_download", one("keep_both")).await;
    assert_eq!(
        (len(&r["created"]), len(&r["already_downloaded"])),
        (1, 0),
        "{r}"
    );
    assert!(file.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn read_only_from_option_and_settings() {
    for w in [
        World::with("", true),
        World::new("[mcp]\nread_only = true\n"),
    ] {
        assert!(w.tools.read_only().await);
        for t in catalog::all().iter().filter(|t| !t.read_only) {
            let e = w.err(t.name, json!({})).await;
            assert_eq!(e.code, ErrorCode::PolicyBlocked, "{}", t.name);
        }
        w.parse(TWO_PARTS).await;
    }
    let w = World::new("");
    assert!(!w.tools.read_only().await);
    let r = w.raw("nope", json!({}), &call()).await;
    assert!(matches!(r, Err(ToolError::UnknownTool)));
    // 不属于 MCP 的事件照常：订阅不会因为工具而断开
    let _sub = w.app.subscribe(Filter::default(), None);
}

/// 工具清单的快照：名称、说明、标注与 schema。改动它就是改动了对外的接口。
#[test]
fn catalog_snapshot() {
    let all: Vec<Value> = catalog::all()
        .iter()
        .map(|t| {
            json!({
                "name": t.name, "title": t.title, "description": t.description,
                "read_only": t.read_only, "destructive": t.destructive,
                "idempotent": t.idempotent, "open_world": t.open_world,
                "input": &*t.input, "output": &*t.output,
            })
        })
        .collect();
    assert_eq!(all.len(), 13);
    let text = serde_json::to_string_pretty(&all).unwrap();
    // 说明都是英文，不引用别处的定义（有的客户端不支持）
    assert!(text.is_ascii());
    assert!(!text.contains("$ref"));
    for t in catalog::all() {
        assert_eq!(
            (&t.input["type"], &t.output["type"]),
            (&json!("object"), &json!("object"))
        );
    }
    insta::assert_snapshot!(text);
}
