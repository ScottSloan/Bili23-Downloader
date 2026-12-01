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
