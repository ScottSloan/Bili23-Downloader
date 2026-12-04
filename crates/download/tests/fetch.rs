//! 下载引擎的故障注入套件（P3 清单第 6 项；R6 §2.5 用例 A～D）。全部用本机回环上的假 CDN，不访问外网。

// 测试数据都很小（几百 KiB），长度在 u64 / usize / u8 之间转换不会截断；回退链的场景写在一个函数里更好读
#![allow(
    clippy::cast_possible_truncation,
    clippy::type_complexity,
    clippy::too_many_lines
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_api::net::{BoxFuture, HttpConfig, ProxyConfig, Purpose, StreamClient};
use bili23_domain::{CoreError, ErrorCode};
use bili23_download::cdn::{Candidate, FailureClass, HostHealth, Tier};
use bili23_download::fallback::{
    FallbackStage, ResolveStep, StreamResolver, download_with_fallback,
};
use bili23_download::fetch::{
    FetchConfig, FetchError, Fetcher, FileSpec, ProgressSink, ResumeState,
};
use bili23_download::integrity::md5_hex;
use bili23_download::limiter::RateLimiter;
use bili23_testkit::fake_cdn::{Behavior, FakeCdn};
use tokio_util::sync::CancellationToken;

const CHUNK: u64 = 64 * 1024;

fn data(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn client(purpose: Purpose) -> StreamClient {
    let mut cfg = HttpConfig::new(purpose, ProxyConfig::Disabled, "bili23-test");
    cfg.connect_timeout = Duration::from_secs(2);
    cfg.read_timeout = Duration::from_millis(800);
    if purpose == Purpose::Probe {
        cfg.total_timeout = Some(Duration::from_secs(2));
    }
    StreamClient::new(&cfg).unwrap()
}

fn fetcher() -> Fetcher {
    Fetcher::new(
        client(Purpose::Download),
        client(Purpose::Probe),
        Arc::new(HostHealth::default()),
        Arc::new(RateLimiter::new(None)),
    )
}

fn cfg() -> FetchConfig {
    FetchConfig {
        connections: 3,
        chunk_size: CHUNK,
        same_node_retries: 2,
        retry_backoff: Duration::from_millis(20),
        persist_interval: Duration::from_millis(50),
        probe_window: 4,
        write_buffer: 16 * 1024,
    }
}

#[derive(Default)]
struct Sink {
    progress: Mutex<HashMap<String, (u64, u64)>>,
    persisted: Mutex<HashMap<String, ResumeState>>,
}

impl ProgressSink for Sink {
    fn progress(&self, key: &str, done: u64, total: u64) {
        self.progress
            .lock()
            .unwrap()
            .insert(key.to_owned(), (done, total));
    }

    fn persist<'a>(
        &'a self,
        key: &'a str,
        state: &'a ResumeState,
    ) -> BoxFuture<'a, Result<(), CoreError>> {
        self.persisted
            .lock()
            .unwrap()
            .insert(key.to_owned(), state.clone());
        Box::pin(async { Ok(()) })
    }
}

fn spec(dir: &std::path::Path, cdn: &FakeCdn, object: &str, nodes: &[(&str, Tier)]) -> FileSpec {
    FileSpec {
        key: "video".into(),
        part_path: dir.join(format!("{object}.part")),
        candidates: nodes
            .iter()
            .map(|(n, t)| Candidate::new(cdn.url(n, object), *t))
            .collect(),
        headers: vec![("Referer".into(), "https://www.bilibili.com".into())],
    }
}

fn nodes_of(e: &CoreError) -> Vec<(String, String, String)> {
    e.context["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["host"].as_str().unwrap().to_owned(),
                n["class"].as_str().unwrap().to_owned(),
                n["reason"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn multi_chunk_download_with_md5() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(3 * CHUNK as usize + 12_345, 1);
    cdn.put("v.m4s", body.clone(), Some(md5_hex(&body).to_uppercase()));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "v.m4s", &[("a", Tier::Original)]);
    let sink = Arc::new(Sink::default());
    let out = fetcher()
        .fetch_file(&s, None, sink.clone(), &cfg(), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.size, body.len() as u64);
    assert!(out.md5_verified);
    assert_eq!(out.winner_tier, Tier::Original);
    assert_eq!(out.winner_host, cdn.host("a"));
    let (done, total) = sink.progress.lock().unwrap()["video"];
    assert_eq!((done, total), (body.len() as u64, body.len() as u64));
    let persisted = sink.persisted.lock().unwrap()["video"].clone();
    assert_eq!(persisted.done(), body.len() as u64);
    assert_eq!(persisted.written.len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn resume_only_fetches_missing_bytes() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(4 * CHUNK as usize, 2);
    cdn.put("v.m4s", body.clone(), Some(md5_hex(&body)));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "v.m4s", &[("a", Tier::Original)]);
    // 已经写好前两片和第三片的一半；其余位置故意填错，以确认真的被重写
    let mut part = vec![0xEE; body.len()];
    let half = CHUNK as usize / 2;
    part[..2 * CHUNK as usize + half].copy_from_slice(&body[..2 * CHUNK as usize + half]);
    std::fs::write(&s.part_path, &part).unwrap();
    let resume = ResumeState {
        size: body.len() as u64,
        etag: Some(md5_hex(&body)),
        chunk_size: CHUNK,
        written: vec![CHUNK, CHUNK, half as u64, 0],
    };
    let sink = Arc::new(Sink::default());
    let mut c = cfg();
    c.connections = 1;
    fetcher()
        .fetch_file(
            &s,
            Some(resume),
            sink.clone(),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    // 探测 1 次（HEAD）+ 第三片后半 + 第四片
    assert_eq!(cdn.hits("a"), 3);

    // 续传状态与服务端不符（大小变了）时从头下载
    let other = data(CHUNK as usize + 5, 3);
    cdn.put("v.m4s", other.clone(), None);
    let stale = sink.persisted.lock().unwrap()["video"].clone();
    fetcher()
        .fetch_file(&s, Some(stale), sink, &c, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), other);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_returns_cancelled_and_persists() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(2 * CHUNK as usize, 4);
    cdn.put("v.m4s", body.clone(), None);
    cdn.set("a", "v.m4s", Behavior::Slow(64 * 1024));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "v.m4s", &[("a", Tier::Original)]);
    let sink = Arc::new(Sink::default());
    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        c2.cancel();
    });
    let t = Instant::now();
    let err = fetcher()
        .fetch_file(&s, None, sink.clone(), &cfg(), &cancel)
        .await
        .unwrap_err();
    assert_eq!(err, FetchError::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(3));
    let st = sink.persisted.lock().unwrap()["video"].clone();
    assert!(st.done() > 0 && st.done() < body.len() as u64, "{st:?}");
}

/// R6 用例 A：原始地址与前两个镜像对这个对象返回 403，最后一个镜像（原海外列表）返回 206 → 成功；
/// 403 不计入节点健康度。地区已取消（D22），跨地区的兜底由合并后的镜像表承担。
#[tokio::test(flavor = "multi_thread")]
async fn r6_case_a_mirror_wins_and_object_failures_do_not_cool_nodes() {
    let cdn = FakeCdn::start(&["orig", "cn1", "cn2", "ov1"]).await;
    let body = data(2 * CHUNK as usize + 7, 5);
    cdn.put("x.m4s", body.clone(), Some(md5_hex(&body)));
    for n in ["orig", "cn1", "cn2"] {
        cdn.set(n, "x.m4s", Behavior::Status(403));
    }
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x.m4s",
        &[
            ("orig", Tier::Original),
            ("cn1", Tier::Mirror),
            ("cn2", Tier::Mirror),
            ("ov1", Tier::Mirror),
        ],
    );
    let f = fetcher();
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_tier, Tier::Mirror);
    assert_eq!(out.winner_host, cdn.host("ov1"));
    assert_eq!(out.failures.len(), 3);
    assert!(
        out.failures
            .iter()
            .all(|f| f.class == FailureClass::Object && f.reason == "http 403")
    );
    for n in ["orig", "cn1", "cn2"] {
        assert!(!f.health().is_cooling(&cdn.host(n)));
    }
}

/// 2.x #569（Discussion #561）：节点对 HEAD 回 567、对 Range GET 回 206。探测只发 Range GET，这个节点可用、
/// 不计入健康度；原始地址成功时不探测镜像层。
#[tokio::test(flavor = "multi_thread")]
async fn issue_569_probe_uses_range_get_only() {
    let cdn = FakeCdn::start(&["cosov", "mirror"]).await;
    let body = data(2 * CHUNK as usize + 3, 21);
    cdn.put("x.m4s", body.clone(), Some(md5_hex(&body)));
    cdn.set("cosov", "x.m4s", Behavior::HeadStatus(567));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x.m4s",
        &[("cosov", Tier::Original), ("mirror", Tier::Mirror)],
    );
    let f = fetcher();
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_host, cdn.host("cosov"));
    assert_eq!(out.winner_tier, Tier::Original);
    assert!(out.failures.is_empty(), "{:?}", out.failures);
    assert_eq!(cdn.heads("cosov"), 0);
    assert_eq!(cdn.hits("mirror"), 0);
    assert!(!f.health().is_cooling(&cdn.host("cosov")));
}

/// 2.x #569：一次探测内，节点回了错误码只跳过同节点同层的候选；节点不通时两层都跳过；
/// 镜像地址收到的错误状态码按对象级处理，不计入健康度，原始地址的 5xx 照常计入。
#[tokio::test(flavor = "multi_thread")]
async fn probe_skips_same_host_and_mirror_rejections_do_not_cool() {
    use bili23_download::probe::{ProbeOutcome, probe};
    let cdn = FakeCdn::start(&["a", "m", "h", "ok"]).await;
    for o in ["x", "y"] {
        cdn.put(o, data(5000, 22), None);
    }
    cdn.set("a", "x", Behavior::Status(503));
    cdn.set("m", "x", Behavior::Status(567));
    cdn.set("h", "x", Behavior::Hang);
    let c = |n: &str, o: &str, t| Candidate::new(cdn.url(n, o), t);
    let cands = vec![
        c("a", "x", Tier::Original),
        c("a", "y", Tier::Original), // 跳过：a 的原始地址已被拒
        c("h", "x", Tier::Original),
        c("m", "x", Tier::Mirror),
        c("m", "y", Tier::Mirror), // 跳过：m 的镜像地址已被拒
        c("h", "y", Tier::Mirror), // 跳过：h 不通
        c("a", "z", Tier::Mirror), // 不跳过：a 拒的是原始地址；对象不存在 → 404
        c("ok", "x", Tier::Mirror),
    ];
    let health = HostHealth::new(1, Duration::from_secs(180));
    let outcome = probe(
        &client(Purpose::Probe),
        &cands,
        &[],
        &health,
        1,
        &CancellationToken::new(),
    )
    .await;
    let ProbeOutcome::Found(ok, failures) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(ok.index, 7);
    let got: Vec<(String, Tier, FailureClass, String)> = failures
        .into_iter()
        .map(|f| (f.host, f.tier, f.class, f.reason))
        .collect();
    assert_eq!(
        got,
        [
            (
                cdn.host("a"),
                Tier::Original,
                FailureClass::Node,
                "http 503".to_owned()
            ),
            (
                cdn.host("h"),
                Tier::Original,
                FailureClass::Node,
                "timeout".to_owned()
            ),
            (
                cdn.host("m"),
                Tier::Mirror,
                FailureClass::Object,
                "http 567".to_owned()
            ),
            (
                cdn.host("a"),
                Tier::Mirror,
                FailureClass::Object,
                "http 404".to_owned()
            ),
        ]
    );
    assert_eq!(cdn.hits("a"), 2);
    assert_eq!(cdn.hits("m"), 1);
    assert_eq!(cdn.hits("h"), 1);
    assert!(health.is_cooling(&cdn.host("a")));
    assert!(health.is_cooling(&cdn.host("h")));
    assert!(!health.is_cooling(&cdn.host("m")));
}

/// R6 用例 B：全部返回 403 → `DL_ALL_CDN_FAILED`，列出全部节点（不截断），耗时有上限。
#[tokio::test(flavor = "multi_thread")]
async fn r6_case_b_all_fail_lists_every_node() {
    let names: Vec<String> = (0..10).map(|i| format!("n{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let cdn = FakeCdn::start(&refs).await;
    cdn.put("x.m4s", data(1000, 6), None);
    for n in &refs {
        cdn.set(n, "x.m4s", Behavior::Status(403));
    }
    let dir = tempfile::tempdir().unwrap();
    let nodes: Vec<(&str, Tier)> = refs.iter().map(|n| (*n, Tier::Mirror)).collect();
    let s = spec(dir.path(), &cdn, "x.m4s", &nodes);
    let t = Instant::now();
    let err = fetcher()
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(t.elapsed() < Duration::from_secs(5));
    let FetchError::Failed(e) = err else { panic!() };
    assert_eq!(e.code, ErrorCode::DlAllCdnFailed);
    assert!(e.retryable);
    let nodes = nodes_of(&e);
    assert_eq!(nodes.len(), 10);
    // 诊断中只有主机，不含路径与查询串（鉴权参数）
    assert!(
        nodes
            .iter()
            .all(|(h, c, r)| !h.contains('/') && c == "object" && r == "http 403")
    );
    assert!(!e.to_string().contains("x.m4s"));
}

/// R6 用例 C：200 / 206 但没有 Content-Type → 判为可下载。HTML 劫持页 → 对象级失败，换节点。
#[tokio::test(flavor = "multi_thread")]
async fn r6_case_c_missing_content_type_is_fine_but_html_is_not() {
    let cdn = FakeCdn::start(&["html", "plain"]).await;
    let body = data(CHUNK as usize * 2, 7);
    cdn.put("x.m4s", body.clone(), None);
    cdn.set("html", "x.m4s", Behavior::Html);
    cdn.set("plain", "x.m4s", Behavior::NoContentType);
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x.m4s",
        &[("html", Tier::Original), ("plain", Tier::Original)],
    );
    let out = fetcher()
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_host, cdn.host("plain"));
    assert!(!out.md5_verified);
    assert!(
        out.failures
            .iter()
            .any(|f| f.class == FailureClass::Object && f.reason == "content-type")
    );
}

/// R6 用例 D：预览链路（`media.stream_options` 估算大小）用同一个探测函数，行为与 A～C 一致。
#[tokio::test(flavor = "multi_thread")]
async fn r6_case_d_probe_matches_download_rules() {
    use bili23_download::probe::{ProbeOutcome, probe, probe_one};
    let cdn = FakeCdn::start(&["denied", "html", "noct", "ok"]).await;
    let body = data(5000, 8);
    cdn.put("x", body, Some("abc".into()));
    cdn.set("denied", "x", Behavior::Status(403));
    cdn.set("html", "x", Behavior::Html);
    cdn.set("noct", "x", Behavior::NoContentType);
    let probe_client = client(Purpose::Probe);
    assert_eq!(
        probe_one(&probe_client, &cdn.url("denied", "x"), &[]).await,
        Err((FailureClass::Object, "http 403".into()))
    );
    assert_eq!(
        probe_one(&probe_client, &cdn.url("html", "x"), &[]).await,
        Err((FailureClass::Object, "content-type".into()))
    );
    assert_eq!(
        probe_one(&probe_client, &cdn.url("noct", "x"), &[]).await,
        Ok((5000, Some("abc".into())))
    );
    assert_eq!(
        probe_one(&probe_client, &cdn.url("ok", "missing"), &[]).await,
        Err((FailureClass::Object, "http 404".into()))
    );
    let cands = vec![
        Candidate::new(cdn.url("denied", "x"), Tier::Original),
        Candidate::new(cdn.url("html", "x"), Tier::Mirror),
        Candidate::new(cdn.url("ok", "x"), Tier::Mirror),
    ];
    let health = HostHealth::default();
    match probe(
        &probe_client,
        &cands,
        &[],
        &health,
        2,
        &CancellationToken::new(),
    )
    .await
    {
        ProbeOutcome::Found(ok, failures) => {
            assert_eq!(ok.index, 2);
            assert_eq!(failures.len(), 2);
        }
        other => panic!("{other:?}"),
    }
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        probe(&probe_client, &cands, &[], &health, 2, &cancel).await,
        ProbeOutcome::Cancelled
    );
}

/// 节点给的区间与请求不符（#449）、或忽略 Range：不写入，换节点；内容最终正确。
/// 区间不符的节点在探测（`Range: bytes=0-0`）时就会被发现（`size invalid`），忽略 Range 的节点到分片时才发现。
#[tokio::test(flavor = "multi_thread")]
async fn wrong_range_and_ignored_range_switch_nodes() {
    for bad in [Behavior::WrongRange, Behavior::IgnoreRange] {
        let cdn = FakeCdn::start(&["bad", "good"]).await;
        let body = data(3 * CHUNK as usize, 9);
        cdn.put("x", body.clone(), Some(md5_hex(&body)));
        cdn.set("bad", "x", bad.clone());
        let dir = tempfile::tempdir().unwrap();
        let s = spec(
            dir.path(),
            &cdn,
            "x",
            &[("bad", Tier::Original), ("good", Tier::Mirror)],
        );
        let out = fetcher()
            .fetch_file(
                &s,
                None,
                Arc::new(Sink::default()),
                &cfg(),
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(std::fs::read(&s.part_path).unwrap(), body, "{bad:?}");
        assert!(out.md5_verified);
        assert!(
            out.failures.iter().any(|f| f.class == FailureClass::Object
                && (f.reason.starts_with("range") || f.reason == "size invalid")),
            "{bad:?}: {:?}",
            out.failures
        );
    }
}

/// 正文发一半断开：保留已写部分，从断点继续（同一节点也可以继续用）。
#[tokio::test(flavor = "multi_thread")]
async fn dropped_connection_resumes_from_offset() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(2 * CHUNK as usize, 10);
    cdn.put("x", body.clone(), Some(md5_hex(&body)));
    // 探测（HEAD）也算一次请求，所以前 3 次请求中有 2 次分片请求会在 1000 字节处断开
    cdn.set_times("a", "x", Behavior::DropAfter(1000), Some(3));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "x", &[("a", Tier::Original)]);
    let mut c = cfg();
    c.connections = 1;
    let out = fetcher()
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert!(out.md5_verified);
    assert!(
        out.failures
            .iter()
            .any(|f| f.reason == "short read" || f.reason == "connect")
    );
}

/// 内容损坏：MD5 不符时整文件重下一次；仍不符报 `DL_INTEGRITY`。
#[tokio::test(flavor = "multi_thread")]
async fn md5_mismatch_redownloads_once_then_fails() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(2 * CHUNK as usize, 11);
    cdn.put("x", body.clone(), Some(md5_hex(&body)));
    // 只有第一轮的 2 个分片请求损坏（HEAD 不带正文，第 1 次请求是 HEAD）
    cdn.set_times("a", "x", Behavior::Corrupt, Some(3));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "x", &[("a", Tier::Original)]);
    let mut c = cfg();
    c.connections = 1;
    let out = fetcher()
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(out.md5_verified);
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);

    cdn.set("a", "x", Behavior::Corrupt);
    let err = fetcher()
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
    let FetchError::Failed(e) = err else { panic!() };
    assert_eq!(e.code, ErrorCode::DlIntegrity);
}

/// 读停滞：超时后换节点，并计入节点健康度。
#[tokio::test(flavor = "multi_thread")]
async fn stalled_node_times_out_and_is_counted() {
    let cdn = FakeCdn::start(&["slow", "good"]).await;
    let body = data(2 * CHUNK as usize, 12);
    cdn.put("x", body.clone(), None);
    // 探测放过，之后的分片请求一直不响应
    cdn.set_window("slow", "x", Behavior::Hang, 1, None);
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x",
        &[("slow", Tier::Original), ("good", Tier::Mirror)],
    );
    let f = fetcher();
    let mut c = cfg();
    c.connections = 1;
    let t = Instant::now();
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_host, cdn.host("good"));
    assert!(
        out.failures.iter().any(|f| f.host == cdn.host("slow")
            && f.class == FailureClass::Node
            && f.reason == "timeout"),
        "{:?}",
        out.failures
    );
}

/// 503 先在同一节点退避重试；恢复后不算节点失败，也不换节点。重试次数用完才按节点级失败换节点。
#[tokio::test(flavor = "multi_thread")]
async fn transient_5xx_is_retried_on_same_node() {
    let cdn = FakeCdn::start(&["flaky", "backup"]).await;
    let body = data(CHUNK as usize, 13);
    cdn.put("x", body.clone(), None);
    cdn.set_window("flaky", "x", Behavior::Status(503), 1, Some(2));
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x",
        &[("flaky", Tier::Original), ("backup", Tier::Mirror)],
    );
    let f = fetcher();
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_host, cdn.host("flaky"));
    assert!(out.failures.is_empty(), "{:?}", out.failures);
    // 原始地址探测成功，镜像层不发请求（层间闸门，2.x #569）
    assert_eq!(cdn.hits("backup"), 0);

    // 一直 503：重试 2 次后换到 backup，flaky 记一次节点级失败
    cdn.set_window("flaky", "x", Behavior::Status(503), 1, None);
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out.winner_host, cdn.host("backup"));
    assert!(
        out.failures
            .iter()
            .any(|f| f.class == FailureClass::Node && f.reason == "http 503")
    );
}

/// 镜像地址在分片下载时一直收到 5xx：同一节点重试用完后只排除这个候选（对象级），不计入健康度（2.x #569）。
#[tokio::test(flavor = "multi_thread")]
async fn mirror_5xx_during_download_is_object_level() {
    let cdn = FakeCdn::start(&["m1", "m2"]).await;
    let body = data(CHUNK as usize, 23);
    cdn.put("x", body.clone(), None);
    // 探测放过，之后的分片请求一直 503
    cdn.set_window("m1", "x", Behavior::Status(503), 1, None);
    let dir = tempfile::tempdir().unwrap();
    let s = spec(
        dir.path(),
        &cdn,
        "x",
        &[("m1", Tier::Mirror), ("m2", Tier::Mirror)],
    );
    let f = Fetcher::new(
        client(Purpose::Download),
        client(Purpose::Probe),
        Arc::new(HostHealth::new(1, Duration::from_secs(180))),
        Arc::new(RateLimiter::new(None)),
    );
    let out = f
        .fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &cfg(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    assert_eq!(out.winner_host, cdn.host("m2"));
    assert!(
        out.failures.iter().any(|x| x.host == cdn.host("m1")
            && x.class == FailureClass::Object
            && x.reason == "http 503"),
        "{:?}",
        out.failures
    );
    assert!(!f.health().is_cooling(&cdn.host("m1")));
}

/// 限速生效（每秒 256 KiB，下 512 KiB 至少约 1 秒）。
#[tokio::test(flavor = "multi_thread")]
async fn rate_limit_applies() {
    let cdn = FakeCdn::start(&["a"]).await;
    let body = data(512 * 1024, 17);
    cdn.put("x", body.clone(), None);
    let dir = tempfile::tempdir().unwrap();
    let s = spec(dir.path(), &cdn, "x", &[("a", Tier::Original)]);
    let f = Fetcher::new(
        client(Purpose::Download),
        client(Purpose::Probe),
        Arc::new(HostHealth::default()),
        Arc::new(RateLimiter::new(Some(256.0 * 1024.0))),
    );
    let t = Instant::now();
    f.fetch_file(
        &s,
        None,
        Arc::new(Sink::default()),
        &cfg(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(
        t.elapsed() >= Duration::from_millis(900),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
}

struct Script {
    /// 每一步返回的（节点, 对象）；None 表示这一步没有选项
    steps: Mutex<HashMap<String, Option<Vec<(String, String)>>>>,
    cdn: FakeCdn,
    dir: std::path::PathBuf,
    calls: Mutex<Vec<String>>,
}

fn step_key(step: ResolveStep) -> String {
    match step {
        ResolveStep::Initial => "initial".into(),
        ResolveStep::Refetch => "refetch".into(),
        ResolveStep::OtherCodec(n) => format!("codec{n}"),
    }
}

impl StreamResolver for Script {
    fn resolve(
        &self,
        step: ResolveStep,
    ) -> BoxFuture<'_, Result<Option<Vec<FileSpec>>, CoreError>> {
        let key = step_key(step);
        self.calls.lock().unwrap().push(key.clone());
        let entry = self.steps.lock().unwrap().get(&key).cloned().flatten();
        Box::pin(async move {
            Ok(entry.map(|files| {
                files
                    .into_iter()
                    .map(|(node, object)| FileSpec {
                        key: if object.starts_with('a') {
                            "audio".into()
                        } else {
                            "video".into()
                        },
                        part_path: self.dir.join(format!("{object}.part")),
                        candidates: vec![Candidate::new(
                            self.cdn.url(&node, &object),
                            Tier::Mirror,
                        )],
                        headers: vec![],
                    })
                    .collect()
            }))
        })
    }
}

/// 回退链：首次取流的节点都不可用 → 重新取流成功；音频在第一步已完成，不重下。
/// 再一种情况：重新取流也失败 → 换编码成功；全部失败时错误中带每一步的诊断。
#[tokio::test(flavor = "multi_thread")]
async fn fallback_chain_refetch_and_other_codec() {
    let cdn = FakeCdn::start(&["dead", "live"]).await;
    let v = data(CHUNK as usize + 3, 14);
    let a = data(1000, 15);
    let hevc = data(2000, 16);
    for (name, body) in [("v_avc", &v), ("a_aac", &a), ("v_hevc", &hevc)] {
        cdn.put(name, body.clone(), Some(md5_hex(body)));
    }
    cdn.set("dead", "v_avc", Behavior::Status(404));
    let dir = tempfile::tempdir().unwrap();
    let pair = |n: &str, o: &str| (n.to_owned(), o.to_owned());

    let script = Script {
        steps: Mutex::new(HashMap::from([
            (
                "initial".into(),
                Some(vec![pair("live", "a_aac"), pair("dead", "v_avc")]),
            ),
            (
                "refetch".into(),
                Some(vec![pair("live", "a_aac"), pair("live", "v_avc")]),
            ),
        ])),
        cdn: cdn.clone(),
        dir: dir.path().to_path_buf(),
        calls: Mutex::new(vec![]),
    };
    let f = fetcher();
    let before = cdn.hits("live");
    let out = download_with_fallback(
        &f,
        &script,
        HashMap::new(),
        Arc::new(Sink::default()),
        &cfg(),
        true,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(out.stage, FallbackStage::Refetch);
    assert_eq!(out.step, ResolveStep::Refetch);
    assert_eq!(out.files.len(), 2);
    assert_eq!(std::fs::read(dir.path().join("v_avc.part")).unwrap(), v);
    // 音频只下了一次：HEAD + 1 个分片；视频在 refetch 中：HEAD + 2 个分片
    assert_eq!(cdn.hits("live") - before, 2 + 3);

    // 重新取流仍然失败 → 换编码
    cdn.set("live", "v_avc", Behavior::Status(403));
    let script = Script {
        steps: Mutex::new(HashMap::from([
            ("initial".into(), Some(vec![pair("dead", "v_avc")])),
            ("refetch".into(), Some(vec![pair("live", "v_avc")])),
            ("codec1".into(), Some(vec![pair("live", "v_hevc")])),
        ])),
        cdn: cdn.clone(),
        dir: dir.path().to_path_buf(),
        calls: Mutex::new(vec![]),
    };
    let out = download_with_fallback(
        &f,
        &script,
        HashMap::new(),
        Arc::new(Sink::default()),
        &cfg(),
        true,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(out.stage, FallbackStage::OtherCodec);
    assert_eq!(std::fs::read(dir.path().join("v_hevc.part")).unwrap(), hevc);

    // 不允许换编码，或者没有其他编码：每一步的诊断都在错误中
    for (other_codec, expected_calls) in [
        (false, vec!["initial", "refetch"]),
        (true, vec!["initial", "refetch", "codec1"]),
    ] {
        let script = Script {
            steps: Mutex::new(HashMap::from([
                ("initial".into(), Some(vec![pair("dead", "v_avc")])),
                ("refetch".into(), Some(vec![pair("live", "v_avc")])),
                ("codec1".into(), None),
            ])),
            cdn: cdn.clone(),
            dir: dir.path().to_path_buf(),
            calls: Mutex::new(vec![]),
        };
        let err = download_with_fallback(
            &f,
            &script,
            HashMap::new(),
            Arc::new(Sink::default()),
            &cfg(),
            other_codec,
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
        let FetchError::Failed(e) = err else { panic!() };
        assert_eq!(e.code, ErrorCode::DlAllCdnFailed);
        let stages = e.context["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0]["step"], "initial");
        assert_eq!(stages[1]["step"], "refetch");
        assert_eq!(stages[1]["nodes"][0]["reason"], "http 403");
        assert_eq!(*script.calls.lock().unwrap(), expected_calls);
    }
}

/// #509 的另一半（下载侧）：大量分片请求、以及停滞后被放弃的请求，都不会让连接一直占着。
/// 丢弃下载器后，假 CDN 一侧的连接全部关闭。
#[tokio::test(flavor = "multi_thread")]
async fn connections_are_released() {
    let cdn = FakeCdn::start(&["a", "hang"]).await;
    let body = data(8 * 1024, 18);
    cdn.put("x", body.clone(), None);
    let dir = tempfile::tempdir().unwrap();
    let mut c = cfg();
    c.chunk_size = 64; // 每个文件 128 个分片
    {
        let f = fetcher();
        for i in 0..8 {
            let mut s = spec(dir.path(), &cdn, "x", &[("a", Tier::Original)]);
            s.part_path = dir.path().join(format!("x{i}.part"));
            f.fetch_file(
                &s,
                None,
                Arc::new(Sink::default()),
                &c,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
            assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
        }
        assert!(cdn.hits("a") > 1000);
        // 停滞的节点：探测放过，分片请求不响应，读超时后放弃并换节点
        cdn.set_window("hang", "x", Behavior::Hang, 1, None);
        let mut s = spec(
            dir.path(),
            &cdn,
            "x",
            &[("hang", Tier::Original), ("a", Tier::Mirror)],
        );
        s.part_path = dir.path().join("hang.part");
        f.fetch_file(
            &s,
            None,
            Arc::new(Sink::default()),
            &c,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&s.part_path).unwrap(), body);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while cdn.open_connections() > 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(cdn.open_connections(), 0);
}
