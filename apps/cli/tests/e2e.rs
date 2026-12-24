//! CLI 端到端（P4 清单第 8 项；Plan 8.1 P4"端到端全绿"）：进程内运行命令层，回放录制的接口响应、取流地址改写到假 CDN，
//! 用随包 / 系统 FFmpeg 合并，入库；覆盖查重的跳过 / 两份都留 / 覆盖，以及各退出码。不访问外网。
//!
//! 需要本地录制（`fixtures/api/anon`，ADR-009）与 FFmpeg（`BILI23_FFMPEG_DIR` 或系统 PATH）；
//! 缺少时跳过，`BILI23_REQUIRE_FIXTURES=1` / `BILI23_REQUIRE_FFMPEG=1` 时改为失败（`cargo xtask pre-release`）。

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bili23_api::net::{BoxFuture, Payload, Transport, TransportError, WireRequest, WireResponse};
use bili23_api::replay::ReplayTransport;
use bili23_domain::{ErrorCode, TaskState};
use bili23_testkit::fake_cdn::{Behavior, FakeCdn};
use common::Harness;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const URL: &str = "https://www.bilibili.com/video/BV1GJ411x7h7";
const MULTI_P: &str = "https://www.bilibili.com/video/BV1HW1MzZERS";
const CONFIG: &str = "[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n\
    [download]\ncdn_mirrors = []\nauto_retry_max_attempts = 0\n";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 回放解析请求；取流请求返回一份录制的 DASH 响应，地址改写到假 CDN（`bad_cids` 中的分P改写到不存在的对象）。
/// `fail` 让某个接口返回给定的错误。
struct Rewriting {
    replay: ReplayTransport,
    cdn: FakeCdn,
    playurl: Value,
    bad_cids: HashSet<String>,
    fail: Option<(&'static str, Fail)>,
}

#[derive(Clone, Copy)]
enum Fail {
    Http(u16),
    Code(i64),
    Connect,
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
                o.insert(k.into(), json!([cdn.url("b", object)]));
            }
        }
    }
}

fn playurl_for(base: &Value, cdn: &FakeCdn, video: &str, audio: &str) -> Value {
    let mut v = base.clone();
    let dash = &mut v["data"]["dash"];
    for s in dash["video"].as_array_mut().into_iter().flatten() {
        rewrite(s, cdn, video);
    }
    for s in dash["audio"].as_array_mut().into_iter().flatten() {
        rewrite(s, cdn, audio);
    }
    for key in ["dolby", "flac"] {
        if let Some(list) = dash[key]["audio"].as_array_mut() {
            for s in list {
                rewrite(s, cdn, audio);
            }
        }
    }
    v
}

impl Transport for Rewriting {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        Box::pin(async move {
            if let Some((path, f)) = self.fail
                && req.url.contains(path)
            {
                return match f {
                    Fail::Http(s) => Ok(WireResponse {
                        status: s,
                        headers: Vec::new(),
                        payload: Payload::Text(String::new()),
                    }),
                    Fail::Code(c) => Ok(WireResponse::ok(Payload::Json(
                        json!({"code": c, "message": "x"}),
                    ))),
                    Fail::Connect => Err(TransportError::new(
                        bili23_api::net::TransportErrorKind::Connect,
                        false,
                        "connection refused",
                    )),
                };
            }
            if req.url.contains("/x/player/wbi/playurl") {
                let cid = req
                    .query
                    .iter()
                    .find(|(k, _)| k == "cid")
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                let v = if self.bad_cids.contains(&cid) {
                    playurl_for(&self.playurl, &self.cdn, "missing.m4s", "missing.m4s")
                } else {
                    playurl_for(&self.playurl, &self.cdn, "v.m4s", "a.m4s")
                };
                return Ok(WireResponse::ok(Payload::Json(v)));
            }
            // 没有录制的请求（附加内容的接口、封面图片）按"资源不存在"作答，附加内容据此降级
            match self.replay.execute(req).await {
                Ok(r) => Ok(r),
                Err(_) => Ok(WireResponse::ok(Payload::Json(
                    json!({"code": -404, "message": "啥都木有"}),
                ))),
            }
        })
    }
}

fn recorded_playurl() -> Value {
    let dir = root().join("fixtures/api/anon/api.bilibili.com__x__player__wbi__playurl");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let rec: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    rec["response"]["value"].clone()
}

fn multi_p_cids() -> Vec<String> {
    let dir = root().join("fixtures/api/anon/api.bilibili.com__x__web-interface__wbi__view");
    for f in std::fs::read_dir(dir).unwrap() {
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(f.unwrap().path()).unwrap()).unwrap();
        let d = &v["response"]["value"]["data"];
        if d["bvid"] == "BV1HW1MzZERS" {
            return d["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["cid"].to_string())
                .collect();
        }
    }
    panic!("没有 BV1HW1MzZERS 的录制");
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

async fn cdn() -> FakeCdn {
    let inputs = root().join("fixtures/ffmpeg-inputs");
    let cdn = FakeCdn::start(&["a", "b"]).await;
    cdn.put(
        "v.m4s",
        std::fs::read(inputs.join("v_avc.m4s")).unwrap(),
        None,
    );
    cdn.put(
        "a.m4s",
        std::fs::read(inputs.join("a_aac.m4s")).unwrap(),
        None,
    );
    cdn
}

fn transport(
    cdn: &FakeCdn,
    bad_cids: HashSet<String>,
    fail: Option<(&'static str, Fail)>,
) -> Arc<dyn Transport> {
    Arc::new(Rewriting {
        replay: ReplayTransport::open(&root().join("fixtures/api/anon")).unwrap(),
        cdn: cdn.clone(),
        playurl: recorded_playurl(),
        bad_cids,
        fail,
    })
}

fn mp4s(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "mp4") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn states(result: &Value) -> Vec<String> {
    result["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["state"].as_str().unwrap().to_owned())
        .collect()
}

/// 下载 → 合并 → 入库 → 查重（跳过 9 / 两份都留 / 覆盖），并核对 App 与 CLI 两条路径的结果一致（P4-02）。
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 一条完整的端到端流程
async fn download_dedup_and_contracts() {
    bili23_testkit::require_fixtures!("api/anon");
    if !ffmpeg_available() {
        eprintln!("跳过：没有 FFmpeg");
        return;
    }
    let cdn = cdn().await;
    let tmp = tempfile::tempdir().unwrap();
    let h = Harness::new(
        &tmp.path().join("data"),
        CONFIG,
        Some(transport(&cdn, HashSet::new(), None)),
    );
    let out = tmp.path().join("out");
    let out_s = out.to_string_lossy().into_owned();

    // 人类可读的 parse：来源一行（中文类别），条目一行（来源内的序号、时长、来源键）
    let o = h.run(&["parse", URL]).await;
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("[投稿]"), "{}", o.stdout);
    assert!(o.stdout.contains("UP 主："), "{}", o.stdout);
    let line = o.stdout.lines().find(|l| l.contains("bili:ugc:")).unwrap();
    assert!(line.trim_start().starts_with("1. "), "{line}");
    assert!(line.contains(':'), "时长：{line}");

    // dry-run 只列出条目
    let o = h
        .run(&["--json", "download", URL, "-o", &out_s, "--dry-run"])
        .await;
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.result().as_array().unwrap().len(), 1);
    assert_eq!(o.result()[0]["order"], 1);
    assert!(mp4s(&out).is_empty());

    // 第一次：下载、合并、入库
    let o = h.run(&["--json", "download", URL, "-o", &out_s]).await;
    assert_eq!(o.code, 0, "{}\n{}", o.stdout, o.stderr);
    let r = o.result();
    assert_eq!(states(&r), ["completed"], "{r}");
    // `--json` 输出的契约快照（ID 与路径规范化）
    let mut norm = r.clone();
    norm["tasks"][0]["id"] = json!("<task_id>");
    norm["tasks"][0]["final_path"] = json!("<final_path>");
    insta::assert_json_snapshot!("download_result", norm);
    let key = r["tasks"][0]["source_key"].as_str().unwrap().to_owned();
    let task_id = r["tasks"][0]["id"].as_str().unwrap().to_owned();
    let files = mp4s(&out);
    assert_eq!(files.len(), 1);
    let first = files[0].clone();

    // 入库；App 与 CLI 两条路径的结果一致（P4-02）
    let o = h.run(&["--json", "library", "lookup", &key]).await;
    assert_eq!(o.code, 0);
    assert_eq!(o.result()[0]["status"], "complete");
    let cli_task = h.run(&["--json", "task", "get", &task_id]).await.result();
    let cli_cfg = h
        .run(&["--json", "config", "get", "download"])
        .await
        .result();
    {
        let app = h.app();
        let lookup = app.library_lookup(vec![key.clone()]).await.unwrap();
        assert_eq!(serde_json::to_value(&lookup).unwrap(), o.result());
        let t = app
            .task_get(task_id.parse().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(serde_json::to_value(&t).unwrap(), cli_task);
        assert_eq!(app.config_get(Some("download")).await.unwrap(), cli_cfg);
        app.shutdown(Duration::from_secs(2)).await;
    }

    // 第二次：库中已有、非交互 → 跳过，退出码 9（W21-a）
    let o = h
        .run(&["--json", "--non-interactive", "download", URL, "-o", &out_s])
        .await;
    assert_eq!(o.code, 9, "{}\n{}", o.stdout, o.stderr);
    let r = o.result();
    assert_eq!(states(&r), ["skipped"], "{r}");
    assert_eq!(r["tasks"][0]["detail"]["kind"], "exists");
    // 跳过时告诉用户已有的文件在哪里（B13：查重不分输出目录）
    let first_name = first.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        r["tasks"][0]["existing"]
            .as_str()
            .is_some_and(|p| p.ends_with(&first_name)),
        "{r}"
    );
    assert_eq!(mp4s(&out).len(), 1);
    // 人类可读：跳过的只列一次（连同已有文件的位置），汇总在标准输出中按顺序出现，退出码 9（复测反馈）
    let o = h
        .run(&["--non-interactive", "download", URL, "-o", &out_s])
        .await;
    assert_eq!(
        o.code, 9,
        "{}
{}",
        o.stdout, o.stderr
    );
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(
        all.lines().filter(|l| l.starts_with("已跳过")).count(),
        1,
        "{all}"
    );
    let skipped = o.stdout.find("已跳过").unwrap();
    let total = o.stdout.find("共 1 个任务").unwrap();
    assert!(skipped < total, "{}", o.stdout);
    assert!(o.stdout.contains("已有："), "{}", o.stdout);

    // 两份都留：另存为 `(1)`，不覆盖（D4）
    let o = h
        .run(&[
            "--json",
            "download",
            URL,
            "-o",
            &out_s,
            "--on-exists",
            "download_anyway",
        ])
        .await;
    assert_eq!(o.code, 0, "{}\n{}", o.stdout, o.stderr);
    let files = mp4s(&out);
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().any(|p| p.to_string_lossy().contains(" (1)")));

    // 覆盖：相同变体的旧文件进（假的）回收站，新文件用原来的名字
    let o = h
        .run(&[
            "--json",
            "download",
            URL,
            "-o",
            &out_s,
            "--on-exists",
            "overwrite",
        ])
        .await;
    assert_eq!(o.code, 0, "{}\n{}", o.stdout, o.stderr);
    let trashed = h.trash.0.lock().unwrap().clone();
    assert!(trashed.iter().any(|p| p == &first), "{trashed:?}");
    let files = mp4s(&out);
    assert_eq!(files, std::slice::from_ref(&first), "{files:?}");
    // 结果中的最终路径是实际写出的文件（原来的名字），不是取流时预留的 `名字 (1)`（B8）
    assert_eq!(
        o.result()["tasks"][0]["final_path"].as_str(),
        Some(first.with_extension("").to_string_lossy().as_ref()),
        "{}",
        o.stdout
    );
    let o = h.run(&["--json", "library", "item", &key]).await;
    assert_eq!(
        o.result()["variants"].as_array().unwrap().len(),
        1,
        "{}",
        o.stdout
    );

    // 任务列表与 JSON Lines
    let o = h.run(&["--json", "task", "list"]).await;
    assert_eq!(
        o.result()["items"].as_array().map(Vec::len),
        Some(5),
        "{}
{}",
        o.stdout,
        o.stderr
    );
    let o = h
        .run(&[
            "--jsonl",
            "--non-interactive",
            "download",
            URL,
            "-o",
            &out_s,
        ])
        .await;
    assert_eq!(o.code, 9);
    let lines: Vec<Value> = o
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(lines.len() > 2);
    assert!(
        lines[..lines.len() - 1]
            .iter()
            .all(|e| e["kind"].is_string() && e["seq"].is_u64())
    );
    assert_eq!(lines.last().unwrap()["schema_version"], 1);
    // 人类可读的输出
    let o = h.run(&["library", "lookup", &key]).await;
    assert!(o.stdout.contains("complete"), "{}", o.stdout);
}

/// 批量中部分失败（6）、全部失败且同一类错误（用那个错误的退出码）；失败之后的复用、替换、预检与只下载附加内容。
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 同一个失败场景上的连续几步，按顺序写更好读
async fn partial_and_total_failures() {
    bili23_testkit::require_fixtures!("api/anon");
    if !ffmpeg_available() {
        return;
    }
    let cdn = cdn().await;
    let cids = multi_p_cids();
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let out_s = out.to_string_lossy().into_owned();
    let bad: HashSet<String> = std::iter::once(cids[1].clone()).collect();
    let h = Harness::new(
        &tmp.path().join("data"),
        CONFIG,
        Some(transport(&cdn, bad, None)),
    );
    let o = h
        .run(&[
            "--json", "download", MULTI_P, "-o", &out_s, "--select", "1-2",
        ])
        .await;
    assert_eq!(o.code, 6, "{}\n{}", o.stdout, o.stderr);
    let mut st = states(&o.result());
    st.sort();
    assert_eq!(st, ["completed", "failed"]);

    // 有任务被拒绝时也只输出一个 JSON 文档，被拒绝的算失败
    let tasks = o.result()["tasks"].clone();
    let id_of = |tasks: &Value, state: &str| -> String {
        let t = tasks.as_array().unwrap().iter();
        let t = t.clone().find(|t| t["state"] == state).unwrap();
        t["id"].as_str().unwrap().to_owned()
    };
    let (done, failed) = (id_of(&tasks, "completed"), id_of(&tasks, "failed"));
    for cmd in ["retry", "resume", "keep-streams"] {
        let o = h.run(&["--json", "task", cmd, &done]).await;
        assert_eq!((o.code, o.stdout.lines().count()), (1, 1), "{}", o.stdout);
        let r = o.result();
        assert_eq!(
            (&r["tasks"], &r["rejected"][0]["id"]),
            (&json!([]), &json!(done))
        );
    }
    // 两个都没有成功，退出码又相同（被拒绝、CDN 全部失败都是 1）：用那个退出码
    let o = h.run(&["--json", "task", "retry", &done, &failed]).await;
    assert_eq!((o.code, o.stdout.lines().count()), (1, 1), "{}", o.stdout);
    let r = o.result();
    assert_eq!(states(&r), ["failed"], "{r}");
    assert_eq!(r["rejected"].as_array().map(Vec::len), Some(1));
    // 不是合并失败的，`keep-streams --all` 不选
    let o = h.run(&["--json", "task", "keep-streams", "--all"]).await;
    assert_eq!(o.code, 0, "{}", o.stdout);
    assert_eq!(o.result()["tasks"], json!([]));

    // 唯一的任务合并失败（下载到的不是媒体文件，FFmpeg 报错）：用 MEDIA 的退出码 7
    let junk = FakeCdn::start(&["a", "b"]).await;
    junk.put("v.m4s", vec![7u8; 40_000], None);
    junk.put("a.m4s", vec![9u8; 20_000], None);
    let tmp2 = tempfile::tempdir().unwrap();
    let h = Harness::new(
        &tmp2.path().join("data"),
        CONFIG,
        Some(transport(&junk, HashSet::new(), None)),
    );
    let o = h
        .run(&[
            "--json",
            "download",
            URL,
            "-o",
            &tmp2.path().join("out").to_string_lossy(),
        ])
        .await;
    assert_eq!(
        o.code, 7,
        "{}
{}",
        o.stdout, o.stderr
    );
    assert_eq!(states(&o.result()), ["failed"]);
    let same_dir = tmp2.path().join("out").to_string_lossy().into_owned();

    // 同一条命令再运行一次：选项相同，复用失败的任务（重试），汇总中写出失败原因与出路（B2、B3）
    let o = h.run(&["download", URL, "-o", &same_dir]).await;
    assert_eq!(o.code, 7, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("接着运行 1 个"), "{}", o.stderr);
    // 2.x #544：未登录时提示画质受限（只在人类可读模式下）
    assert!(o.stderr.contains("未登录（或登录已失效）"), "{}", o.stderr);
    // 真的重新运行了一次。失败的原因在过程中提示（标准错误），开始跟踪之前就失败的在汇总（标准输出）中；出路在标准错误
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("FFmpeg 执行失败"), "{all}");
    assert!(o.stderr.contains("bili23 task remove tsk_"), "{}", o.stderr);
    assert!(!o.stderr.contains("新建"), "{}", o.stderr);

    // 换了输出目录：旧任务被替换（删除），按新选项新建（B1）
    let moved_dir = tmp2.path().join("out3").to_string_lossy().into_owned();
    let o = h.run(&["--json", "download", URL, "-o", &moved_dir]).await;
    assert!(!o.stderr.contains("未登录"), "{}", o.stderr);
    assert_eq!(o.code, 7, "{}\n{}", o.stdout, o.stderr);
    let r = o.result();
    assert_eq!(r["replaced"].as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(r["reused"], json!([]), "{r}");
    let new_id = r["tasks"][0]["id"].as_str().unwrap().to_owned();
    assert_ne!(Some(new_id.as_str()), r["replaced"][0].as_str());
    let o = h.run(&["--json", "task", "list"]).await;
    let items = o.result()["items"].as_array().cloned().unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["id"], json!(new_id));

    // 输出目录建不出来：联网之前报错，不建任务（B5）
    let blocker = tmp2.path().join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    let bad_dir = blocker.join("sub").to_string_lossy().into_owned();
    let o = h.run(&["download", URL, "-o", &bad_dir]).await;
    assert_eq!(o.code, 2, "输出目录不可用按用法错误：{}", o.stderr);
    assert!(o.stderr.contains("输出目录不可用"), "{}", o.stderr);
    assert!(!o.stderr.contains("新建"), "{}", o.stderr);
    let o = h.run(&["--json", "task", "list"]).await;
    assert_eq!(o.result()["items"].as_array().map(Vec::len), Some(1));

    // 只下载附加内容（--streams none）：不经过 CDN 与 FFmpeg，弹幕照样写出并登记（此前 post_process 提前返回，什么都不写）
    let attach = tmp2.path().join("attach");
    let attach_s = attach.to_string_lossy().into_owned();
    let o = h
        .run(&[
            "--json",
            "download",
            URL,
            "-o",
            &attach_s,
            "--streams",
            "none",
            "--danmaku",
            "xml",
        ])
        .await;
    assert_eq!(o.code, 0, "{}\n{}", o.stdout, o.stderr);
    assert_eq!(states(&o.result()), ["completed"], "{}", o.stdout);
    let xml: Vec<PathBuf> = std::fs::read_dir(&attach)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    assert_eq!(xml.len(), 1, "{xml:?}");
    assert!(mp4s(&attach).is_empty());

    // 合并失败的保留原始文件，另一个被拒绝：部分失败，仍然只有一个文档
    let tmp3 = tempfile::tempdir().unwrap();
    let h = Harness::new(
        &tmp3.path().join("data"),
        CONFIG,
        Some(transport(&junk, HashSet::new(), None)),
    );
    let out = tmp3.path().join("out").to_string_lossy().into_owned();
    let o = h.run(&["--json", "download", URL, "-o", &out]).await;
    assert_eq!(o.code, 7, "{}", o.stdout);
    let failed = id_of(&o.result()["tasks"], "failed");
    let unknown = "tsk_0190f5a0000070008000000000000001";
    let o = h
        .run(&["--json", "task", "keep-streams", &failed, unknown])
        .await;
    assert_eq!((o.code, o.stdout.lines().count()), (6, 1), "{}", o.stdout);
    let r = o.result();
    assert_eq!(states(&r), ["completed"]);
    assert_eq!(r["rejected"][0]["id"], json!(unknown));
}

/// 单个错误的退出码：风控 5、资源 8、网络 3、选择表达式 2、需要登录 4、数据目录被占用 1、中断 130。
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines)] // 逐个退出码
async fn exit_codes() {
    bili23_testkit::require_fixtures!("api/anon");
    let cdn = cdn().await;
    let view = "/x/web-interface/wbi/view";
    for (fail, want, code) in [
        (Fail::Http(412), 5, ErrorCode::Risk412),
        (Fail::Code(-10403), 8, ErrorCode::ResRegionLocked),
        (Fail::Connect, 3, ErrorCode::NetConnect),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let h = Harness::new(
            tmp.path(),
            CONFIG,
            Some(transport(&cdn, HashSet::new(), Some((view, fail)))),
        );
        let o = h.run(&["--json", "parse", URL]).await;
        assert_eq!(o.code, want, "{}\n{}", o.stdout, o.stderr);
        assert_eq!(o.error().code, code);
    }

    // 5：取流时被风控拦截（412）——任务失败、不自动重试，调度器暂停派发（P4 清单 Q3）
    {
        let tmp = tempfile::tempdir().unwrap();
        let h = Harness::new(
            &tmp.path().join("data"),
            CONFIG,
            Some(transport(
                &cdn,
                HashSet::new(),
                Some(("/x/player/wbi/playurl", Fail::Http(412))),
            )),
        );
        let o = h
            .run(&[
                "--json",
                "download",
                URL,
                "-o",
                &tmp.path().join("out").to_string_lossy(),
            ])
            .await;
        assert_eq!(
            o.code, 5,
            "{}
{}",
            o.stdout, o.stderr
        );
        let r = o.result();
        assert_eq!(states(&r), ["failed"]);
        assert_eq!(r["tasks"][0]["detail"]["error"]["code"], "RISK_412", "{r}");
    }

    let tmp = tempfile::tempdir().unwrap();
    let h = Harness::new(
        tmp.path(),
        CONFIG,
        Some(transport(&cdn, HashSet::new(), None)),
    );
    // 2：选择表达式无效；参数无效
    let o = h
        .run(&["--json", "download", URL, "-o", "x", "--select", "zzz("])
        .await;
    assert_eq!(o.code, 2, "{}", o.stdout);
    let o = h
        .run(&["--json", "download", URL, "--quality", "9999p"])
        .await;
    assert_eq!((o.code, o.error().code), (2, ErrorCode::ArgInvalid));
    // 0：解析成功，人类可读的输出列出条目
    let o = h.run(&["parse", URL]).await;
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("bili:ugc:"), "{}", o.stdout);
    // 4：非交互时扫码登录
    let o = h.run(&["--json", "--non-interactive", "login", "qr"]).await;
    assert_eq!((o.code, o.error().code), (4, ErrorCode::AuthRequired));
    // 1：数据目录被另一个"进程"占用
    {
        let other = h.app();
        other.acquire_engine().unwrap();
        let o = h.run(&["--json", "task", "pause", "--all"]).await;
        assert_eq!(
            (o.code, o.error().code),
            (1, ErrorCode::IoEngineBusy),
            "{}",
            o.stdout
        );
        // 查询不需要锁
        let o = h.run(&["--json", "task", "list"]).await;
        assert_eq!(o.code, 0);
        other.shutdown(Duration::from_secs(1)).await;
    }
    // 130：下载中途中断，任务落盘为排队，之后 `task run` 能续上
    if ffmpeg_available() {
        let slow = FakeCdn::start(&["a", "b"]).await;
        let inputs = root().join("fixtures/ffmpeg-inputs");
        slow.put(
            "v.m4s",
            std::fs::read(inputs.join("v_avc.m4s")).unwrap(),
            None,
        );
        slow.put(
            "a.m4s",
            std::fs::read(inputs.join("a_aac.m4s")).unwrap(),
            None,
        );
        for node in ["a", "b"] {
            slow.set(node, "v.m4s", Behavior::Slow(2048));
        }
        let tmp = tempfile::tempdir().unwrap();
        let h = Harness::new(
            &tmp.path().join("data"),
            CONFIG,
            Some(transport(&slow, HashSet::new(), None)),
        );
        let out = tmp.path().join("out").to_string_lossy().into_owned();
        let token = CancellationToken::new();
        let t2 = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            t2.cancel();
        });
        let o = h
            .run_with(&["--json", "download", URL, "-o", &out], token, "")
            .await;
        assert_eq!(o.code, 130, "{}\n{}", o.stdout, o.stderr);
        let o = h.run(&["--json", "task", "list"]).await;
        let first = o.result()["items"][0]["id"].clone();
        let st = o.result()["items"][0]["state"].as_str().unwrap().to_owned();
        assert!(
            TaskState::from_code(&st)
                .is_some_and(|s| s == TaskState::Queued || s == TaskState::Downloading),
            "{st}"
        );
        // 重新运行同一条命令：复用没有结束的任务（不新建），再中断一次
        let token = CancellationToken::new();
        let t2 = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            t2.cancel();
        });
        let o = h.run_with(&["download", URL, "-o", &out], token, "").await;
        assert_eq!(o.code, 130, "{}\n{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("接着运行"), "{}", o.stderr);
        assert!(o.stderr.contains("续传："), "{}", o.stderr);
        let o = h.run(&["--json", "task", "list"]).await;
        assert_eq!(o.result()["items"].as_array().unwrap().len(), 1);
        assert_eq!(o.result()["items"][0]["id"], first);
        for node in ["a", "b"] {
            slow.set(node, "v.m4s", Behavior::Ok);
        }
        let o = h.run(&["--json", "task", "run"]).await;
        assert_eq!(o.code, 0, "{}\n{}", o.stdout, o.stderr);
        assert_eq!(states(&o.result()), ["completed"]);
    }
}
