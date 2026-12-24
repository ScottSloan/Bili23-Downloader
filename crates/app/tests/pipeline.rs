//! 任务流水线端到端（P3 清单第 11 项）：真实录制回放解析 → `task.create` → 取流（录制的取流响应，地址改写到假 CDN）
//! → 下载 → 随包 / 系统 FFmpeg 合并 → 成品。不访问外网。
//!
//! 需要 FFmpeg：环境变量 `BILI23_FFMPEG_DIR`（发布前的 `cargo xtask pre-release` 用随包 FFmpeg）或系统 PATH。
//! 都没有时跳过；设置了 `BILI23_REQUIRE_FFMPEG=1` 时改为失败。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_api::replay::ReplayTransport;
use bili23_app::pipeline::CreateOptions;
use bili23_app::tasks::ConflictDecision;
use bili23_app::{App, AppOptions, Filter};
use bili23_domain::{EventKind, ExpandPolicy, ItemStatus, Projection, TaskState};
use bili23_platform::secret::MemoryStore;
use bili23_store::sqlite::rusqlite;
use bili23_testkit::fake_cdn::FakeCdn;
use serde_json::Value;

fn inputs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/ffmpeg-inputs")
}

/// 回放解析请求；取流请求一律返回一份录制的 DASH 响应，其中的地址改写到假 CDN。
struct Rewriting {
    replay: ReplayTransport,
    playurl: Value,
}

impl Transport for Rewriting {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(async move {
            if req.url.contains("/x/player/wbi/playurl") {
                return Ok(WireResponse::ok(Payload::Json(self.playurl.clone())));
            }
            if req.url.contains("/pgc/player/web/playurl") {
                let mut v = self.playurl.clone();
                v["result"] = v["data"].take();
                return Ok(WireResponse::ok(Payload::Json(v)));
            }
            // 番剧的海报
            if req.url.contains("/bfs/bangumi/") {
                return Ok(WireResponse::ok(Payload::Bytes(b"poster".to_vec())));
            }
            // 没有录制的请求（附加内容的接口、封面图片）按接口的"资源不存在"作答，附加内容据此降级
            match self.replay.execute(req).await {
                Ok(r) => Ok(r),
                Err(_) => Ok(WireResponse::ok(Payload::Json(
                    serde_json::json!({"code": -404, "message": "啥都木有"}),
                ))),
            }
        })
    }
}

fn rewrite(v: &mut Value, cdn: &FakeCdn, object: &str) {
    if let Some(o) = v.as_object_mut() {
        for k in ["baseUrl", "base_url"] {
            if o.contains_key(k) {
                o.insert(k.into(), Value::String(cdn.url("a", object)));
            }
        }
        for k in ["backupUrl", "backup_url"] {
            if o.contains_key(k) {
                o.insert(k.into(), serde_json::json!([cdn.url("b", object)]));
            }
        }
    }
}

fn recorded_playurl(cdn: &FakeCdn) -> Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/api/anon/api.bilibili.com__x__player__wbi__playurl");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let rec: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let mut v = rec["response"]["value"].clone();
    let dash = &mut v["data"]["dash"];
    for s in dash["video"].as_array_mut().unwrap() {
        rewrite(s, cdn, "v.m4s");
    }
    for s in dash["audio"].as_array_mut().into_iter().flatten() {
        rewrite(s, cdn, "a.m4s");
    }
    for key in ["dolby", "flac"] {
        if let Some(list) = dash[key]["audio"].as_array_mut() {
            for s in list {
                rewrite(s, cdn, "a.m4s");
            }
        }
    }
    v
}

fn ffmpeg_available() -> bool {
    let found = std::env::var_os("BILI23_FFMPEG_DIR").is_some()
        || std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok();
    assert!(
        found || std::env::var_os("BILI23_REQUIRE_FFMPEG").is_none(),
        "BILI23_REQUIRE_FFMPEG=1 但找不到 FFmpeg"
    );
    found
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 一条完整的端到端流程，按顺序写更好读
async fn parse_create_download_merge() {
    bili23_testkit::require_fixtures!("api/anon");
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let cdn = FakeCdn::start(&["a", "b"]).await;
    cdn.put(
        "v.m4s",
        std::fs::read(inputs().join("v_avc.m4s")).unwrap(),
        None,
    );
    cdn.put(
        "a.m4s",
        std::fs::read(inputs().join("a_aac.m4s")).unwrap(),
        None,
    );
    let replay_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(Rewriting {
        replay: ReplayTransport::open(&replay_root).unwrap(),
        playurl: recorded_playurl(&cdn),
    });
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n\
         [download]\ncdn_mirrors = []\n",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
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
            vec!["https://www.bilibili.com/video/BV1GJ411x7h7".into()],
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .unwrap();
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let node = snap
        .nodes
        .iter()
        .find(|n| n.item.is_some())
        .unwrap()
        .node_id;

    let mut sub = app.subscribe(
        Filter {
            kinds: vec![EventKind::TaskQueueDrained],
            ..Filter::default()
        },
        None,
    );
    let out = dir.join("downloads");
    // 自定义命名规则：绑定后按它命名，预览与实际落盘的路径一致（P5-04）
    let template = app.naming_parse_text("自定义/{bvid}").await.unwrap();
    let rule = app
        .naming_rule_save(bili23_app::naming_rules::RuleDraft {
            id: None,
            name: "按 BV 号".into(),
            template,
            options: bili23_naming::RuleOptions::default(),
        })
        .await
        .unwrap();
    app.naming_bind(bili23_domain::NamingContext::Normal, Some(&rule.rule.id))
        .await
        .unwrap();
    let previewed = app.naming_preview_nodes(s, &[node], None).await.unwrap();
    assert_eq!(previewed[0].segments, ["自定义", "BV1GJ411x7h7"]);
    assert_eq!(previewed[0].rule_id, rule.rule.id);
    let single = app
        .naming_preview_nodes(s, &[node], Some("builtin.single_video"))
        .await
        .unwrap();
    assert_eq!(single[0].segments.len(), 1);
    let ids = app
        .task_create(
            s,
            vec![node],
            CreateOptions {
                output_dir: Some(out.clone()),
                ..CreateOptions::default()
            },
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(60), sub.recv())
        .await
        .unwrap()
        .unwrap();
    let task = app.task_get(ids.tasks[0]).await.unwrap().unwrap();
    assert_eq!(task.state, TaskState::Completed, "{task:?}");

    // 成品：最终路径下的 mp4，临时目录已清理
    let files: Vec<PathBuf> = walk(&out);
    let mp4: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "mp4"))
        .collect();
    assert_eq!(mp4.len(), 1, "{files:?}");
    assert_eq!(*mp4[0], out.join("自定义").join("BV1GJ411x7h7.mp4"));
    assert!(
        !files
            .iter()
            .any(|p| p.to_string_lossy().contains(".bili23-tmp")),
        "{files:?}"
    );
    let ffprobe = app
        .ffmpeg()
        .unwrap()
        .with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    if ffprobe.exists() || std::env::var_os("BILI23_FFMPEG_DIR").is_none() {
        let probe = bili23_media::probe::probe_file(
            if ffprobe.exists() {
                &ffprobe
            } else {
                Path::new("ffprobe")
            },
            mp4[0],
        )
        .await
        .unwrap();
        let kinds: Vec<&str> = probe["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["codec_type"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["video", "audio"]);
    }

    // 媒体库：已登记为完整的变体（草案 03 §7 幂等登记）
    let key = task.source_key.clone();
    let looked = app.library_lookup(vec![key.clone()]).await.unwrap();
    assert_eq!(looked[0].status, Some(ItemStatus::Complete), "{looked:?}");
    assert_eq!(looked[0].variants.len(), 1);
    // 选择表达式 `not-in-library` 去掉已经完整的条目（草案 03 §6.3）
    let sel = app.resolve_selection(s, "not-in-library").await.unwrap();
    assert!(
        sel.node_ids.is_empty() && !sel.library_unavailable,
        "{sel:?}"
    );
    let sel = app
        .resolve_selection(s, "all !not-in-library")
        .await
        .unwrap();
    assert_eq!(sel.node_ids, vec![node]);

    // 再次下载同一个条目：相同变体已存在 → 询问（草案 03 §6.2 默认策略）
    let mut changed = app.subscribe(
        Filter {
            kinds: vec![EventKind::TaskStateChanged],
            ..Filter::default()
        },
        None,
    );
    let create_again = |app: App| async move {
        app.task_create(
            s,
            vec![node],
            CreateOptions {
                output_dir: Some(dir.join("downloads")),
                ..CreateOptions::default()
            },
        )
        .await
        .unwrap()
        .tasks[0]
    };
    let second = create_again(app.clone()).await;
    let asked = wait_state(&mut changed, second, TaskState::AwaitingDecision).await;
    let item = asked.payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == second.to_string() && t["to"] == "awaiting_decision")
        .cloned()
        .unwrap();
    assert_eq!(item["detail"]["case"], "same_variant_present", "{item}");
    // 回答"跳过"
    app.task_resolve_conflicts(vec![ConflictDecision {
        id: second,
        choice: bili23_domain::DedupAction::Skip,
    }])
    .await
    .unwrap();
    wait_state(&mut changed, second, TaskState::Skipped).await;

    // 第三次：回答"仍然下载" → 另存为 `stem (1).mp4`，不覆盖原来的文件（D4）
    let third = create_again(app.clone()).await;
    wait_state(&mut changed, third, TaskState::AwaitingDecision).await;
    app.task_resolve_conflicts(vec![ConflictDecision {
        id: third,
        choice: bili23_domain::DedupAction::DownloadAnyway,
    }])
    .await
    .unwrap();
    wait_state(&mut changed, third, TaskState::Completed).await;
    let names: Vec<String> = walk(&out)
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "mp4"))
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|n| n.ends_with(" (1).mp4")), "{names:?}");
    let looked = app.library_lookup(vec![key]).await.unwrap();
    assert_eq!(looked[0].status, Some(ItemStatus::Complete));
    app.shutdown(Duration::from_secs(2)).await;
}

/// 等到某个任务进入某个状态，返回那条 `task.state_changed` 事件。
async fn wait_state(
    sub: &mut bili23_app::Subscription,
    id: bili23_domain::TaskId,
    want: TaskState,
) -> bili23_app::Event {
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            let e = sub.recv().await.unwrap();
            let hit = e.payload["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["id"] == id.to_string() && t["to"] == want.as_str());
            if hit {
                return e;
            }
        }
    })
    .await
    .unwrap()
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.push(p.clone());
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// 附加内容（P3 清单第 8 项）：弹幕 XML / ASS、NFO、JSON 元数据另存在主文件旁边；主文件写入 SourceKey 标签（W8-1）；
/// 附加文件一并登记到媒体库。没有录制的附加内容接口降级为警告，主产物照常交付（#488）。
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)]
async fn extras_tags_and_registration() {
    bili23_testkit::require_fixtures!("api/anon");
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let cdn = FakeCdn::start(&["a", "b"]).await;
    cdn.put(
        "v.m4s",
        std::fs::read(inputs().join("v_avc.m4s")).unwrap(),
        None,
    );
    cdn.put(
        "a.m4s",
        std::fs::read(inputs().join("a_aac.m4s")).unwrap(),
        None,
    );
    let replay_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let t = Arc::new(Rewriting {
        replay: ReplayTransport::open(&replay_root).unwrap(),
        playurl: recorded_playurl(&cdn),
    });
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1
[parse]
page_interval_ms = 0
batch_interval_ms = 0
         [download]
cdn_mirrors = []
         [extras]
danmaku_formats = [\"xml\", \"ass\"]
nfo = true
json_metadata = true
cover = true
",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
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
            vec!["https://www.bilibili.com/video/BV1GJ411x7h7".into()],
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .unwrap();
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let node = snap
        .nodes
        .iter()
        .find(|n| n.item.is_some())
        .unwrap()
        .node_id;
    let mut changed = app.subscribe(
        Filter {
            kinds: vec![EventKind::TaskStateChanged],
            ..Filter::default()
        },
        None,
    );
    let out = dir.join("downloads");
    let id = app
        .task_create(
            s,
            vec![node],
            CreateOptions {
                output_dir: Some(out.clone()),
                ..CreateOptions::default()
            },
        )
        .await
        .unwrap()
        .tasks[0];
    // 封面图片没有录制 → 降级为警告：任务"完成（有警告）"
    let done = wait_state(&mut changed, id, TaskState::CompletedWithWarnings).await;
    let warn = done.payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id.to_string() && t["to"] == "completed_with_warnings")
        .cloned()
        .unwrap();
    assert!(
        !warn["detail"]["warnings"].as_array().unwrap().is_empty(),
        "{warn}"
    );

    let names: Vec<String> = walk(&out)
        .iter()
        .filter(|p| p.is_file())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let stem = "【官方 MV】Never Gonna Give You Up - Rick Astley";
    for want in [
        format!("{stem}.mp4"),
        format!("{stem}.弹幕.xml"),
        format!("{stem}.弹幕.ass"),
        format!("{stem}.nfo"),
        format!("{stem}.info.json"),
    ] {
        assert!(names.contains(&want), "缺少 {want}：{names:?}");
    }
    let task = app.task_get(id).await.unwrap().unwrap();
    let nfo = std::fs::read_to_string(out.join(format!("{stem}.nfo"))).unwrap();
    assert!(
        nfo.contains(&format!(
            "<uniqueid type=\"bili23\" default=\"false\">{}</uniqueid>",
            task.source_key
        )),
        "{nfo}"
    );
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(out.join(format!("{stem}.info.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(info["source_key"], task.source_key.as_str());
    let xml = std::fs::read_to_string(out.join(format!("{stem}.弹幕.xml"))).unwrap();
    assert!(xml.contains("<chatid>"), "{}", &xml[..xml.len().min(200)]);

    // 主文件带 SourceKey 标签（W8-1）
    let ffprobe = app
        .ffmpeg()
        .unwrap()
        .with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        PathBuf::from("ffprobe")
    };
    let raw = std::process::Command::new(&ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_format"])
        .arg(out.join(format!("{stem}.mp4")))
        .output()
        .unwrap();
    let fmt: Value = serde_json::from_slice(&raw.stdout).unwrap();
    let tags = fmt["format"]["tags"].as_object().unwrap();
    let tagged = tags
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("bili23_source_key") && v == task.source_key.as_str());
    assert!(tagged, "{tags:?}");

    // 媒体库：主文件与附加文件都登记了（已嵌入的内容不算独立文件）
    let detail = app.library_item(&task.source_key).await.unwrap();
    let files = &detail.variants[0].files;
    assert!(files.len() >= 5, "{files:?}");
    // 元数据快照随登记写入
    let m = detail.meta.clone();
    assert!(
        !m.cover.is_empty() && !m.uploader.is_empty() && m.uploader_uid > 0 && m.pubtime > 0,
        "{m:?}"
    );
    // v1 时登记的条目没有快照：从任务记录补录，结果相同；补过之后不再重复
    assert_eq!(app.library_backfill().await.unwrap(), 0);
    rusqlite::Connection::open(Path::new(&app.paths().data).join("library.db"))
        .unwrap()
        .execute_batch("DELETE FROM item_meta; UPDATE items SET cover = '', uploader = '';")
        .unwrap();
    assert_eq!(app.library_backfill().await.unwrap(), 1);
    assert_eq!(app.library_item(&task.source_key).await.unwrap().meta, m);
    let page = app
        .library_works(bili23_domain::LibraryWorksQuery::default())
        .await
        .unwrap();
    assert_eq!(page.works[0].cover, m.cover);

    // 只剩视频、没有附加文件的产物也能收编：按文件里记的来源键识别，画质按内容推断；能读出媒体信息
    let lone = dir.join("lone");
    std::fs::create_dir_all(&lone).unwrap();
    std::fs::copy(out.join(format!("{stem}.mp4")), lone.join("改过名.mp4")).unwrap();
    let op = app.library_adopt(lone).await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .unwrap();
    let detail = app.library_item(&task.source_key).await.unwrap();
    let adopted = detail
        .variants
        .iter()
        .find(|v| v.task_id.is_none())
        .unwrap();
    assert!(
        adopted.profile.inferred && adopted.profile.video_quality.is_some(),
        "{adopted:?}"
    );
    let info = app
        .library_media_info(vec![adopted.files[0].file_id])
        .await
        .unwrap()
        .remove(0)
        .info
        .unwrap();
    assert!(!info.damaged && info.duration_ms > 0 && info.audio.len() == 1);
    assert_eq!(info.source_key.as_deref(), Some(task.source_key.as_str()));
    app.shutdown(Duration::from_secs(2)).await;
}

/// 番剧开了 NFO：`tvshow.nfo` 旁边写 `poster.jpg`，都登记到这一季；下一集不覆盖用户换过的海报。
#[tokio::test(flavor = "multi_thread")]
async fn season_poster() {
    bili23_testkit::require_fixtures!("api/anon");
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let cdn = FakeCdn::start(&["a", "b"]).await;
    for (name, file) in [("v.m4s", "v_avc.m4s"), ("a.m4s", "a_aac.m4s")] {
        cdn.put(name, std::fs::read(inputs().join(file)).unwrap(), None);
    }
    let replay_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(
        dir.join("config").join("config.toml"),
        "schema_version = 1\n[download]\ncdn_mirrors = []\n[extras]\nnfo = true\n",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(Arc::new(Rewriting {
            replay: ReplayTransport::open(&replay_root).unwrap(),
            playurl: recorded_playurl(&cdn),
        })),
        ..AppOptions::default()
    })
    .unwrap();
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app
        .add_sources(
            s,
            vec!["https://www.bilibili.com/bangumi/play/ss28324".into()],
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
        .await
        .unwrap();
    let snap = app
        .session_snapshot(s, Projection::Items, None)
        .await
        .unwrap();
    let nodes: Vec<_> = snap
        .nodes
        .iter()
        .filter(|n| n.item.is_some())
        .map(|n| n.node_id)
        .take(2)
        .collect();
    // 可选的"媒体服务器"规则：文件名带 Kodi 认得的季号、集号
    let named = app
        .naming_preview_nodes(s, &nodes[..1], Some("builtin.media_server"))
        .await
        .unwrap();
    assert_eq!(named[0].segments[0], "犬夜叉");
    assert!(
        named[0].segments[1].starts_with("S01E01 第1话"),
        "{:?}",
        named[0].segments
    );
    let mut changed = app.subscribe(
        Filter {
            kinds: vec![EventKind::TaskStateChanged],
            ..Filter::default()
        },
        None,
    );
    let mut poster = PathBuf::new();
    for (i, node) in nodes.into_iter().enumerate() {
        let options = CreateOptions {
            output_dir: Some(dir.join("downloads")),
            ..CreateOptions::default()
        };
        let id = app.task_create(s, vec![node], options).await.unwrap().tasks[0];
        wait_state(&mut changed, id, TaskState::Completed).await;
        let key = app.task_get(id).await.unwrap().unwrap().source_key;
        let item = app.library_item(&key).await.unwrap();
        let shared = app.library_work(&item.work_id).await.unwrap().files;
        let roles: Vec<String> = shared.iter().map(|f| f.role.to_string()).collect();
        assert_eq!(roles, ["tvshow_nfo", "poster"], "{shared:?}");
        if i == 0 {
            poster = PathBuf::from(&shared[1].path);
            assert_eq!(std::fs::read(&poster).unwrap(), b"poster");
            assert_eq!(poster.file_name().unwrap(), "poster.jpg");
            std::fs::write(&poster, b"mine").unwrap();
        }
    }
    assert_eq!(std::fs::read(&poster).unwrap(), b"mine");
}
