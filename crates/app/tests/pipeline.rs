//! 任务流水线端到端（P3 清单第 11 项）：真实录制回放解析 → `task.create` → 取流（录制的取流响应，地址改写到假 CDN）
//! → 下载 → 随包 / 系统 FFmpeg 合并 → 成品。不访问外网。
//!
//! 需要 FFmpeg：环境变量 `BILI23_FFMPEG_DIR`（CI 的 `ffmpeg-products` job 用随包 FFmpeg）或系统 PATH。
//! 都没有时跳过；设置了 `BILI23_REQUIRE_FFMPEG=1` 时改为失败。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_api::replay::ReplayTransport;
use bili23_app::pipeline::CreateOptions;
use bili23_app::{App, AppOptions, Filter};
use bili23_domain::{EventKind, ExpandPolicy, Projection, TaskState};
use bili23_platform::secret::MemoryStore;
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
            self.replay.execute(req).await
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
         [download]\ncdn_mirrors_cn = []\ncdn_mirrors_ov = []\n",
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemoryStore::default())),
        transport: Some(t),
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
    let task = app.task_get(ids[0]).await.unwrap().unwrap();
    assert_eq!(task.state, TaskState::Completed, "{task:?}");

    // 成品：最终路径下的 mp4，临时目录已清理
    let files: Vec<PathBuf> = walk(&out);
    let mp4: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "mp4"))
        .collect();
    assert_eq!(mp4.len(), 1, "{files:?}");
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
    app.shutdown(Duration::from_secs(2)).await;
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
