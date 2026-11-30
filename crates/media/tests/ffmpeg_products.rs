//! FFmpeg 产物比对（ADR-001 必须等价：编码、轨道、封面附件、章节、字幕）。两种模式：
//!
//! 1. **随包模式**（`ffmpeg_products_bundled`，发布流程 release.yml 的 `ffmpeg-products` job 三平台运行）：
//!    用 `BILI23_FFMPEG_DIR` 中的随包 FFmpeg / ffprobe（`cargo xtask ffmpeg fetch`，版本见
//!    `tools/ffmpeg.lock.toml`）处理入库的小输入 `fixtures/ffmpeg-inputs/`，执行 3.x 构造的 argv，
//!    规范化后与 `fixtures/golden/ffmpeg/` 比对。7.1.1 与随包版本之间的字段表述差异逐条登记在
//!    `fixtures/golden/ffmpeg-diffs.toml`（编码、轨道数、封面附件、章节、DV 不允许登记）。
//!    没有设置环境变量时跳过；设置了 `BILI23_REQUIRE_FFMPEG=1` 时不允许跳过。
//! 2. **本机 7.1.1 模式**（`ffmpeg_products`，`#[ignore]`）：与 2.x 导出器相同，用 PATH 中的
//!    FFmpeg 7.1.1 现场以 lavfi 合成输入，结果必须与黄金样例完全一致：
//!
//! ```text
//! cargo nextest run -p bili23-media --run-ignored only -E 'test(ffmpeg_products)'
//! ```
//!
//! `regenerate_ffmpeg_inputs`（`#[ignore]`，需要 7.1.1）重新生成入库输入。

mod common;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use bili23_media::ffmpeg::concat_list;
use bili23_media::probe;
use bili23_testkit::{fixtures_root, run_category};
use serde::Deserialize;
use serde_json::Value;

const REQUIRED_VERSION: &str = "ffmpeg version 7.1.1";

/// 入库输入中的文件（`parts.txt` 含绝对路径，运行时生成）。
const INPUT_FILES: [&str; 13] = [
    "v_avc.m4s",
    "v_hevc.m4s",
    "a_aac.m4s",
    "a_flac.m4s",
    "a_ec3.m4s",
    "a_aac.m4a",
    "cover.jpg",
    "cover.png",
    "part1.flv",
    "part2.flv",
    "sub_zh.ass",
    "danmaku.ass",
    "chapter.txt",
];

/// 不允许作为"版本表述差异"登记的字段（清单 Q9）。
const FORBIDDEN_DIFF_KEYS: [&str; 7] = [
    "codec_type",
    "codec_name",
    "codec_tag_string",
    "nb_streams",
    "disposition",
    "chapters",
    "dovi",
];

fn run(program: &OsStr, args: &[&OsStr]) -> String {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("无法运行 {}：{e}", program.to_string_lossy()));
    assert!(
        out.status.success(),
        "{} 失败：{}",
        program.to_string_lossy(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_str(program: &str, args: &[&str]) -> String {
    let a: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    run(OsStr::new(program), &a)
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
}

fn write_parts_list(work: &Path) {
    let posix = |n: &str| PathBuf::from(work.join(n).to_string_lossy().replace('\\', "/"));
    std::fs::write(
        work.join("parts.txt"),
        concat_list(&[posix("part1.flv"), posix("part2.flv")]),
    )
    .unwrap();
}

fn probe_with(ffprobe: &OsStr, path: &Path) -> Value {
    let mut args: Vec<&OsStr> = probe::ARGS.iter().map(OsStr::new).collect();
    args.push(path.as_os_str());
    let raw: Value = serde_json::from_str(&run(ffprobe, &args)).unwrap();
    probe::normalize(&raw)
}

fn run_scenarios(ffmpeg: &OsStr, ffprobe: &OsStr, work: &Path) -> BTreeMap<&'static str, Value> {
    std::fs::create_dir_all(work.join("out")).unwrap();
    write_parts_list(work);
    let mut products = BTreeMap::new();
    for (name, argv) in common::ffmpeg_scenarios(&work.to_string_lossy(), std::path::MAIN_SEPARATOR)
    {
        let output = PathBuf::from(argv.last().unwrap());
        let mut args: Vec<&OsStr> = vec![
            "-hide_banner".as_ref(),
            "-loglevel".as_ref(),
            "error".as_ref(),
        ];
        args.extend(argv.iter().map(OsString::as_os_str));
        run(ffmpeg, &args);
        products.insert(name, probe_with(ffprobe, &output));
    }
    products
}

fn path_has_v711() -> bool {
    let version = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    match version {
        Ok(v) if v.starts_with(REQUIRED_VERSION) => true,
        Ok(v) => {
            eprintln!(
                "跳过：需要 {REQUIRED_VERSION}，本机是 {}",
                v.lines().next().unwrap_or_default()
            );
            false
        }
        Err(_) => {
            eprintln!("跳过：PATH 中没有 ffmpeg");
            false
        }
    }
}

fn scratch(tag: &str) -> PathBuf {
    let work = std::env::temp_dir().join(format!("bili23-ffmpeg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    work
}

#[test]
#[ignore = "需要本机 FFmpeg 7.1.1，手动运行（P1 执行清单第 6 项）"]
fn ffmpeg_products() {
    if !path_has_v711() {
        return;
    }
    let work = scratch("v711");
    make_inputs(&work);
    let products = run_scenarios(OsStr::new("ffmpeg"), OsStr::new("ffprobe"), &work);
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

#[test]
#[ignore = "需要本机 FFmpeg 7.1.1；只在需要重新生成 fixtures/ffmpeg-inputs/ 时手动运行"]
fn regenerate_ffmpeg_inputs() {
    if !path_has_v711() {
        return;
    }
    let dir = fixtures_root().join("ffmpeg-inputs");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    make_inputs(&dir);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut want: Vec<String> = INPUT_FILES.iter().map(|s| (*s).to_owned()).collect();
    want.sort();
    assert_eq!(names, want);
}

/// `fixtures/golden/ffmpeg-diffs.toml` 中的一条登记。
#[derive(Debug, Deserialize)]
struct VersionDiff {
    case: String,
    /// JSON Pointer，指向规范化结果中的字段
    pointer: String,
    golden: Value,
    bundled: Value,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct DiffFile {
    ffmpeg_version: String,
    #[serde(default)]
    diff: Vec<VersionDiff>,
}

fn load_version_diffs() -> DiffFile {
    let path = fixtures_root().join("golden").join("ffmpeg-diffs.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let file: DiffFile = toml::from_str(&text).unwrap();
    for d in &file.diff {
        assert!(
            !d.reason.trim().is_empty(),
            "{} {} 缺少 reason",
            d.case,
            d.pointer
        );
        assert!(
            !d.pointer
                .split('/')
                .any(|seg| FORBIDDEN_DIFF_KEYS.contains(&seg)),
            "{} {}：编码、轨道、封面附件、章节、DV 的差异不允许登记为版本差异",
            d.case,
            d.pointer
        );
    }
    file
}

fn lock_ffmpeg_version() -> String {
    let text = std::fs::read_to_string(fixtures_root().join("../tools/ffmpeg.lock.toml")).unwrap();
    let v: toml::Table = toml::from_str(&text).unwrap();
    v["release"]["ffmpeg_version"].as_str().unwrap().to_owned()
}

#[test]
fn version_diffs_are_well_formed() {
    let diffs = load_version_diffs();
    assert_eq!(
        diffs.ffmpeg_version,
        lock_ffmpeg_version(),
        "ffmpeg-diffs.toml 对应的版本与锁定文件不一致"
    );
    let src = fixtures_root().join("ffmpeg-inputs");
    let total: u64 = INPUT_FILES
        .iter()
        .map(|n| std::fs::metadata(src.join(n)).unwrap().len())
        .sum();
    assert!(total < 2 * 1024 * 1024, "入库输入超过 2 MB：{total}");
}

#[test]
fn ffmpeg_products_bundled() {
    let required = std::env::var("BILI23_REQUIRE_FFMPEG").is_ok_and(|v| v == "1");
    let Some(dir) = std::env::var_os(bili23_media::locate::ENV_DIR).filter(|v| !v.is_empty())
    else {
        assert!(
            !required,
            "BILI23_REQUIRE_FFMPEG=1 但没有设置 BILI23_FFMPEG_DIR"
        );
        eprintln!("跳过：没有设置 BILI23_FFMPEG_DIR（先运行 cargo xtask ffmpeg fetch）");
        return;
    };
    let dir = PathBuf::from(dir);
    let ffmpeg = dir.join(bili23_media::locate::exe_name("ffmpeg"));
    let ffprobe = dir.join(bili23_media::locate::exe_name("ffprobe"));
    let version = run(ffmpeg.as_os_str(), &[OsStr::new("-version")]);
    let lock_version = lock_ffmpeg_version();
    assert!(
        version.starts_with(&format!("ffmpeg version {lock_version} ")),
        "随包 FFmpeg 版本应为 {lock_version}：{}",
        version.lines().next().unwrap_or_default()
    );
    let diffs = load_version_diffs();

    let work = scratch("bundled");
    let src = fixtures_root().join("ffmpeg-inputs");
    for name in INPUT_FILES {
        std::fs::copy(src.join(name), work.join(name)).unwrap();
    }
    let products = run_scenarios(ffmpeg.as_os_str(), ffprobe.as_os_str(), &work);
    let mut used = vec![false; diffs.diff.len()];
    let report = run_category("ffmpeg", |case| {
        let ours = products.get(case.case.as_str()).ok_or("缺少对应场景")?;
        let mut expected = case.output["probe"].clone();
        for (i, d) in diffs
            .diff
            .iter()
            .enumerate()
            .filter(|(_, d)| d.case == case.case)
        {
            let slot = expected
                .pointer_mut(&d.pointer)
                .ok_or_else(|| format!("登记的字段不存在：{}", d.pointer))?;
            if *slot != d.golden {
                return Err(format!("{} 的黄金值不是登记的 {}", d.pointer, d.golden));
            }
            slot.clone_from(&d.bundled);
            used[i] = true;
        }
        if ours == &expected {
            Ok(())
        } else {
            Err(format!("期望（已应用版本差异）：{expected}\n实际：{ours}"))
        }
    });
    let stale: Vec<String> = diffs
        .diff
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(d, _)| format!("{} {}", d.case, d.pointer))
        .collect();
    assert!(stale.is_empty(), "未使用的版本差异登记：{stale:?}");
    eprintln!(
        "随包 FFmpeg {lock_version} 产物比对：{} 个一致，版本差异登记 {} 条",
        report.passed.len(),
        diffs.diff.len()
    );
    let _ = std::fs::remove_dir_all(&work);
}

/// 3.x 新增的场景（W8-1）：写入 `BILI23_SOURCE_KEY` 后，随包 ffprobe 能读回；流信息与对应的 2.x 黄金样例相同。
/// 期望写在 `fixtures/v3/ffmpeg/source_key.json`（2.x 没有对应样例，不放进 `fixtures/golden/`）。
#[test]
#[allow(clippy::too_many_lines)] // 场景表与断言放在一起更好核对
fn source_key_tag_bundled() {
    use bili23_media::ffmpeg::{
        Extras, SubtitleTrack, convert_m4a_to_mp3_tagged, merge_video_audio, merge_video_parts,
        remux_audio_tagged,
    };
    let required = std::env::var("BILI23_REQUIRE_FFMPEG").is_ok_and(|v| v == "1");
    let Some(dir) = std::env::var_os(bili23_media::locate::ENV_DIR).filter(|v| !v.is_empty())
    else {
        assert!(
            !required,
            "BILI23_REQUIRE_FFMPEG=1 但没有设置 BILI23_FFMPEG_DIR"
        );
        eprintln!("跳过：没有设置 BILI23_FFMPEG_DIR（先运行 cargo xtask ffmpeg fetch）");
        return;
    };
    let dir = PathBuf::from(dir);
    let ffmpeg = dir.join(bili23_media::locate::exe_name("ffmpeg"));
    let ffprobe = dir.join(bili23_media::locate::exe_name("ffprobe"));
    let spec: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures_root().join("v3/ffmpeg/source_key.json")).unwrap(),
    )
    .unwrap();
    let key = spec["source_key"].as_str().unwrap();
    let tag = spec["tag"].as_str().unwrap();
    assert_eq!(tag, bili23_media::ffmpeg::SOURCE_KEY_TAG);

    let work = scratch("source-key");
    let src = fixtures_root().join("ffmpeg-inputs");
    for name in INPUT_FILES {
        std::fs::copy(src.join(name), work.join(name)).unwrap();
    }
    std::fs::create_dir_all(work.join("out")).unwrap();
    write_parts_list(&work);
    let p = |n: &str| work.join(n);
    let o = |n: &str| work.join("out").join(n);
    let tagged = Extras {
        source_key: Some(key.to_owned()),
        ..Extras::default()
    };
    let all_in = Extras {
        cover: Some(p("cover.jpg")),
        chapter: Some(p("chapter.txt")),
        subtitles: vec![
            SubtitleTrack {
                file: p("sub_zh.ass"),
                title: Some("中文（中国）".into()),
                language: Some("chi".into()),
                default: true,
            },
            SubtitleTrack {
                file: p("danmaku.ass"),
                title: Some("弹幕".into()),
                language: Some("chi".into()),
                default: false,
            },
        ],
        source_key: Some(key.to_owned()),
    };
    let scenarios: Vec<(&str, Vec<OsString>)> = vec![
        (
            "tag_merge_avc_aac_mp4",
            merge_video_audio(
                &p("v_avc.m4s"),
                &p("a_aac.m4s"),
                &o("a.mp4"),
                &tagged,
                false,
            ),
        ),
        (
            "tag_merge_hevc_flac_mkv",
            merge_video_audio(
                &p("v_hevc.m4s"),
                &p("a_flac.m4s"),
                &o("hf.mkv"),
                &tagged,
                true,
            ),
        ),
        (
            "tag_all_in_mkv",
            merge_video_audio(
                &p("v_hevc.m4s"),
                &p("a_aac.m4s"),
                &o("all.mkv"),
                &all_in,
                true,
            ),
        ),
        (
            "tag_flv_parts_mp4",
            merge_video_parts(&p("parts.txt"), &o("p.mp4"), &tagged),
        ),
        (
            "tag_remux_m4a",
            remux_audio_tagged(&p("a_aac.m4s"), &o("r.m4a"), Some(key)),
        ),
        (
            "tag_remux_flac",
            remux_audio_tagged(&p("a_flac.m4s"), &o("r.flac"), Some(key)),
        ),
        (
            "tag_remux_ec3",
            remux_audio_tagged(&p("a_ec3.m4s"), &o("r.ec3"), Some(key)),
        ),
        (
            "tag_m4a_to_mp3",
            convert_m4a_to_mp3_tagged(&p("a_aac.m4a"), &o("a.mp3"), Some(key)),
        ),
    ];
    let cases = spec["cases"].as_object().unwrap();
    assert_eq!(cases.len(), scenarios.len());
    let golden: BTreeMap<String, Value> = bili23_testkit::load("ffmpeg")
        .into_iter()
        .map(|c| (c.case.clone(), c.output["probe"].clone()))
        .collect();
    for (name, argv) in scenarios {
        let expect = &cases[name];
        let output = PathBuf::from(argv.last().unwrap());
        let mut args: Vec<&OsStr> = vec![
            "-hide_banner".as_ref(),
            "-loglevel".as_ref(),
            "error".as_ref(),
        ];
        args.extend(argv.iter().map(OsString::as_os_str));
        run(ffmpeg.as_os_str(), &args);
        // 流信息不变
        let base = expect["same_streams_as"].as_str().unwrap();
        assert_eq!(
            probe_with(ffprobe.as_os_str(), &output),
            golden[base],
            "{name}：流信息与 {base} 不同"
        );
        // 读回来源键
        let raw = run(
            ffprobe.as_os_str(),
            &[
                OsStr::new("-v"),
                OsStr::new("error"),
                OsStr::new("-show_entries"),
                OsStr::new("format_tags"),
                OsStr::new("-of"),
                OsStr::new("json"),
                output.as_os_str(),
            ],
        );
        let tags: Value = serde_json::from_str(&raw).unwrap();
        let got = tags["format"]["tags"][tag].as_str();
        if expect["readback"].as_bool().unwrap() {
            assert_eq!(got, Some(key), "{name}：读不回来源键：{raw}");
        } else {
            assert_eq!(got, None, "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}
