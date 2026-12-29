//! 流文件怎么留、要哪些字幕（P5，G8）：不合并、保留原始流、字幕语言。接口响应是手写的，不需要本地录制；
//! 视频与音频取自入库的 `fixtures/ffmpeg-inputs`，经假 CDN 下载、由真实的 FFmpeg 处理。
//!
//! 需要 FFmpeg（`BILI23_FFMPEG_DIR` 或系统 PATH）；没有时跳过，设置了 `BILI23_REQUIRE_FFMPEG=1` 时改为失败。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_app::{App, AppOptions, Filter};
use bili23_domain::{
    CreateOptions, EventKind, ExpandPolicy, ExtrasOverride, FileRole, ItemStatus, NodeId,
    Projection, SessionId, TaskState,
};
use bili23_platform::secret::MemoryStore;
use bili23_testkit::fake_cdn::FakeCdn;
use serde_json::{Value, json};

struct Site {
    video: String,
    audio: String,
}

impl Site {
    fn answer(&self, url: &str) -> Value {
        if url.contains("/playurl") {
            return json!({"code": 0, "data": {
                "quality": 80, "format": "flv", "timelength": 1000, "accept_quality": [80],
                "support_formats": [{"quality": 80, "new_description": "1080P 高清"}],
                "dash": {"duration": 1,
                    "video": [{"id": 80, "baseUrl": self.video, "base_url": self.video, "bandwidth": 1000,
                        "codecid": 7, "codecs": "avc1.640028", "width": 1920, "height": 1080, "frameRate": "30"}],
                    "audio": [{"id": 30280, "baseUrl": self.audio, "base_url": self.audio, "bandwidth": 100,
                        "codecid": 0, "codecs": "mp4a.40.2"}]}}});
        }
        if url.contains("/x/web-interface/nav") {
            return json!({"code": -101, "data": {"isLogin": false, "wbi_img": {
                "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"}}});
        }
        if url.contains("/x/web-interface/wbi/view") {
            return json!({"code": 0, "data": {
                "bvid": bvid(), "aid": 1, "cid": 11, "title": "v1.5 标题", "pic": "", "pubdate": 1, "duration": 1,
                "desc": "", "tid": 1, "tid_v2": 2, "owner": {"name": "UP", "mid": 1, "face": ""},
                "rights": {"is_stein_gate": 0}, "is_upower_exclusive": false,
                "pages": [{"cid": 11, "page": 1, "part": "P1", "duration": 1, "ctime": 1}]}});
        }
        if url.contains("/x/player/") {
            let track = |lan: &str, name: &str| json!({"lan": lan, "lan_doc": name, "subtitle_url": format!("//aisubtitle.hdslb.com/bfs/subtitle/{lan}.json")});
            return json!({"code": 0, "data": {"subtitle": {"subtitles": [
                track("zh-CN", "中文（简体）"), track("ai-en", "英语（自动生成）")]}}});
        }
        if url.contains("/bfs/subtitle/") {
            return json!({"body": [{"from": 0, "to": 1, "content": "你好"}]});
        }
        json!({"code": -404, "message": "啥都木有"})
    }
}

impl Transport for Site {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(async move {
            let body = if req.url.contains("/seg.so") {
                Payload::Bytes(danmaku_segment())
            } else {
                Payload::Json(self.answer(&req.url))
            };
            Ok(WireResponse::ok(body))
        })
    }
}

/// 只有一条滚动弹幕的分段（`DmSegMobileReply`）：出现时间、类型、字号、颜色、内容。
fn danmaku_segment() -> Vec<u8> {
    let text = "前方高能";
    let mut elem = vec![0x10, 100, 0x18, 1, 0x20, 25, 0x28, 0x7f, 0x3a];
    elem.push(u8::try_from(text.len()).unwrap());
    elem.extend(text.bytes());
    let mut out = vec![0x0a, u8::try_from(elem.len()).unwrap()];
    out.extend(elem);
    out
}

fn bvid() -> String {
    bili23_api::bvid::aid_to_bvid(1).unwrap()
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

struct Env {
    app: App,
    session: SessionId,
    node: NodeId,
    out: PathBuf,
    _tmp: tempfile::TempDir,
    cdn: FakeCdn,
}

impl Env {
    async fn new(extra_config: &str) -> Self {
        let cdn = FakeCdn::start(&["a"]).await;
        for (name, file) in [("v.m4s", "v_avc.m4s"), ("a.m4s", "a_aac.m4s")] {
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/ffmpeg-inputs");
            cdn.put(name, std::fs::read(from.join(file)).unwrap(), None);
        }
        let site = Site {
            video: cdn.url("a", "v.m4s"),
            audio: cdn.url("a", "a.m4s"),
        };
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        // 用系统 PATH 中的 FFmpeg；设置了 `BILI23_FFMPEG_DIR` 时以它为准
        let source = match std::env::var("BILI23_FFMPEG_DIR") {
            Ok(_) => "",
            Err(_) => "ffmpeg_source = \"system\"\n",
        };
        std::fs::write(
            config.join("config.toml"),
            format!(
                "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n\
                 [download]\ncdn_mirrors = []\n[postprocess]\n{source}{extra_config}"
            ),
        )
        .unwrap();
        let app = App::start(AppOptions {
            data_dir: Some(tmp.path().to_path_buf()),
            locale: "zh-CN".into(),
            secrets: Some(Arc::new(MemoryStore::default())),
            transport: Some(Arc::new(site)),
            ..AppOptions::default()
        })
        .unwrap();
        let session = app.open_session(None, ExpandPolicy::Natural).await;
        let url = format!("https://www.bilibili.com/video/{}", bvid());
        let (op, _) = app.add_sources(session, vec![url]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(30), app.wait_operation(op))
            .await
            .unwrap();
        let snap = app
            .session_snapshot(session, Projection::Items, None)
            .await
            .unwrap();
        assert!(!snap.nodes.is_empty(), "解析失败：{:?}", snap.sources);
        Self {
            node: snap.nodes[0].node_id,
            out: tmp.path().join("downloads"),
            app,
            session,
            _tmp: tmp,
            cdn,
        }
    }

    /// 下载一次，返回 (结束状态, 媒体库中这个变体的文件：角色 → 文件名)。
    async fn download(&self, dir: &str, opts: CreateOptions) -> (Value, Vec<(FileRole, String)>) {
        let mut sub = self.app.subscribe(
            Filter {
                kinds: vec![EventKind::TaskStateChanged],
                ..Filter::default()
            },
            None,
        );
        let out = self.out.join(dir);
        let opts = CreateOptions {
            output_dir: Some(out.clone()),
            ..opts
        };
        let r = self
            .app
            .task_create(self.session, vec![self.node], opts)
            .await
            .unwrap();
        // 建任务时就能判定"已有"的直接是跳过，之后没有状态变化事件
        let task = self.app.task_get(r.tasks[0]).await.unwrap().unwrap();
        if task.state == TaskState::Skipped {
            return (json!({"to": "skipped"}), Vec::new());
        }
        let id = r.tasks[0].to_string();
        let done = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let e = sub.recv().await.unwrap();
                let hit = e.payload["items"].as_array().unwrap().iter().find(|t| {
                    let to = t["to"].as_str().and_then(TaskState::from_code);
                    t["id"] == id.as_str()
                        && to.is_some_and(|s| {
                            matches!(
                                s,
                                TaskState::Completed
                                    | TaskState::CompletedWithWarnings
                                    | TaskState::Failed
                                    | TaskState::Skipped
                            )
                        })
                });
                if let Some(t) = hit {
                    return t.clone();
                }
            }
        })
        .await
        .unwrap();
        assert!(!out.join(".bili23-tmp").exists(), "临时目录已清理");
        let mut files = Vec::new();
        if let Ok(item) = self.app.library_item(&task.source_key).await {
            assert_eq!(item.status, ItemStatus::Complete);
            for f in item.variants.iter().flat_map(|v| &v.files) {
                let p = Path::new(&f.path);
                if p.starts_with(&out) {
                    assert!(p.is_file(), "{}", p.display());
                    files.push((
                        f.role.clone(),
                        p.file_name().unwrap().to_string_lossy().into_owned(),
                    ));
                }
            }
        }
        files.sort();
        (done, files)
    }
}

fn file(role: FileRole, name: &str) -> (FileRole, String) {
    (role, name.to_owned())
}

/// 不合并：视频、音频各一个文件，都登记；它和合并的版本是两个变体。合并时可以另外保留原始流。
#[tokio::test(flavor = "multi_thread")]
async fn separate_and_original_streams() {
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let env = Env::new("keep_original_streams = \"audio\"\n[library.dedup]\nother_variant = \"new_variant\"\nsame_variant = \"skip\"\n").await;
    let split = CreateOptions {
        merge: Some(false),
        ..CreateOptions::default()
    };
    let (done, files) = env.download("a", split.clone()).await;
    assert_eq!(done["to"], "completed", "{done}");
    let expect = vec![
        file(FileRole::Main, "v1.5 标题.mp4"),
        file(FileRole::OriginalAudio, "v1.5 标题.m4a"),
    ];
    assert_eq!(files, expect);

    // 同样不合并：已有
    let (done, _) = env.download("b", split).await;
    assert_eq!(done["to"], "skipped", "{done}");
    // 按配置合并，另外保留音频流：库中没有合并的版本，照常下载
    let (done, files) = env.download("c", CreateOptions::default()).await;
    assert_eq!(done["to"], "completed", "{done}");
    let expect = vec![
        file(FileRole::Main, "v1.5 标题.mp4"),
        file(FileRole::OriginalAudio, "v1.5 标题.audio.m4s"),
    ];
    assert_eq!(files, expect);
    env.app.shutdown(Duration::from_secs(2)).await;
}

/// 合并失败后"不合并，直接保留"：下载好的流原样就位并登记为未合并的版本，不重新下载。
#[tokio::test(flavor = "multi_thread")]
async fn keep_streams_after_merge_failure() {
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let env = Env::new("").await;
    // 不是媒体文件，FFmpeg 必然失败
    let (video, audio) = (vec![7u8; 40_000], vec![9u8; 9_000]);
    env.cdn.put("v.m4s", video.clone(), None);
    env.cdn.put("a.m4s", audio.clone(), None);
    let out = env.out.join("keep");
    let id = env
        .app
        .task_create(
            env.session,
            vec![env.node],
            CreateOptions {
                output_dir: Some(out.clone()),
                ..CreateOptions::default()
            },
        )
        .await
        .unwrap()
        .tasks[0];
    let ended = |want: &'static [TaskState]| {
        let app = env.app.clone();
        async move {
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    app.task_sync().await.unwrap();
                    let t = app.task_get(id).await.unwrap().unwrap();
                    if want.contains(&t.state) {
                        return t;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .unwrap()
        }
    };
    // 还没有失败时拒绝
    let early = env.app.task_keep_streams(vec![id]).await.unwrap();
    let failed = ended(&[TaskState::Failed]).await;
    assert_eq!(early.len(), 1);
    let error = &failed.outcome.as_ref().unwrap()["error"];
    assert_eq!(error["code"], "MEDIA_FFMPEG_FAILED");
    assert_eq!(error["context"]["can_keep_streams"], true);
    assert!(env.app.library_item(&failed.source_key).await.is_err());

    // 每个文件先探测一次再下载：两个文件共 4 次请求
    assert_eq!(env.cdn.hits("a"), 4);
    assert!(
        env.app
            .task_keep_streams(vec![id])
            .await
            .unwrap()
            .is_empty()
    );
    let done = ended(&[TaskState::Completed, TaskState::CompletedWithWarnings]).await;
    assert_eq!(done.state, TaskState::Completed, "{:?}", done.outcome);
    // 只多了两次探测，没有下载请求：已经下载好的流不重新下载
    assert_eq!(env.cdn.hits("a"), 6);
    assert_eq!(std::fs::read(out.join("v1.5 标题.mp4")).unwrap(), video);
    assert_eq!(std::fs::read(out.join("v1.5 标题.m4a")).unwrap(), audio);
    assert!(!out.join(".bili23-tmp").exists());
    let item = env.app.library_item(&done.source_key).await.unwrap();
    let v = &item.variants[0];
    assert!(v.profile.original_files && v.profile.container.is_none());
    assert_eq!(v.files.len(), 2);
    // 已经完成的任务不能再选
    let again = env.app.task_keep_streams(vec![id]).await.unwrap();
    assert_eq!(again[0].error.context["reason"], "not_merge_failure");
    env.app.shutdown(Duration::from_secs(2)).await;
}

/// 审查后修复："不合并，直接保留"是用户的明确要求，不再查重：库里已有同样的未合并版本时不能跳过
/// （流会留在临时目录里，也不能再选一次），不能再问一遍，也不能覆盖已有的版本。
#[tokio::test(flavor = "multi_thread")]
async fn keep_streams_ignores_dedup() {
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    for policy in ["skip", "ask", "overwrite"] {
        let env = Env::new(&format!(
            "[library.dedup]\nother_variant = \"new_variant\"\nsame_variant = \"{policy}\"\n"
        ))
        .await;
        let split = CreateOptions {
            merge: Some(false),
            ..CreateOptions::default()
        };
        let (done, old) = env.download("a", split).await;
        assert_eq!(done["to"], "completed", "{done}");
        assert_eq!(old.len(), 2);
        // 之后下载合并的版本：不是媒体文件，合并失败
        env.cdn.put("v.m4s", vec![7u8; 40_000], None);
        env.cdn.put("a.m4s", vec![9u8; 9_000], None);
        let out = env.out.join("a");
        let id = env
            .app
            .task_create(
                env.session,
                vec![env.node],
                CreateOptions {
                    output_dir: Some(out.clone()),
                    ..CreateOptions::default()
                },
            )
            .await
            .unwrap()
            .tasks[0];
        let ended = async || {
            for _ in 0..400 {
                env.app.task_sync().await.unwrap();
                let t = env.app.task_get(id).await.unwrap().unwrap();
                if matches!(
                    t.state,
                    TaskState::Failed
                        | TaskState::Skipped
                        | TaskState::AwaitingDecision
                        | TaskState::Completed
                        | TaskState::CompletedWithWarnings
                ) {
                    return t;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("任务没有结束");
        };
        assert_eq!(ended().await.state, TaskState::Failed);
        let rejected = env.app.task_keep_streams(vec![id]).await.unwrap();
        assert!(rejected.is_empty(), "{rejected:?}");
        let done = ended().await;
        assert_eq!(
            done.state,
            TaskState::Completed,
            "{policy}: {:?}",
            done.outcome
        );
        assert!(!out.join(".bili23-tmp").exists());
        // 新旧两个版本都在，各有两个文件
        let item = env.app.library_item(&done.source_key).await.unwrap();
        assert_eq!(item.variants.len(), 2, "{policy}");
        let files = item.variants.iter().flat_map(|v| &v.files);
        assert_eq!(files.filter(|f| Path::new(&f.path).is_file()).count(), 4);
        env.app.shutdown(Duration::from_secs(2)).await;
    }
}

/// 字幕：先查有哪些语言；只取选中的语言；没有选中的语言时给出说明；只打开"嵌入"时也会取。
#[tokio::test(flavor = "multi_thread")]
async fn subtitle_languages() {
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let env = Env::new("container = \"mkv\"\n[library.dedup]\nsame_variant = \"download_anyway\"\n[extras]\nembed_subtitles = true\n").await;
    let tracks = env
        .app
        .subtitle_options(env.session, env.node)
        .await
        .unwrap();
    let got: Vec<_> = tracks.iter().map(|t| (t.language.as_str(), t.ai)).collect();
    assert_eq!(got, [("zh-CN", false), ("ai-en", true)]);

    let with = |langs: &[&str]| CreateOptions {
        extras: Some(ExtrasOverride {
            subtitles: Some(true),
            subtitle_languages: Some(langs.iter().map(|l| (*l).to_owned()).collect()),
            ..ExtrasOverride::default()
        }),
        ..CreateOptions::default()
    };
    let subs = |files: &[(FileRole, String)]| {
        files
            .iter()
            .filter(|(r, _)| matches!(r, FileRole::Subtitle { .. }))
            .count()
    };
    let (done, files) = env.download("a", with(&["zh-cn"])).await;
    assert_eq!(done["to"], "completed", "{done}");
    assert_eq!(subs(&files), 1, "{files:?}");
    let (_, files) = env.download("b", with(&[])).await;
    assert_eq!(subs(&files), 2, "{files:?}");
    let (done, files) = env.download("c", with(&["ja"])).await;
    assert_eq!(subs(&files), 0, "{files:?}");
    assert_eq!(
        done["detail"]["notes"],
        json!(["no_matching_subtitles"]),
        "{done}"
    );

    // 没有另存字幕、只嵌入：主文件里有两条字幕轨
    let (_, files) = env.download("d", CreateOptions::default()).await;
    let main = &files.iter().find(|(r, _)| *r == FileRole::Main).unwrap().1;
    let bytes = std::fs::read(env.out.join("d").join(main)).unwrap();
    for name in ["中文（简体）", "英语（自动生成）"] {
        let hit = bytes.windows(name.len()).any(|w| w == name.as_bytes());
        assert!(hit, "没有嵌入字幕轨 {name}");
    }
    env.app.shutdown(Duration::from_secs(2)).await;
}

/// MKV 按配置嵌入带样式的字幕和弹幕。MP4 只嵌入文本字幕，编码器缺失时保留视频并报告警告。
#[tokio::test(flavor = "multi_thread")]
async fn embedded_danmaku_and_styles() {
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let env = Env::new(
        "container = \"mkv\"\n[library.dedup]\nsame_variant = \"download_anyway\"\nother_variant = \"new_variant\"\n\
         [extras]\nembed_danmaku = true\nembed_subtitles = true\nsubtitle_format = \"ass\"\n\
         [extras.danmaku_style]\nfont = \"弹幕字体\"\n[extras.subtitle_style]\nfont = \"字幕字体\"\n",
    )
    .await;
    let find =
        |bytes: &[u8], text: &str| bytes.windows(text.len()).position(|w| w == text.as_bytes());

    let (done, files) = env.download("a", CreateOptions::default()).await;
    assert_eq!(done["to"], "completed", "{done}");
    let main = vec![file(FileRole::Main, "v1.5 标题.mkv")];
    assert_eq!(files, main, "只嵌入，不另存");
    let bytes = std::fs::read(env.out.join("a").join(&files[0].1)).unwrap();
    for text in ["弹幕字体", "字幕字体"] {
        assert!(find(&bytes, text).is_some(), "没有嵌入 {text}");
    }
    assert!(
        find(&bytes, "字幕字体") < find(&bytes, "弹幕字体"),
        "弹幕轨在字幕轨之后"
    );

    // 另存成 ASS：同样用配置的样式
    let opts = CreateOptions {
        extras: Some(ExtrasOverride {
            danmaku_formats: Some(vec!["ass".into()]),
            ..ExtrasOverride::default()
        }),
        ..CreateOptions::default()
    };
    let (_, files) = env.download("b", opts).await;
    let (_, name) = files
        .iter()
        .find(|(r, _)| matches!(r, FileRole::Danmaku { .. }))
        .unwrap_or_else(|| panic!("没有弹幕文件：{files:?}"));
    let ass = std::fs::read_to_string(env.out.join("b").join(name)).unwrap();
    assert!(
        ass.contains("弹幕字体") && ass.contains("前方高能"),
        "{ass}"
    );

    // 样式可以整体设置，缺的项用默认值
    env.app
        .config_set(
            "extras.danmaku_style",
            json!({"font": "弹幕字体", "font_size": 40}),
        )
        .await
        .unwrap();
    env.app
        .config_set("postprocess.container", json!("mp4"))
        .await
        .unwrap();
    let (done, files) = env.download("c", CreateOptions::default()).await;
    assert_eq!(
        files,
        [file(FileRole::Main, "v1.5 标题.mp4")],
        "只嵌入，不另存"
    );
    let bytes = std::fs::read(env.out.join("c").join(&files[0].1)).unwrap();
    assert!(find(&bytes, "弹幕字体").is_none(), "MP4 不嵌入弹幕");
    let encoders =
        bili23_media::components::query_blocking(&env.app.ffmpeg().unwrap(), "-encoders");
    if encoders.contains(" mov_text ") {
        assert_eq!(done["to"], "completed", "{done}");
        assert_eq!(bytes.windows(4).filter(|w| *w == b"tx3g").count(), 2);
        for text in ["中文（简体）", "英语（自动生成）", "你好"] {
            assert!(find(&bytes, text).is_some(), "MP4 缺少 {text}");
        }
    } else {
        assert_eq!(done["to"], "completed_with_warnings", "{done}");
        let warning = &done["detail"]["warnings"][0];
        assert_eq!(warning["code"], "MEDIA_COMPONENT_MISSING");
        assert_eq!(
            warning["context"]["missing"]["encoder"],
            json!(["mov_text"])
        );
        assert!(find(&bytes, "tx3g").is_none());
    }
    env.app.shutdown(Duration::from_secs(2)).await;
}
