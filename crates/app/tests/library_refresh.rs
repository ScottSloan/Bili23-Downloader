//! 刷新元数据（`library.refresh`；P6 清单第 5 项）：用录制的响应检查各种来源、请求次数、磁盘上的文件、风控与取消。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_api::net::{
    BoxFuture, Payload, Transport, TransportError, TransportErrorKind, WireRequest, WireResponse,
};
use bili23_api::replay::ReplayTransport;
use bili23_app::{App, AppOptions, Filter, MemorySecrets};
use bili23_domain::{
    CheckScope, ErrorCode, EventKind, ExpandPolicy, FileRole, ItemDetail, LessonIds, MediaMeta,
    OperationId, RefreshReport, SourceKey, TaskId, VariantKind, VariantProfile,
};
use bili23_library::{GroupRef, RegFile, Registration};
use serde_json::{Value, json};

/// 对地址或参数中含有某段文字的请求返回指定的响应（`None` 表示连不上）；其余回放录制，没有录制的当作不存在。
/// 记下发出的请求。
struct Fake {
    replay: ReplayTransport,
    rules: Mutex<Vec<(&'static str, Option<Value>)>>,
    log: Mutex<Vec<String>>,
}

impl Transport for Fake {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(async move {
            let url = req.full_url();
            self.log.lock().unwrap().push(url.clone());
            let rule = self
                .rules
                .lock()
                .unwrap()
                .iter()
                .find(|(k, _)| url.contains(k))
                .map(|(_, v)| v.clone());
            match rule {
                Some(Some(v)) => Ok(WireResponse::ok(Payload::Json(v))),
                Some(None) => Err(TransportError::new(
                    TransportErrorKind::Connect,
                    false,
                    "offline",
                )),
                None => Ok(self.replay.execute(req).await.unwrap_or_else(|_| {
                    WireResponse::ok(Payload::Json(json!({"code": -404, "message": "啥都木有"})))
                })),
            }
        })
    }
}

struct Env {
    app: App,
    net: Arc<Fake>,
    dl: PathBuf,
    next: std::cell::Cell<u128>,
    _dir: tempfile::TempDir,
}

fn env(rules: Vec<(&'static str, Option<Value>)>, interval_ms: u64) -> Env {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/anon");
    let net = Arc::new(Fake {
        replay: ReplayTransport::open(&root).unwrap(),
        rules: Mutex::new(rules),
        log: Mutex::default(),
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config").join("config.toml"),
        format!("schema_version = 1\n[parse]\nbatch_interval_ms = {interval_ms}\n"),
    )
    .unwrap();
    let app = App::start(AppOptions {
        data_dir: Some(dir.path().to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemorySecrets::default())),
        transport: Some(net.clone()),
        ..AppOptions::default()
    })
    .unwrap();
    let dl = dir.path().join("dl");
    std::fs::create_dir_all(&dl).unwrap();
    Env {
        app,
        net,
        dl,
        next: std::cell::Cell::new(1),
        _dir: dir,
    }
}

impl Env {
    /// 登记一个条目：主文件，以及给出的附加文件（写入占位内容）。
    async fn add(&self, key: &str, meta: MediaMeta, group: Option<&str>, docs: &[FileRole]) {
        let n = self.next.replace(self.next.get() + 1);
        let mut files = vec![];
        for role in std::iter::once(&FileRole::Main).chain(docs) {
            let shared = *role == FileRole::TvshowNfo;
            let path = self.dl.join(match role {
                FileRole::Main => format!("{n}.mp4"),
                FileRole::Nfo => format!("{n}.nfo"),
                FileRole::InfoJson => format!("{n}.info.json"),
                _ => "tvshow.nfo".into(),
            });
            std::fs::write(&path, format!("old {n}")).unwrap();
            files.push(RegFile {
                path,
                role: role.clone(),
                group_key: shared.then(|| group.unwrap().to_owned()),
            });
        }
        self.app
            .library()
            .register(Registration {
                task_id: TaskId::from_u128(n),
                source_key: key.into(),
                content_kind: key.parse::<SourceKey>().unwrap().content_kind(),
                title: format!("旧标题 {n}"),
                groups: group
                    .map(|g| GroupRef {
                        group_key: g.into(),
                        title: "旧作品".into(),
                        meta: MediaMeta::default(),
                    })
                    .into_iter()
                    .collect(),
                meta,
                profile: VariantProfile::of_kind(VariantKind::Av),
                embedded: vec![],
                completed_at_ms: 1,
                download_root: self.dl.clone(),
                files,
            })
            .await
            .unwrap();
    }

    async fn result(&self, sub: &mut bili23_app::Subscription, op: OperationId) -> RefreshReport {
        loop {
            let e = tokio::time::timeout(Duration::from_secs(30), sub.recv())
                .await
                .unwrap()
                .unwrap();
            if e.kind == EventKind::OperationFinished && e.scope.operation_id == Some(op) {
                assert_eq!(e.payload["ok"], true, "{}", e.payload);
                return serde_json::from_value(e.payload["result"].clone()).unwrap();
            }
        }
    }

    async fn refresh(&self) -> RefreshReport {
        let mut sub = self.app.subscribe(
            Filter {
                session_id: None,
                kinds: vec![],
                include_global: true,
            },
            None,
        );
        self.net.log.lock().unwrap().clear();
        let op = self.app.library_refresh(CheckScope::All).await.unwrap();
        self.result(&mut sub, op).await
    }

    fn requests(&self, part: &str) -> usize {
        let log = self.net.log.lock().unwrap();
        log.iter().filter(|u| u.contains(part)).count()
    }

    async fn item(&self, key: &str) -> ItemDetail {
        self.app.library_item(key).await.unwrap()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dl.join(name)).unwrap()
    }
}

const VIEW: &str = "/x/web-interface/wbi/view?";
const TAG: &str = "/view/detail/tag";
const SINGLE: &str = "bili:ugc:80433022:137649199";

fn tags() -> (&'static str, Option<Value>) {
    (
        TAG,
        Some(
            json!({"code": 0, "data": [{"tag_id": 1, "tag_name": "新标签", "tag_type": "old_channel"}]}),
        ),
    )
}

/// 投稿、合集里的多P稿件、番剧、课堂、音频各自更新；同一稿件、同一季只请求一次。
#[tokio::test(flavor = "multi_thread")]
async fn every_kind_is_refreshed() {
    bili23_testkit::require_fixtures!("api/anon");
    let e = env(vec![tags()], 0);
    let none = MediaMeta::default;
    e.add(SINGLE, none(), None, &[]).await;
    e.add("bili:ugc:117613199951630:43591011142", none(), None, &[])
        .await;
    e.add("bili:ugc:117613199951630:43591205009", none(), None, &[])
        .await;
    // 收编的番剧还不知道属于哪一季：第一集的请求带回整季，第二集不再请求
    e.add("bili:pgc:ep:289986", none(), None, &[]).await;
    e.add("bili:pgc:ep:289987", none(), None, &[]).await;
    let course = "bili:cheese:season:306383464";
    e.add("bili:cheese:ep:2951161", none(), Some(course), &[])
        .await;
    e.add("bili:cheese:ep:2951200", none(), Some(course), &[])
        .await;
    e.add("bili:audio:265804", none(), None, &[]).await;
    let r = e.refresh().await;
    assert_eq!((r.total, r.refreshed, r.failed), (8, 8, 0), "{r:?}");
    assert!(r.stopped.is_none() && !r.cancelled);
    assert_eq!(e.requests(VIEW), 2);
    assert_eq!(e.requests("/pgc/view/web/season"), 1);
    assert_eq!(e.requests("/pugv/view/web/season"), 1);
    // 没有 NFO、JSON 时不取标签
    assert_eq!(e.requests(TAG), 0);

    let single = e.item(SINGLE).await;
    assert!(single.title.contains("Never Gonna"), "{}", single.title);
    assert_eq!(single.meta.uploader, "索尼音乐中国");
    assert!(!single.meta.cover.is_empty() && single.meta.pubtime > 0);
    // 合集里的稿件也有自己的简介
    let part = e.item("bili:ugc:117613199951630:43591205009").await;
    assert_eq!((part.title.as_str(), part.meta.sort_no), ("英文字幕版", 2));
    assert!(!part.meta.description.is_empty());
    let ep = e.item("bili:pgc:ep:289987").await;
    assert_eq!(ep.meta.sort_no, 2);
    assert!(!e.item("bili:audio:265804").await.meta.cover.is_empty());
    let page = e
        .app
        .library_works(bili23_domain::LibraryWorksQuery::default())
        .await
        .unwrap();
    let mut titles: Vec<(String, u32)> = page
        .works
        .iter()
        .map(|w| (w.title.clone(), w.item_count))
        .collect();
    titles.sort();
    assert_eq!(page.works.len(), 5, "{titles:?}");
    assert!(titles.contains(&("犬夜叉".into(), 2)), "{titles:?}");
    assert!(page.works.iter().all(|w| w.title != "旧作品"), "{titles:?}");
}

/// 磁盘上的 NFO 与 JSON：本程序写的重写；用户改过的（包括确认过修改的）不动；已经删掉的不重新生成。
#[tokio::test(flavor = "multi_thread")]
async fn documents_are_rewritten_unless_edited() {
    bili23_testkit::require_fixtures!("api/anon");
    let e = env(vec![tags()], 0);
    let both = [FileRole::Nfo, FileRole::InfoJson];
    e.add(SINGLE, MediaMeta::default(), None, &both).await;
    let archive = "bili:ugc:117613199951630";
    for cid in [43_591_011_142_u64, 43_591_205_009] {
        e.add(
            &format!("{archive}:{cid}"),
            MediaMeta::default(),
            None,
            &both,
        )
        .await;
    }
    let season = Some("bili:pgc:season:28324");
    e.add(
        "bili:pgc:ep:289986",
        MediaMeta::default(),
        season,
        &[FileRole::Nfo, FileRole::TvshowNfo],
    )
    .await;
    std::fs::write(e.dl.join("2.nfo"), "我改过").unwrap();
    std::fs::remove_file(e.dl.join("2.info.json")).unwrap();
    // 改过之后在媒体库里确认了修改：仍然是用户的内容
    std::fs::write(e.dl.join("3.nfo"), "我也改过").unwrap();
    let edited = e.item(&format!("{archive}:43591205009")).await;
    let id = edited.variants[0]
        .files
        .iter()
        .find(|f| f.role == FileRole::Nfo)
        .unwrap()
        .file_id;
    e.app.library().accept_changed(vec![id]).await.unwrap();

    let r = e.refresh().await;
    assert_eq!((r.refreshed, r.failed), (4, 0), "{r:?}");
    // 1 的两份、3 的 JSON、4 的 NFO、整季的 tvshow.nfo
    assert_eq!(r.files_written, 5, "{r:?}");
    assert_eq!(r.files_skipped.len(), 2, "{r:?}");
    assert_eq!(e.read("2.nfo"), "我改过");
    assert_eq!(e.read("3.nfo"), "我也改过");
    assert!(!e.dl.join("2.info.json").exists());
    assert!(e.read("1.nfo").contains("<tag>新标签</tag>"));
    let info: Value = serde_json::from_str(&e.read("1.info.json")).unwrap();
    assert_eq!(info["source_key"], SINGLE);
    let info: Value = serde_json::from_str(&e.read("3.info.json")).unwrap();
    assert!(!info["description"].as_str().unwrap().is_empty());
    assert!(e.read("tvshow.nfo").contains("<title>犬夜叉"));
    assert_eq!(std::fs::read(e.dl.join("1.mp4")).unwrap(), b"old 1");
    // 同一稿件的两个分P共用一次标签请求
    assert_eq!(e.requests(TAG), 2);
    // 没有留下临时文件；重写后的文件不算"被改过"，再刷新一次内容相同，不再写
    let names: Vec<_> = std::fs::read_dir(&e.dl)
        .unwrap()
        .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.contains("bili23-tmp")), "{names:?}");
    let op = e.app.library_check(CheckScope::All, true).await.unwrap();
    e.app.wait_operation(op).await;
    let files = e.item(SINGLE).await.variants[0].files.clone();
    assert!(files.iter().all(|f| f.state.as_str() == "present"));
    let r = e.refresh().await;
    assert_eq!((r.files_written, r.files_skipped.len()), (0, 2), "{r:?}");
}

/// 取不到的：原有信息保留并说明原因；会员购条目有课程编号时能刷新，早期登记的没有编号则不支持。
#[tokio::test(flavor = "multi_thread")]
async fn unavailable_items_keep_their_metadata() {
    bili23_testkit::require_fixtures!("api/anon");
    let lesson = json!({"code": 0, "data": {"lessonName": "课程", "chapterList": [{
    "chapterName": "", "sectionList": [
        {"sectionId": 5, "sectionName": "第一节", "videoTime": 60, "hasWatchRight": true}
    ]}]}});
    let e = env(vec![("/course/h5/detail", Some(lesson))], 0);
    let known = MediaMeta {
        uploader: "原来的".into(),
        description: "原来的简介".into(),
        ..MediaMeta::default()
    };
    e.add("bili:ugc:999:1", known.clone(), None, &[FileRole::Nfo])
        .await;
    e.add("bili:lesson:7:5", MediaMeta::default(), None, &[])
        .await;
    let with_ids = MediaMeta {
        lesson: Some(LessonIds {
            course_id: 8,
            lesson_id: 1,
            item_id: 2,
            section_id: 5,
        }),
        ..MediaMeta::default()
    };
    e.add("bili:lesson:8:5", with_ids, None, &[]).await;
    // 番剧还在，但这一集已经没有了
    let season = Some("bili:pgc:season:28324");
    e.add("bili:pgc:ep:1", known.clone(), season, &[]).await;
    // 单P稿件的 UP 主替换过视频，cid 变了：仍然对得上
    let replaced = "bili:ugc:80433022:1";
    let url = MediaMeta {
        url: "https://www.bilibili.com/video/BV1GJ411x7h7".into(),
        ..MediaMeta::default()
    };
    e.add(replaced, url.clone(), None, &[]).await;
    // 多P稿件删得只剩一个分P：已经删掉的分P（6、7）不能套用剩下的那一个；不知道原来有几个分P的（8）也不动
    let removed = MediaMeta {
        sort_no: 3,
        ..url.clone()
    };
    let archive = Some("bili:ugc:archive:80433022");
    e.add(
        "bili:ugc:80433022:2",
        removed.clone(),
        None,
        &[FileRole::Nfo],
    )
    .await;
    e.add("bili:ugc:80433022:3", url.clone(), archive, &[])
        .await;
    e.add("bili:ugc:80433022:4", MediaMeta::default(), None, &[])
        .await;
    let r = e.refresh().await;
    assert_eq!((r.refreshed, r.failed), (2, 6), "{r:?}");
    assert_eq!(e.item(replaced).await.meta.uploader, "索尼音乐中国");
    for (cid, n, meta) in [(2, 6, removed), (3, 7, url), (4, 8, MediaMeta::default())] {
        let it = e.item(&format!("bili:ugc:80433022:{cid}")).await;
        assert_eq!((it.title, it.meta), (format!("旧标题 {n}"), meta));
    }
    assert_eq!(e.read("6.nfo"), "old 6");
    let code = |n: &str| {
        let title = format!("旧标题 {n}");
        r.problems
            .iter()
            .find(|p| p.title == title)
            .unwrap()
            .error
            .code
    };
    assert_eq!(code("1"), ErrorCode::ResNotFound);
    assert_eq!(code("2"), ErrorCode::ParseUnsupported);
    assert_eq!(code("4"), ErrorCode::ResNotFound);
    let gone = e.item("bili:ugc:999:1").await;
    assert_eq!((gone.title.as_str(), &gone.meta), ("旧标题 1", &known));
    assert_eq!(e.read("1.nfo"), "old 1");
    assert_eq!(e.item("bili:lesson:8:5").await.title, "第一节");
}

/// 触发风控时立即停下，已经完成的保留；连不上网络时几次之后停下。
#[tokio::test(flavor = "multi_thread")]
async fn stops_on_risk_and_offline() {
    bili23_testkit::require_fixtures!("api/anon");
    let blocked = Some(json!({"code": -412, "message": "请求被拦截"}));
    let e = env(vec![("/pgc/view/web/season", blocked)], 0);
    e.add(SINGLE, MediaMeta::default(), None, &[]).await;
    e.add("bili:pgc:ep:289986", MediaMeta::default(), None, &[])
        .await;
    e.add("bili:audio:265804", MediaMeta::default(), None, &[])
        .await;
    let r = e.refresh().await;
    assert_eq!((r.total, r.refreshed), (3, 1), "{r:?}");
    assert_eq!(r.stopped.unwrap().code, ErrorCode::Risk412);
    assert_eq!(e.requests("song/info"), 0);
    assert_eq!(e.item(SINGLE).await.meta.uploader, "索尼音乐中国");

    let e = env(vec![(VIEW, None)], 0);
    for aid in 1..=6 {
        e.add(
            &format!("bili:ugc:{aid}:1"),
            MediaMeta::default(),
            None,
            &[],
        )
        .await;
    }
    let r = e.refresh().await;
    assert_eq!((r.refreshed, r.failed), (0, 3), "{r:?}");
    assert_eq!(r.stopped.unwrap().code, ErrorCode::NetConnect);
}

/// 取消后不再请求，已经完成的保留。
#[tokio::test(flavor = "multi_thread")]
async fn cancel_keeps_finished_items() {
    bili23_testkit::require_fixtures!("api/anon");
    // 两次请求之间隔得很久：取消时正在等
    let e = env(vec![], 60_000);
    e.add(SINGLE, MediaMeta::default(), None, &[]).await;
    e.add("bili:audio:265804", MediaMeta::default(), None, &[])
        .await;
    let mut sub = e.app.subscribe(
        Filter {
            session_id: None,
            kinds: vec![EventKind::OperationProgress, EventKind::OperationFinished],
            include_global: true,
        },
        None,
    );
    let op = e.app.library_refresh(CheckScope::All).await.unwrap();
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(10), sub.recv())
            .await
            .unwrap()
            .unwrap();
        if ev.payload["done"] == 1 {
            break;
        }
    }
    assert!(e.app.cancel_operation(op).await);
    let r = e.result(&mut sub, op).await;
    assert!(r.cancelled);
    assert_eq!((r.refreshed, r.failed), (1, 0));
    assert_eq!(e.requests("song/info"), 0);
}

/// 审查后修复：一份文件写不进去时记下它、继续写其余的，已经写好的份数与变化事件都不丢。
#[tokio::test(flavor = "multi_thread")]
async fn one_unwritable_document_does_not_stop_the_rest() {
    bili23_testkit::require_fixtures!("api/anon");
    let e = env(vec![tags()], 0);
    let archive = "bili:ugc:117613199951630";
    let docs = [FileRole::Nfo, FileRole::InfoJson];
    for cid in [43_591_011_142_u64, 43_591_205_009] {
        e.add(
            &format!("{archive}:{cid}"),
            MediaMeta::default(),
            None,
            &docs,
        )
        .await;
    }
    e.add("bili:audio:265804", MediaMeta::default(), None, &[])
        .await;
    // 先写到旁边的临时文件再替换：那个名字被文件夹占着，这一份就写不了
    std::fs::create_dir(e.dl.join("1.info.json.bili23-tmp")).unwrap();
    let r = e.refresh().await;
    assert!(r.stopped.is_none(), "{r:?}");
    assert_eq!((r.refreshed, r.failed, r.files_written), (3, 0, 3), "{r:?}");
    assert_eq!(r.files_failed.len(), 1);
    let path = r.files_failed[0].context["path"].as_str().unwrap();
    assert!(path.ends_with("1.info.json"), "{path}");
    assert_eq!(e.read("1.info.json"), "old 1");
    assert_ne!(e.read("2.info.json"), "old 2");
}

/// 审查后修复：只有刷新的第一个请求算用户的手动操作。中途别的请求触发了风控，后面的不再发出，也不解除暂停。
#[tokio::test(flavor = "multi_thread")]
async fn risk_from_elsewhere_stops_the_refresh() {
    bili23_testkit::require_fixtures!("api/anon");
    let blocked = Some(json!({"code": -412, "message": "请求被拦截"}));
    let e = env(vec![("/pgc/view/web/season", blocked)], 1500);
    let block = async || {
        let s = e.app.open_session(None, ExpandPolicy::Natural).await;
        let url = "https://www.bilibili.com/bangumi/play/ep289986";
        let (op, _) = e.app.add_sources(s, vec![url.into()]).await.unwrap();
        e.app.wait_operation(op).await;
        assert!(e.app.risk_paused());
    };
    e.add(SINGLE, MediaMeta::default(), None, &[]).await;
    e.add("bili:audio:265804", MediaMeta::default(), None, &[])
        .await;
    // 刷新之前就已经暂停：第一个请求照常发出，成功后解除
    block().await;
    let mut sub = e.app.subscribe(
        Filter {
            session_id: None,
            kinds: vec![EventKind::OperationProgress, EventKind::OperationFinished],
            include_global: true,
        },
        None,
    );
    let op = e.app.library_refresh(CheckScope::All).await.unwrap();
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(10), sub.recv())
            .await
            .unwrap()
            .unwrap();
        if ev.payload["done"] == 1 {
            break;
        }
    }
    assert!(!e.app.risk_paused());
    block().await;
    let r = e.result(&mut sub, op).await;
    assert_eq!((r.refreshed, r.failed), (1, 0), "{r:?}");
    assert_eq!(r.stopped.unwrap().code, ErrorCode::Risk412);
    assert_eq!(e.requests("song/info"), 0);
    assert!(e.app.risk_paused());
}
