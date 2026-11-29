//! FFmpeg 产物比对（ADR-001 必须等价：编码、轨道、封面附件、章节、字幕）。**只在本机手动运行**：
//!
//! ```text
//! cargo nextest run -p bili23-media --run-ignored only -E 'test(ffmpeg_products)'
//! ```
//!
//! 需要 PATH 中的 FFmpeg / ffprobe 与生成黄金样例时的版本相同（7.1.1）；版本不符时直接跳过并说明原因。
//! 做法与 2.x 导出器（`tools/golden-export/golden_export/exporters/ffmpeg.py`）相同：用 lavfi 合成输入，
//! 执行 3.x 构造的 argv，对产物运行 ffprobe 并规范化，再与样例的 `probe` 比对。

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use bili23_media::ffmpeg::concat_list;
use bili23_testkit::run_category;
use serde_json::{Map, Value, json};

const REQUIRED_VERSION: &str = "ffmpeg version 7.1.1";
/// 与导出器相同：保留的流字段与标签。
const KEEP_STREAM: [&str; 11] = [
    "index",
    "codec_type",
    "codec_name",
    "codec_tag_string",
    "profile",
    "width",
    "height",
    "pix_fmt",
    "sample_rate",
    "channels",
    "channel_layout",
];

const KEEP_TAGS: [&str; 4] = ["language", "title", "mimetype", "filename"];

fn run(program: &str, args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("无法运行 {program}：{e}"));
    assert!(
        out.status.success(),
        "{program} 失败：{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_str(program: &str, args: &[&str]) -> String {
    let a: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
    run(program, &a)
}

#[allow(clippy::too_many_lines)] // 与导出器的输入清单逐项对应
fn make_inputs(work: &Path) {
    let w = |n: &str| work.join(n).to_string_lossy().into_owned();
    let src_v = [
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x240:rate=25:duration=3",
    ];
    let src_a = [
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=3",
    ];
    let frag = ["-movflags", "frag_keyframe+empty_moov+default_base_moof"];
    let jobs: Vec<(&str, Vec<&str>)> = vec![
        (
            "v_avc.m4s",
            [
                &src_v[..],
                &["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "25"],
                &frag,
                &["-f", "mp4"],
            ]
            .concat(),
        ),
        (
            "v_hevc.m4s",
            [
                &src_v[..],
                &[
                    "-c:v",
                    "libx265",
                    "-pix_fmt",
                    "yuv420p",
                    "-x265-params",
                    "log-level=error",
                    "-tag:v",
                    "hev1",
                ],
                &frag,
                &["-f", "mp4"],
            ]
            .concat(),
        ),
        (
            "a_aac.m4s",
            [
                &src_a[..],
                &["-c:a", "aac", "-b:a", "128k"],
                &frag,
                &["-f", "mp4"],
            ]
            .concat(),
        ),
        (
            "a_flac.m4s",
            [
                &src_a[..],
                &["-c:a", "flac", "-strict", "-2"],
                &frag,
                &["-f", "mp4"],
            ]
            .concat(),
        ),
        (
            "a_ec3.m4s",
            [
                &src_a[..],
                &[
                    "-c:a",
                    "eac3",
                    "-ac",
                    "6",
                    "-movflags",
                    "frag_keyframe+default_base_moof",
                    "-f",
                    "mp4",
                ],
            ]
            .concat(),
        ),
        (
            "a_aac.m4a",
            [&src_a[..], &["-c:a", "aac", "-b:a", "128k", "-f", "mp4"]].concat(),
        ),
        (
            "cover.jpg",
            vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=red:size=160x90",
                "-frames:v",
                "1",
            ],
        ),
        (
            "cover.png",
            vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:size=160x90",
                "-frames:v",
                "1",
            ],
        ),
        (
            "part1.flv",
            [
                &src_v[..],
                &src_a,
                &[
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-shortest",
                ],
            ]
            .concat(),
        ),
        (
            "part2.flv",
            [
                &src_v[..],
                &src_a,
                &[
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-shortest",
                ],
            ]
            .concat(),
        ),
    ];
    for (name, args) in jobs {
        let out = w(name);
        let mut all = vec!["-hide_banner", "-loglevel", "error", "-y"];
        all.extend(args);
        all.push(&out);
        run_str("ffmpeg", &all);
    }
    let ass = |text: &str| {
        format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 240\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, \
             PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, \
             Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,\
             Arial,20,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n\n[Events]\n\
             Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.50,\
             0:00:02.00,Default,,0,0,0,,{text}\n"
        )
    };
    std::fs::write(work.join("sub_zh.ass"), ass("中文字幕")).unwrap();
    std::fs::write(work.join("danmaku.ass"), ass("弹幕")).unwrap();
    std::fs::write(
        work.join("chapter.txt"),
        ";FFMETADATA1\n\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1000\ntitle=第一章\n\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=1000\nEND=3000\ntitle=第二章 \\=转义\n",
    )
    .unwrap();
    let posix = |n: &str| PathBuf::from(work.join(n).to_string_lossy().replace('\\', "/"));
    std::fs::write(
        work.join("parts.txt"),
        concat_list(&[posix("part1.flv"), posix("part2.flv")]),
    )
    .unwrap();
}

fn round_to(x: f64, digits: usize) -> Value {
    json!(format!("{x:.digits$}").parse::<f64>().unwrap())
}

/// 与导出器的 `probe()` 相同的规范化。
fn probe(path: &Path) -> Value {
    let out = run(
        "ffprobe",
        &[
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_streams",
            "-show_format",
            "-show_chapters",
        ]
        .iter()
        .map(std::ffi::OsStr::new)
        .chain(std::iter::once(path.as_os_str()))
        .collect::<Vec<_>>(),
    );
    let raw: Value = serde_json::from_str(&out).unwrap();
    let streams: Vec<Value> = raw["streams"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|s| {
            let mut d = Map::new();
            for k in KEEP_STREAM {
                if let Some(v) = s.get(k) {
                    d.insert(k.into(), v.clone());
                }
            }
            let mut disp: Vec<String> = s["disposition"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter(|(_, v)| v.as_i64().unwrap_or(0) != 0)
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default();
            disp.sort();
            d.insert("disposition".into(), json!(disp));
            let tags: BTreeMap<String, Value> = s["tags"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| (k.to_lowercase(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let mut t = Map::new();
            for k in KEEP_TAGS {
                if let Some(v) = tags.get(k) {
                    t.insert(k.into(), v.clone());
                }
            }
            d.insert("tags".into(), Value::Object(t));
            Value::Object(d)
        })
        .collect();
    let fmt = &raw["format"];
    let chapters: Vec<Value> = raw["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|c| {
            let f = |k: &str| c[k].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or_default();
            json!({ "start_s": round_to(f("start_time"), 3), "end_s": round_to(f("end_time"), 3), "title": c["tags"]["title"] })
        })
        .collect();
    json!({
        "format_name": fmt["format_name"],
        "nb_streams": fmt["nb_streams"],
        "duration_s": fmt["duration"].as_str().and_then(|s| s.parse::<f64>().ok()).map_or(Value::Null, |d| round_to(d, 1)),
        "streams": streams,
        "chapters": chapters,
    })
}

#[test]
#[ignore = "需要本机 FFmpeg 7.1.1，手动运行（P1 执行清单第 6 项）"]
fn ffmpeg_products() {
    let version = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let Ok(version) = version else {
        eprintln!("跳过：PATH 中没有 ffmpeg");
        return;
    };
    if !version.starts_with(REQUIRED_VERSION) {
        eprintln!(
            "跳过：需要 {REQUIRED_VERSION}，本机是 {}",
            version.lines().next().unwrap_or_default()
        );
        return;
    }
    let work = std::env::temp_dir().join("bili23-ffmpeg-products");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("out")).unwrap();
    make_inputs(&work);
    let mut products = BTreeMap::new();
    for (name, argv) in common::ffmpeg_scenarios(&work.to_string_lossy(), std::path::MAIN_SEPARATOR)
    {
        let output = PathBuf::from(argv.last().unwrap());
        let mut args: Vec<&std::ffi::OsStr> = vec![
            "-hide_banner".as_ref(),
            "-loglevel".as_ref(),
            "error".as_ref(),
        ];
        args.extend(argv.iter().map(std::ffi::OsString::as_os_str));
        run("ffmpeg", &args);
        products.insert(name, probe(&output));
    }
    let report = run_category("ffmpeg", |case| {
        let ours = products.get(case.case.as_str()).ok_or("缺少对应场景")?;
        if ours == &case.output["probe"] {
            Ok(())
        } else {
            Err(format!("期望：{}\n实际：{ours}", case.output["probe"]))
        }
    });
    eprintln!("FFmpeg 产物比对：{} 个一致", report.passed.len());
    let _ = std::fs::remove_dir_all(&work);
}
