//! 测试共用：FFmpeg 场景（与 2.x 导出器相同）。

use std::ffi::OsString;
use std::path::PathBuf;

use bili23_media::ffmpeg::{
    Extras, SubtitleTrack, convert_m4a_to_mp3, merge_video_audio, merge_video_parts, remux_audio,
};

/// 与 2.x 导出器（`tools/golden-export/golden_export/exporters/ffmpeg.py:scenarios`）相同的场景。
#[allow(dead_code, clippy::too_many_lines)] // 两个测试文件分别使用
pub fn ffmpeg_scenarios(work: &str, sep: char) -> Vec<(&'static str, Vec<OsString>)> {
    let p = |name: &str| PathBuf::from(format!("{work}{sep}{name}"));
    let o = |name: &str| PathBuf::from(format!("{work}{sep}out{sep}{name}"));
    let subs = vec![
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
    ];
    let none = Extras::default();
    let cover = |c: &str| Extras {
        cover: Some(p(c)),
        ..Extras::default()
    };
    let chap = Extras {
        chapter: Some(p("chapter.txt")),
        ..Extras::default()
    };
    let (va, vh, aa) = (p("v_avc.m4s"), p("v_hevc.m4s"), p("a_aac.m4s"));
    vec![
        (
            "merge_avc_aac_mp4",
            merge_video_audio(&va, &aa, &o("a.mp4"), &none, false),
        ),
        (
            "merge_avc_aac_mkv",
            merge_video_audio(&va, &aa, &o("a.mkv"), &none, false),
        ),
        (
            "merge_hevc_aac_mp4",
            merge_video_audio(&vh, &aa, &o("h.mp4"), &none, true),
        ),
        (
            "merge_hevc_aac_mkv",
            merge_video_audio(&vh, &aa, &o("h.mkv"), &none, true),
        ),
        (
            "merge_hevc_flac_mkv",
            merge_video_audio(&vh, &p("a_flac.m4s"), &o("hf.mkv"), &none, true),
        ),
        (
            "merge_avc_ec3_mp4",
            merge_video_audio(&va, &p("a_ec3.m4s"), &o("e.mp4"), &none, false),
        ),
        (
            "cover_jpg_mp4",
            merge_video_audio(&va, &aa, &o("c.mp4"), &cover("cover.jpg"), false),
        ),
        (
            "cover_png_mkv",
            merge_video_audio(&va, &aa, &o("c.mkv"), &cover("cover.png"), false),
        ),
        (
            "chapters_mp4",
            merge_video_audio(&va, &aa, &o("ch.mp4"), &chap, false),
        ),
        (
            "chapters_mkv",
            merge_video_audio(&va, &aa, &o("ch.mkv"), &chap, false),
        ),
        (
            "subtitles_mkv",
            merge_video_audio(
                &va,
                &aa,
                &o("s.mkv"),
                &Extras {
                    subtitles: subs.clone(),
                    ..Extras::default()
                },
                false,
            ),
        ),
        (
            "all_in_mkv",
            merge_video_audio(
                &vh,
                &aa,
                &o("all.mkv"),
                &Extras {
                    cover: Some(p("cover.jpg")),
                    chapter: Some(p("chapter.txt")),
                    subtitles: subs,
                    ..Extras::default()
                },
                true,
            ),
        ),
        (
            "all_in_mp4",
            merge_video_audio(
                &va,
                &aa,
                &o("all.mp4"),
                &Extras {
                    cover: Some(p("cover.png")),
                    chapter: Some(p("chapter.txt")),
                    ..Extras::default()
                },
                false,
            ),
        ),
        (
            "flv_parts_mp4",
            merge_video_parts(&p("parts.txt"), &o("p.mp4"), &none),
        ),
        (
            "flv_parts_cover_mkv",
            merge_video_parts(
                &p("parts.txt"),
                &o("p.mkv"),
                &Extras {
                    cover: Some(p("cover.jpg")),
                    chapter: Some(p("chapter.txt")),
                    ..Extras::default()
                },
            ),
        ),
        (
            "m4a_to_mp3",
            convert_m4a_to_mp3(&p("a_aac.m4a"), &o("a.mp3")),
        ),
        ("remux_m4a", remux_audio(&aa, &o("r.m4a"))),
        ("remux_flac", remux_audio(&p("a_flac.m4s"), &o("r.flac"))),
        ("remux_ec3", remux_audio(&p("a_ec3.m4s"), &o("r.ec3"))),
    ]
}
