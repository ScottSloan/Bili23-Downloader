//! `runner`、`probe`、`components` 对真实 FFmpeg 的测试。需要 `BILI23_FFMPEG_DIR`（随包 FFmpeg，
//! `cargo xtask ffmpeg fetch`）；没有设置时跳过，设置了 `BILI23_REQUIRE_FFMPEG=1` 时不允许跳过。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bili23_domain::ErrorCode;
use bili23_media::locate::{self, Env, Resolved, Source};
use bili23_media::runner::{RunError, RunOptions, RunProgress, run};
use bili23_media::{components, ffmpeg, media_info, probe};
use bili23_testkit::fixtures_root;
use tokio_util::sync::CancellationToken;

fn bundled() -> Option<locate::Located> {
    let required = std::env::var("BILI23_REQUIRE_FFMPEG").is_ok_and(|v| v == "1");
    let env = Env::current();
    if env.override_dir.is_none() {
        assert!(
            !required,
            "BILI23_REQUIRE_FFMPEG=1 但没有设置 BILI23_FFMPEG_DIR"
        );
        eprintln!("跳过：没有设置 BILI23_FFMPEG_DIR");
        return None;
    }
    let l = locate::locate(&Source::Bundled, &env).expect("BILI23_FFMPEG_DIR 中有 ffmpeg");
    assert_eq!(l.resolved, Resolved::Env);
    assert!(l.ffprobe.is_some());
    Some(l)
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bili23-runner-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn input(name: &str) -> PathBuf {
    fixtures_root().join("ffmpeg-inputs").join(name)
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[tokio::test]
async fn remux_with_progress_and_probe() {
    let Some(l) = bundled() else { return };
    let work = scratch("remux");
    let out = work.join("a.m4a");
    let argv = ffmpeg::remux_audio(&input("a_aac.m4s"), &out);
    let mut seen: Vec<RunProgress> = Vec::new();
    let r = run(
        &l.ffmpeg,
        &argv,
        &RunOptions::default(),
        &CancellationToken::new(),
        |p| seen.push(p.clone()),
    )
    .await
    .unwrap();
    assert!(seen.last().is_some_and(|p| p.finished), "{seen:?}");
    assert!(seen.iter().any(|p| p.out_time_us.unwrap_or(0) > 0));
    let _ = r.stderr_tail;
    let info = probe::probe_file(l.ffprobe.as_deref().unwrap(), &out)
        .await
        .unwrap();
    assert_eq!(info["streams"][0]["codec_name"], "aac");
    let e = probe::probe_file(l.ffprobe.as_deref().unwrap(), &work.join("missing.m4a"))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::MediaFfmpegFailed);
    let _ = std::fs::remove_dir_all(&work);
}

#[tokio::test]
async fn failure_reports_exit_code() {
    let Some(l) = bundled() else { return };
    let work = scratch("fail");
    let argv = ffmpeg::remux_audio(&work.join("missing.m4s"), &work.join("x.m4a"));
    match run(
        &l.ffmpeg,
        &argv,
        &RunOptions::default(),
        &CancellationToken::new(),
        |_| {},
    )
    .await
    {
        Err(RunError::Failed(e)) => {
            assert_eq!(e.code, ErrorCode::MediaFfmpegFailed);
            assert!(e.context.contains_key("exit_code"));
        }
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&work);
}

#[tokio::test]
async fn watchdog_kills_stalled_ffmpeg() {
    let Some(l) = bundled() else { return };
    let work = scratch("watchdog");
    let out = work.join("x.m4a");
    // 输入是我们持有、从不写入的 stdin：FFmpeg 卡在探测输入，不会有任何 progress 输出
    let mut argv = os(&["-y", "-f", "mp4", "-i", "pipe:0", "-c", "copy"]);
    argv.push(out.into_os_string());
    let opts = RunOptions {
        watchdog: Duration::from_millis(800),
        ..RunOptions::default()
    };
    let t = Instant::now();
    match run(&l.ffmpeg, &argv, &opts, &CancellationToken::new(), |_| {}).await {
        Err(RunError::Failed(e)) => assert_eq!(e.code, ErrorCode::MediaWatchdog),
        other => panic!("{other:?}"),
    }
    assert!(t.elapsed() < Duration::from_secs(10));
    let _ = std::fs::remove_dir_all(&work);
}

#[tokio::test]
async fn cancel_stops_gracefully() {
    let Some(l) = bundled() else { return };
    let work = scratch("cancel");
    let out = work.join("loop.m4a");
    // 按实时速度无限循环输入，只能靠取消结束
    let mut argv = os(&["-y", "-re", "-stream_loop", "-1", "-i"]);
    argv.push(input("a_aac.m4a").into_os_string());
    argv.extend(os(&["-c", "copy", "-f", "mp4"]));
    argv.push(out.clone().into_os_string());
    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    let t = Instant::now();
    let r = run(
        &l.ffmpeg,
        &argv,
        &RunOptions::default(),
        &cancel,
        move |p| {
            if p.out_time_us.unwrap_or(0) > 300_000 {
                c2.cancel();
            }
        },
    )
    .await;
    assert!(matches!(r, Err(RunError::Cancelled)), "{r:?}");
    assert!(t.elapsed() < Duration::from_secs(15));
    // 写 q 之后 FFmpeg 正常收尾，产物可读
    assert!(std::fs::metadata(&out).is_ok_and(|m| m.len() > 0));
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn bundled_has_all_components() {
    let Some(l) = bundled() else { return };
    components::check_blocking(&l.ffmpeg).unwrap();
}

#[test]
fn exe_dir_helper() {
    assert!(locate::exe_name("ffmpeg").starts_with("ffmpeg"));
    let _ = Path::new(".");
}

/// 媒体信息：能读出内容；截断的文件即使开头的索引完整，也标为可能损坏。
#[tokio::test]
async fn media_info_and_damage() {
    let Some(l) = bundled() else { return };
    let ffprobe = l.ffprobe.as_deref().unwrap();
    let work = scratch("media-info");
    let whole = work.join("whole.mp4");
    let st = std::process::Command::new(&l.ffmpeg)
        .args(["-v", "error", "-stream_loop", "20", "-i"])
        .arg(input("v_avc.m4s"))
        .args(["-stream_loop", "20", "-i"])
        .arg(input("a_aac.m4s"))
        .args(["-map", "0:v", "-map", "1:a", "-c", "copy", "-shortest"])
        .args(["-movflags", "+faststart+use_metadata_tags"])
        .args(["-metadata", "BILI23_SOURCE_KEY=bili:ugc:1:2"])
        .arg(&whole)
        .status()
        .unwrap();
    assert!(st.success());
    let info = media_info::inspect(ffprobe, &whole).await.unwrap();
    assert!(!info.damaged, "{info:?}");
    assert_eq!(info.source_key.as_deref(), Some("bili:ugc:1:2"));
    assert_eq!((info.video.len(), info.audio.len()), (1, 1));
    assert_eq!(info.video[0].codec, "h264");
    assert!(info.video[0].width > 0 && info.duration_ms > 0);

    let bytes = std::fs::read(&whole).unwrap();
    let cut = work.join("cut.mp4");
    std::fs::write(&cut, &bytes[..bytes.len() / 3]).unwrap();
    assert!(media_info::inspect(ffprobe, &cut).await.unwrap().damaged);
    let junk = work.join("junk.mp4");
    std::fs::write(&junk, b"not a video").unwrap();
    assert!(media_info::inspect(ffprobe, &junk).await.unwrap().damaged);
    let e = media_info::inspect(ffprobe, &work.join("missing.mp4"))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::IoNotFound);
    let _ = std::fs::remove_dir_all(&work);
}
