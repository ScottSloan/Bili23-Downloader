//! 配置与系统用例（P4 清单第 3 项）：`config.*`、`system.version / check_update / doctor`。不联网：检查更新用模拟的传输层。

use std::sync::{Arc, Mutex};

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_app::{App, AppOptions, MemorySecrets};
use bili23_domain::{CheckStatus, ErrorCode};
use serde_json::{Value, json};

/// 记录请求、按顺序返回给定响应的传输层。
struct Canned {
    seen: Mutex<Vec<WireRequest>>,
    reply: Mutex<Vec<Result<WireResponse, TransportError>>>,
}

impl Transport for Canned {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        self.seen.lock().unwrap().push(req.clone());
        let r = self.reply.lock().unwrap().remove(0);
        Box::pin(async move { r })
    }
}

fn canned(replies: Vec<Value>) -> Arc<Canned> {
    Arc::new(Canned {
        seen: Mutex::new(Vec::new()),
        reply: Mutex::new(
            replies
                .into_iter()
                .map(|v| Ok(WireResponse::ok(Payload::Json(v))))
                .collect(),
        ),
    })
}

fn app(dir: &std::path::Path, update: Option<Arc<dyn Transport>>) -> App {
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemorySecrets::default())),
        update_transport: update,
        ..AppOptions::default()
    })
    .unwrap()
}

#[tokio::test]
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // 一个用例走完 get / set / reset / export
async fn config_get_set_reset_export() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    assert_eq!(
        a.config_get(Some("download.max_concurrent_tasks"))
            .await
            .unwrap(),
        json!(1)
    );
    assert_eq!(
        a.config_get(Some("download.default_dir")).await.unwrap(),
        Value::Null
    );
    assert_eq!(
        a.config_get(Some("nope.x")).await.unwrap_err().code,
        ErrorCode::ArgInvalid
    );

    let c = a
        .config_set("download.max_concurrent_tasks", json!(4))
        .await
        .unwrap();
    assert_eq!(c.value, json!(4));
    assert!(!c.restart_required);
    // 超出范围、类型不对、不允许的查重动作：CFG_INVALID，文件不变
    let before = std::fs::read_to_string(a.config_path()).unwrap();
    for (k, v) in [
        ("download.max_concurrent_tasks", json!(99)),
        ("download.max_concurrent_tasks", json!("x")),
        ("library.dedup.other_variant", json!("overwrite")),
    ] {
        let e = a.config_set(k, v).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::CfgInvalid, "{k}");
    }
    assert_eq!(
        a.config_set("schema_version", json!(2))
            .await
            .unwrap_err()
            .code,
        ErrorCode::ArgInvalid
    );
    assert_eq!(std::fs::read_to_string(a.config_path()).unwrap(), before);

    // 数组类的键接受逗号分隔的写法；空字符串清空；不允许的取值仍然报错
    let c = a
        .config_set("extras.danmaku_formats", json!("ass, xml"))
        .await
        .unwrap();
    assert_eq!(c.value, json!(["ass", "xml"]));
    assert_eq!(
        a.config_set("extras.danmaku_formats", json!("ass,bad"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::CfgInvalid
    );
    let c = a
        .config_set("extras.danmaku_formats", json!(""))
        .await
        .unwrap();
    assert_eq!(c.value, json!([]));
    // 还没有设置过的可选数组键同样按逗号拆分（P5-26）
    let c = a
        .config_set(
            "download.cdn_mirrors",
            json!("a.example.com, b.example.com"),
        )
        .await
        .unwrap();
    assert_eq!(c.value, json!(["a.example.com", "b.example.com"]));
    a.config_set("download.cdn_mirrors", Value::Null)
        .await
        .unwrap();

    // 代理改了要重启；清除可选键用 null
    let c = a
        .config_set("network.proxy.mode", json!("disabled"))
        .await
        .unwrap();
    assert!(c.restart_required);
    a.config_set("download.default_dir", json!("D:/x"))
        .await
        .unwrap();
    a.config_set("download.default_dir", Value::Null)
        .await
        .unwrap();
    assert_eq!(
        a.config_get(Some("download.default_dir")).await.unwrap(),
        Value::Null
    );
    a.config_set("library.dedup.same_variant", json!("skip"))
        .await
        .unwrap();

    // 重置一个键、整份重置（限定词保留）
    a.config_reset(Some("download.max_concurrent_tasks"))
        .await
        .unwrap();
    assert_eq!(
        a.config_get(Some("download.max_concurrent_tasks"))
            .await
            .unwrap(),
        json!(1)
    );
    let q = a.config_get(Some("naming.qualifiers")).await.unwrap();
    a.config_reset(None).await.unwrap();
    assert_eq!(a.config_get(Some("naming.qualifiers")).await.unwrap(), q);
    assert_eq!(
        a.config_get(Some("library.dedup.same_variant"))
            .await
            .unwrap(),
        json!("ask")
    );

    // 导出不含凭据
    // 手动代理要先有地址（Config::validate）
    assert_eq!(
        a.config_set("network.proxy.mode", json!("manual"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::CfgInvalid
    );
    // 地址中不能带用户名密码
    assert_eq!(
        a.config_set("network.proxy.url", json!("http://u:p@127.0.0.1:1"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::CfgInvalid
    );
    a.config_set("network.proxy.url", json!("http://127.0.0.1:1"))
        .await
        .unwrap();
    a.config_set("network.proxy.mode", json!("manual"))
        .await
        .unwrap();
    a.config_set("network.proxy.username", json!("u"))
        .await
        .unwrap();
    let t = a.config_export().await;
    assert!(t.contains("http://127.0.0.1:1"), "{t}");
    assert!(!t.contains("username"), "{t}");
    assert!(a.config_schema().await["properties"]["library"].is_object());

    // 新进程读到的是写回的值
    a.config_set("download.max_concurrent_tasks", json!(3))
        .await
        .unwrap();
    drop(a);
    let b = app(tmp.path(), None);
    assert_eq!(
        b.config_get(Some("download.max_concurrent_tasks"))
            .await
            .unwrap(),
        json!(3)
    );
}

/// 本次运行的临时代理（CLI `--proxy`）不会经 `config.set / reset / export` 写进配置文件（P5-28）。
#[tokio::test]
async fn proxy_override_stays_out_of_config_file() {
    let tmp = tempfile::tempdir().unwrap();
    let start = |proxy: Option<&str>| {
        App::start(AppOptions {
            data_dir: Some(tmp.path().to_path_buf()),
            locale: "zh-CN".into(),
            secrets: Some(Arc::new(MemorySecrets::default())),
            proxy_override: proxy.map(ToOwned::to_owned),
            ..AppOptions::default()
        })
        .unwrap()
    };
    let a = start(Some("http://127.0.0.1:7890"));
    // 读到的是配置文件中的值
    assert_eq!(
        a.config_get(Some("network.proxy.mode")).await.unwrap(),
        json!("system")
    );
    a.config_set("download.max_concurrent_tasks", json!(2))
        .await
        .unwrap();
    a.config_reset(Some("download.speed_limit_mib_s"))
        .await
        .unwrap();
    assert!(!a.config_export().await.contains("7890"));
    // 改代理本身：写进文件的是这次设置的值，临时代理仍只在内存中
    a.config_set("network.proxy.mode", json!("disabled"))
        .await
        .unwrap();
    drop(a);
    let text = std::fs::read_to_string(tmp.path().join("config").join("config.toml")).unwrap();
    assert!(!text.contains("7890"), "{text}");
    let b = start(None);
    assert_eq!(
        b.config_get(Some("network.proxy.mode")).await.unwrap(),
        json!("disabled")
    );
    assert_eq!(
        b.config_get(Some("download.max_concurrent_tasks"))
            .await
            .unwrap(),
        json!(2)
    );
}

#[tokio::test]
async fn check_update_and_skipped_version() {
    let tmp = tempfile::tempdir().unwrap();
    let reply = json!({
        "should_update": true, "required": false,
        "latest_version": {"version": "3.9.0", "content": "说明", "download_url": "https://example.com/", "is_preview": true}
    });
    let t = canned(vec![reply.clone(), reply.clone(), reply]);
    let a = app(tmp.path(), Some(t.clone()));
    let u = a.system_check_update(false).await.unwrap();
    assert!(u.should_update && u.prerelease && !u.skipped);
    assert_eq!(u.current_version, env!("CARGO_PKG_VERSION"));
    let req = t.seen.lock().unwrap()[0].clone();
    assert!(
        req.url
            .ends_with("/public/scottsloan-bili23-downloader/versions/check-update")
    );
    // 请求不带 B 站 Cookie，只带版本、预发布开关与语言
    assert!(req.header("Cookie").is_none());
    let body = format!("{:?}", req.body);
    assert!(
        body.contains("zh-CN") && body.contains("include_preview"),
        "{body}"
    );

    a.config_set("update.skipped_version", json!("3.9.0"))
        .await
        .unwrap();
    assert!(a.system_check_update(false).await.unwrap().skipped);
    // 手动检查忽略跳过的版本
    assert!(!a.system_check_update(true).await.unwrap().skipped);
}

#[tokio::test]
async fn doctor_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    let r = a.system_doctor(true).await;
    let ids: Vec<&str> = r.checks.iter().map(|c| c.id.as_str()).collect();
    for id in [
        "ffmpeg",
        "ffmpeg_components",
        "ffprobe",
        "dir_config",
        "dir_data",
        "dir_cache",
        "dir_logs",
        "secret_store",
        "engine_lock",
        "proxy",
        "network",
        "update",
    ] {
        assert!(ids.contains(&id), "{id}: {ids:?}");
    }
    let get = |id: &str| r.checks.iter().find(|c| c.id == id).unwrap();
    assert_eq!(get("dir_data").status, CheckStatus::Ok);
    assert_eq!(get("secret_store").status, CheckStatus::Ok);
    assert_eq!(get("network").status, CheckStatus::Skipped);
    assert_eq!(get("engine_lock").detail["held"], false);
    a.acquire_engine().unwrap();
    let r = a.system_doctor(true).await;
    let lock = r.checks.iter().find(|c| c.id == "engine_lock").unwrap();
    assert_eq!(lock.detail["this_process"], true);
    assert_eq!(r.version.version, env!("CARGO_PKG_VERSION"));
    // 版本信息与路径
    assert!(!a.system_version().os.is_empty());
    assert_eq!(a.paths().mode, "override");
}

/// 通知收件箱：环境检查发现问题时放入，修好设置后撤回；用户关闭；CLI 不启用环境检查时改设置不会产生通知。
#[tokio::test]
async fn notices_from_environment_check() {
    use bili23_domain::{EventKind, NoticeSeverity};
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    let bad = tmp.path().join("no-ffmpeg-here");
    std::fs::create_dir_all(&bad).unwrap();
    a.config_set("postprocess.ffmpeg_dir", json!(bad.to_string_lossy()))
        .await
        .unwrap();
    a.config_set("postprocess.ffmpeg_source", json!("custom"))
        .await
        .unwrap();
    assert!(a.notices_pending().is_empty(), "没有启用检查");
    if a.ffmpeg().is_ok() {
        eprintln!("跳过：环境变量指定了 FFmpeg");
        return;
    }

    let mut sub = a.subscribe(bili23_app::Filter::default(), None);
    a.check_environment().await;
    let n = a.notices_pending();
    assert_eq!(n.len(), 1, "{n:?}");
    assert_eq!(n[0].code, ErrorCode::MediaFfmpegMissing);
    assert_eq!((n[0].severity, n[0].count), (NoticeSeverity::Error, 1));
    // 再查一次，问题没有变：不重复通知，次数不变
    a.check_environment().await;
    let again = a.notices_pending();
    assert_eq!(again, n);
    let events = sub.drain();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::Notice);
    assert_eq!(events[0].payload, serde_json::to_value(&n[0]).unwrap());

    a.notices_dismiss(&[n[0].notice_id]);
    assert!(a.notices_pending().is_empty());
    let events = sub.drain();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::NoticeDismissed);
    assert_eq!(events[0].payload, json!({"notice_ids": [n[0].notice_id]}));

    // 关闭之后，改别的设置不会让它再出现
    a.config_set("download.default_dir", json!(tmp.path().to_string_lossy()))
        .await
        .unwrap();
    assert!(a.notices_pending().is_empty());

    // 保存位置不可用（上级是普通文件），改回来后撤回
    let file = tmp.path().join("file");
    std::fs::write(&file, "x").unwrap();
    a.config_set(
        "download.default_dir",
        json!(file.join("out").to_string_lossy()),
    )
    .await
    .unwrap();
    let n = a.notices_pending();
    assert_eq!(n.len(), 1, "{n:?}");
    assert_eq!(n[0].context.get("field"), Some(&json!("output_dir")));
    a.config_set("download.default_dir", json!(tmp.path().to_string_lossy()))
        .await
        .unwrap();
    assert!(a.notices_pending().is_empty());
}

/// `config.import`（P5-23）：替换配置并备份原来的；出错时配置不变；不带走凭据，也不留下悬空的命名规则绑定。
#[tokio::test]
async fn config_import_replaces_and_validates() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    a.config_set("network.proxy.username", json!("u"))
        .await
        .unwrap();
    a.config_set("download.max_concurrent_tasks", json!(4))
        .await
        .unwrap();
    let exported = a.config_export().await;
    a.config_reset(None).await.unwrap();
    a.config_set("network.proxy.username", json!("u"))
        .await
        .unwrap();
    a.config_set("download.connections_per_task", json!(2))
        .await
        .unwrap();

    let before = std::fs::read_to_string(a.config_path()).unwrap();
    for (text, code) in [
        ("not toml", ErrorCode::CfgInvalid),
        (
            "[download]\nmax_concurrent_tasks = 99",
            ErrorCode::CfgInvalid,
        ),
        ("schema_version = 9999", ErrorCode::CfgVersionTooNew),
    ] {
        let e = a.config_import(text).await.unwrap_err();
        assert_eq!(e.code, code, "{text}");
        assert!(!e.context.contains_key("path"), "{e:?}");
    }
    assert_eq!(std::fs::read_to_string(a.config_path()).unwrap(), before);

    let r = a.config_import(&exported).await.unwrap();
    assert!(r.restart_required, "单任务连接数要重启才生效");
    assert!(r.unknown_keys.is_empty() && r.dropped_bindings.is_empty());
    assert_eq!(std::fs::read_to_string(r.backup.unwrap()).unwrap(), before);
    assert_eq!(
        a.config_get(Some("download.max_concurrent_tasks"))
            .await
            .unwrap(),
        json!(4)
    );
    // 导出的文本里没有的代理用户名沿用现有的
    assert_eq!(
        a.config_get(Some("network.proxy.username")).await.unwrap(),
        json!("u")
    );

    let q = a.config_get(Some("naming.qualifiers")).await.unwrap();
    let r = a
        .config_import("future_key = 1\n[naming.bindings]\nvideo = \"nope\"\n")
        .await
        .unwrap();
    assert_eq!(r.unknown_keys, ["future_key"]);
    assert_eq!(r.dropped_bindings, ["video"]);
    assert_eq!(
        a.config_get(Some("naming.bindings")).await.unwrap(),
        json!({})
    );
    assert_eq!(a.config_get(Some("naming.qualifiers")).await.unwrap(), q);
}

/// 代理密码只进凭据库（G21）：能存、能清除，不出现在配置文件与导出里。
#[tokio::test]
async fn proxy_password_only_in_secret_store() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    assert!(!a.proxy_password_saved().await.unwrap());
    a.set_proxy_password(Some("test-pw-1".into()))
        .await
        .unwrap();
    assert!(a.proxy_password_saved().await.unwrap());
    a.config_set("network.proxy.username", json!("u"))
        .await
        .unwrap();
    let file = std::fs::read_to_string(a.config_path()).unwrap();
    assert!(!file.contains("test-pw-1") && !a.config_export().await.contains("test-pw-1"));
    a.set_proxy_password(None).await.unwrap();
    assert!(!a.proxy_password_saved().await.unwrap());
}

/// 账号侧列表只查登录账号自己的数据：没有登录时直接报错，不发请求。
#[tokio::test]
async fn account_lists_require_login() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path(), None);
    assert_eq!(
        a.account_folders().await.unwrap_err().code,
        ErrorCode::AuthRequired
    );
    assert_eq!(
        a.account_follows(bili23_domain::FollowKind::Bangumi, 1)
            .await
            .unwrap_err()
            .code,
        ErrorCode::AuthRequired
    );
}
