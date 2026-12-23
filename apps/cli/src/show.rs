//! 人类可读输出的格式化：时长、大小、来源类别、选中的流、可选流表格（`parse`、`download`、前台跟踪共用）。
//!
//! 只用于终端输出；`--json` / `--jsonl` 输出原始结构。

use bili23_domain::select::{
    StreamPreference, VideoChoice, estimate_bytes, select_audio, select_video,
};
use bili23_domain::{
    AudioQuality, Lang, SelectedStreams, StreamInfo, StreamOptions, VideoCodec, VideoQuality,
};

use crate::t;

/// 时长 `H:MM:SS` / `M:SS`；0 为空。
pub fn duration(secs: u64) -> String {
    match secs {
        0 => String::new(),
        s if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        s => format!("{}:{:02}", s / 60, s % 60),
    }
}

/// 字节数 `312.4 MiB`。
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if n < 1024 {
        return format!("{n} B");
    }
    #[allow(clippy::cast_precision_loss)] // 只用于显示
    let mut v = n as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < UNITS.len() {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", UNITS[i])
}

/// 来源类别的名称（键与 2.x 相同）；不认识的原样显示。
pub fn category(l: Lang, key: &str) -> &str {
    match key {
        "USER_UPLOADS" => t!(l, "投稿"),
        "INTERACTIVE_VIDEO" => t!(l, "互动视频"),
        "ANIME" => t!(l, "番剧"),
        "MOVIE" => t!(l, "电影"),
        "DOCUMENTARY" => t!(l, "纪录片"),
        "CHN_ANIME" => t!(l, "国创"),
        "TV" => t!(l, "电视剧"),
        "VARIETY" => t!(l, "综艺"),
        "COURSE" => t!(l, "课堂"),
        "MALL_COURSE" => t!(l, "会员购课程"),
        "WEEKLY" => t!(l, "每周必看"),
        "COLLECTION_LIST" => t!(l, "合集"),
        "FAVORITES" => t!(l, "收藏夹"),
        "PROFILE" => t!(l, "个人空间"),
        "WATCH_LATER" => t!(l, "稍后再看"),
        "HISTORY" => t!(l, "历史记录"),
        "AUDIO" => t!(l, "音频"),
        other => other,
    }
}

fn quality_name(qn: u32) -> String {
    VideoQuality::from_qn(qn).map_or_else(|| qn.to_string(), |q| q.as_str().to_owned())
}

fn codec_name(id: u32) -> String {
    VideoCodec::from_codecid(id).map_or_else(|| id.to_string(), |c| c.as_str().to_owned())
}

fn audio_name(id: u32) -> String {
    AudioQuality::from_id(id).map_or_else(|| id.to_string(), |q| q.as_str().to_owned())
}

/// 分辨率与帧率 `1920x1080@30`；接口没给时为空。
fn resolution(width: u32, height: u32, frame_rate: &str) -> String {
    if width == 0 || height == 0 {
        return String::new();
    }
    let fps = frame_rate
        .parse::<f64>()
        .ok()
        .filter(|f| *f > 0.0)
        .map(|f| format!("@{}", (f * 100.0).round() / 100.0))
        .unwrap_or_default();
    format!("{width}x{height}{fps}")
}

/// 选中的流一行：`1080P AVC 1920x1080@30 / 192K → mp4，约 312.4 MiB`。
pub fn selected(l: Lang, s: &SelectedStreams) -> String {
    let mut line = profile(l, s);
    if let Some(c) = &s.container {
        line.push_str(&format!(" → {c}"));
    }
    if let Some(n) = s.estimated_bytes {
        line = t!(l, "{0}，约 {1}", line, bytes(n));
    }
    line
}

/// 画质、编码、分辨率与音质：`1080P AVC 1920x1080@30 / 192K`。
pub fn profile(l: Lang, s: &SelectedStreams) -> String {
    let mut parts = Vec::new();
    if let Some(q) = &s.video_quality {
        let mut v = q.clone();
        if let Some(c) = &s.video_codec {
            v.push(' ');
            v.push_str(c);
        }
        let r = resolution(s.width, s.height, &s.frame_rate);
        if !r.is_empty() {
            v.push(' ');
            v.push_str(&r);
        }
        parts.push(v);
    }
    if let Some(a) = &s.audio_quality {
        parts.push(a.clone());
    }
    if parts.is_empty() {
        t!(l, "只下载附加内容").to_owned()
    } else {
        parts.join(" / ")
    }
}

/// 偏好没有被满足、只能试看等需要提醒的地方，每条一行。
pub fn selected_warnings(l: Lang, s: &SelectedStreams) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(w) = &s.wanted_video_quality {
        out.push(t!(
            l,
            "注意：没有 {0}，改为 {1}",
            w,
            s.video_quality.as_deref().unwrap_or("-")
        ));
    }
    if let Some(w) = &s.wanted_video_codec {
        out.push(t!(
            l,
            "注意：这一档没有 {0}，改为 {1}",
            w,
            s.video_codec.as_deref().unwrap_or("-")
        ));
    }
    if let Some(w) = &s.wanted_audio_quality {
        out.push(t!(l, "注意：没有 {0} 音质，不下载音频", w));
    }
    if s.preview_only {
        out.push(t!(l, "注意：只能试看，下载到的只是试看片段").to_owned());
    }
    out
}

/// 一个条目的可选流表格：每档画质一行（编码、分辨率、预计大小），标出按当前偏好会选中的一档；再列出音质。
pub fn stream_table(l: Lang, o: &StreamOptions, pref: &StreamPreference) -> Vec<String> {
    let Some(info) = &o.info else {
        let why = o
            .error
            .as_ref()
            .map(|e| crate::msg::message(l, e))
            .unwrap_or_default();
        return vec![format!("      {}", t!(l, "取流失败：{0}", why))];
    };
    let mut out = Vec::new();
    let chosen = select_video(info, pref);
    let audio = select_audio(info, pref);
    for q in &info.video_qualities {
        let codecs = codecs_of(info, q.qn);
        let first = info.video.iter().find(|v| v.qn == q.qn);
        let size = codecs
            .first()
            .and_then(|c| {
                estimate_bytes(
                    info,
                    Some(VideoChoice {
                        qn: q.qn,
                        codecid: *c,
                        present: true,
                    }),
                    audio,
                )
            })
            .map_or_else(|| "-".to_owned(), bytes);
        let res = first
            .map(|v| resolution(v.width, v.height, &v.frame_rate))
            .unwrap_or_default();
        let mark = if chosen.is_some_and(|c| c.qn == q.qn) {
            format!("  {}", t!(l, "← 默认"))
        } else {
            String::new()
        };
        let codecs: Vec<String> = codecs.iter().map(|c| codec_name(*c)).collect();
        out.push(format!(
            "      {:<12} {:<15} {:<16} {:>10}{mark}",
            quality_name(q.qn),
            if codecs.is_empty() {
                "-".to_owned()
            } else {
                codecs.join("/")
            },
            if res.is_empty() { "-" } else { &res },
            size
        ));
    }
    if !info.audio_qualities.is_empty() {
        let names: Vec<String> = info
            .audio_qualities
            .iter()
            .map(|a| {
                let n = audio_name(a.id);
                if audio == Some(a.id) {
                    t!(l, "{0}（默认）", n)
                } else {
                    n
                }
            })
            .collect();
        out.push(format!("      {}", t!(l, "音质：{0}", names.join("  "))));
    }
    if info.preview_only {
        out.push(format!("      {}", t!(l, "注意：只能试看")));
    }
    out
}

/// 某一档画质可选的编码：已给出的流的编码，没有流时用声明的编码（与选流规则一致）。
fn codecs_of(info: &StreamInfo, qn: u32) -> Vec<u32> {
    let got: Vec<u32> = info
        .video
        .iter()
        .filter(|v| v.qn == qn)
        .map(|v| v.codecid)
        .collect();
    if !got.is_empty() {
        return got;
    }
    info.declared
        .iter()
        .find(|d| d.qn == qn)
        .map(|d| d.codecids.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(duration(0), "");
        assert_eq!(duration(75), "1:15");
        assert_eq!(duration(3725), "1:02:05");
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(327_565_312), "312.4 MiB");
        assert_eq!(category(Lang::ZhCn, "ANIME"), "番剧");
        assert_eq!(category(Lang::EnUs, "NEW_KIND"), "NEW_KIND");
        assert_eq!(resolution(1920, 1080, "29.970"), "1920x1080@29.97");
        assert_eq!(resolution(0, 0, ""), "");
    }

    #[test]
    fn selected_line_and_warnings() {
        let s = SelectedStreams {
            video_quality: Some("1080P".into()),
            video_codec: Some("AVC".into()),
            width: 1920,
            height: 1080,
            frame_rate: "30".into(),
            audio_quality: Some("192K".into()),
            container: Some("mp4".into()),
            estimated_bytes: Some(327_565_312),
            wanted_video_quality: Some("4K".into()),
            ..SelectedStreams::default()
        };
        assert_eq!(
            selected(Lang::ZhCn, &s),
            "1080P AVC 1920x1080@30 / 192K → mp4，约 312.4 MiB"
        );
        assert_eq!(
            selected_warnings(Lang::ZhCn, &s),
            ["注意：没有 4K，改为 1080P"]
        );
        let only = SelectedStreams {
            preview_only: true,
            ..SelectedStreams::default()
        };
        assert_eq!(selected(Lang::ZhCn, &only), "只下载附加内容");
        assert_eq!(
            selected_warnings(Lang::ZhCn, &only),
            ["注意：只能试看，下载到的只是试看片段"]
        );
    }
}
