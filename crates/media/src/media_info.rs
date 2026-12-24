//! 媒体信息：媒体库详情与收编使用（P6 清单第 6 项）。
//!
//! 与 [`crate::probe`] 分开：那里的字段固定，供 FFmpeg 产物比对使用。

use std::path::Path;

use bili23_domain::{
    AudioTrack, CoreError, DynamicRange, ErrorCode, MediaInfo, SubtitleTrackInfo, VideoTrack,
};
use serde_json::Value;

use crate::ffmpeg::SOURCE_KEY_TAG;
use crate::probe;

/// 检查结尾时，从离结尾多远处开始读（秒）。
const TAIL_SECS: f64 = 30.0;

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// 数字，或 ffprobe 常用的数字字符串。
fn number(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str()?.parse().ok())
        .unwrap_or_default()
}

fn small(v: &Value) -> u32 {
    u32::try_from(number(v)).unwrap_or_default()
}

fn seconds(v: &Value) -> f64 {
    v.as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or_default()
}

/// 标签，键不分大小写（各容器的写法不同）。
fn tag(tags: &Value, key: &str) -> Option<String> {
    tags.as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, v)| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// 帧率：`30000/1001` 形式，保留三位小数。
fn frame_rate(v: &Value) -> f64 {
    let rate = v.as_str().and_then(|s| {
        let (n, d) = s.split_once('/')?;
        let (n, d): (f64, f64) = (n.parse().ok()?, d.parse().ok()?);
        (d > 0.0).then(|| n / d)
    });
    (rate.unwrap_or_default() * 1000.0).round() / 1000.0
}

/// 码率：MKV 的流没有 `bit_rate`，统计信息在标签里。
fn bit_rate(s: &Value) -> u64 {
    match number(&s["bit_rate"]) {
        0 => tag(&s["tags"], "BPS")
            .and_then(|b| b.parse().ok())
            .unwrap_or_default(),
        n => n,
    }
}

fn bit_depth(s: &Value) -> u32 {
    match small(&s["bits_per_raw_sample"]) {
        0 => match s["pix_fmt"].as_str().unwrap_or_default() {
            "" => 0,
            f if f.contains("p10") => 10,
            f if f.contains("p12") => 12,
            _ => 8,
        },
        n => n,
    }
}

fn dynamic_range(s: &Value) -> DynamicRange {
    let dovi = s["side_data_list"].as_array().is_some_and(|l| {
        l.iter().any(|d| {
            d["side_data_type"]
                .as_str()
                .is_some_and(|t| t.contains("DOVI"))
        })
    });
    if dovi || matches!(s["codec_tag_string"].as_str(), Some("dvh1" | "dvhe")) {
        return DynamicRange::DolbyVision;
    }
    match s["color_transfer"].as_str() {
        Some("smpte2084") => DynamicRange::Hdr10,
        Some("arib-std-b67") => DynamicRange::Hlg,
        _ => DynamicRange::Sdr,
    }
}

/// 由 ffprobe 的 JSON 输出整理出媒体信息。
pub fn from_probe(raw: &Value) -> MediaInfo {
    let fmt = &raw["format"];
    let mut info = MediaInfo {
        format: text(&fmt["format_name"]),
        // 时长不会大到损失精度；`as` 对负数、非数取 0
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        duration_ms: (seconds(&fmt["duration"]) * 1000.0).round() as u64,
        bit_rate: number(&fmt["bit_rate"]),
        chapters: raw["chapters"]
            .as_array()
            .map_or(0, |c| u32::try_from(c.len()).unwrap_or(u32::MAX)),
        source_key: tag(&fmt["tags"], SOURCE_KEY_TAG),
        ..MediaInfo::default()
    };
    for s in raw["streams"].as_array().into_iter().flatten() {
        let language = tag(&s["tags"], "language")
            .filter(|l| l != "und")
            .unwrap_or_default();
        let title = tag(&s["tags"], "title").unwrap_or_default();
        let codec = text(&s["codec_name"]);
        match s["codec_type"].as_str() {
            Some("video") if s["disposition"]["attached_pic"].as_i64() == Some(1) => {
                info.has_cover = true;
            }
            Some("video") => info.video.push(VideoTrack {
                codec,
                profile: text(&s["profile"]),
                width: small(&s["width"]),
                height: small(&s["height"]),
                frame_rate: frame_rate(&s["avg_frame_rate"]),
                bit_depth: bit_depth(s),
                dynamic_range: dynamic_range(s),
                bit_rate: bit_rate(s),
            }),
            Some("audio") => info.audio.push(AudioTrack {
                codec,
                atmos: s["profile"].as_str().is_some_and(|p| p.contains("Atmos")),
                channels: small(&s["channels"]),
                sample_rate: small(&s["sample_rate"]),
                bit_rate: bit_rate(s),
                language,
                title,
            }),
            Some("subtitle") => info.subtitles.push(SubtitleTrackInfo {
                codec,
                language,
                title,
            }),
            // MKV 的封面是附件
            Some("attachment") => {
                info.has_cover |=
                    tag(&s["tags"], "mimetype").is_some_and(|m| m.starts_with("image/"));
            }
            _ => {}
        }
    }
    info
}

/// 读取一个文件的媒体信息。文件在、但 ffprobe 读不了，或结尾缺了一段时，结果标为 `damaged`。
///
/// # Errors
///
/// 找不到 ffprobe（`MEDIA_FFMPEG_MISSING`）、文件不存在（`IO_NOT_FOUND`）或没有权限读（`IO_PERMISSION`）。
pub async fn inspect(ffprobe: &Path, input: &Path) -> Result<MediaInfo, CoreError> {
    if let Err(e) = tokio::fs::File::open(input).await {
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
            std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
            _ => ErrorCode::IoOther,
        };
        return Err(CoreError::new(code, e.to_string()).with("path", input.to_string_lossy()));
    }
    let raw = match probe::run(ffprobe, &probe::ARGS, input).await {
        Ok(raw) => raw,
        Err(e) if e.code == ErrorCode::MediaFfmpegMissing => return Err(e),
        Err(_) => {
            return Ok(MediaInfo {
                damaged: true,
                ..MediaInfo::default()
            });
        }
    };
    let mut info = from_probe(&raw);
    info.damaged = (info.video.is_empty() && info.audio.is_empty())
        || tail_missing(ffprobe, input, seconds(&raw["format"]["duration"])).await?;
    Ok(info)
}

/// 结尾是不是缺了一段。产物的索引都在文件开头，被截断的文件仍能读出完整的时长，所以要看结尾附近有没有数据。
async fn tail_missing(ffprobe: &Path, input: &Path, duration: f64) -> Result<bool, CoreError> {
    if duration <= 0.0 {
        return Ok(false);
    }
    let start = (duration - TAIL_SECS).max(0.0);
    // 终点要写明：不写时，FFmpeg 8.1 的 ffprobe 有时一个包也不输出（退出码仍是 0），会把好文件当成损坏
    let interval = format!("{start:.3}%+{:.0}", TAIL_SECS * 3.0);
    let args = [
        "-v",
        "error",
        "-print_format",
        "json",
        "-read_intervals",
        &interval,
        "-show_entries",
        "packet=pts_time",
    ];
    let raw = match probe::run(ffprobe, &args, input).await {
        Ok(raw) => raw,
        Err(e) if e.code == ErrorCode::MediaFfmpegMissing => return Err(e),
        Err(_) => return Ok(true),
    };
    let last = raw["packets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| seconds(&p["pts_time"]))
        .fold(0.0, f64::max);
    // 各路流的长短可以差几秒；短视频按比例
    Ok(last < (duration - TAIL_SECS * 2.0 / 3.0).max(duration / 2.0))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_streams_and_tags() {
        let raw = json!({
            "streams": [
                {"codec_type": "video", "codec_name": "hevc", "profile": "Main 10", "width": 3840, "height": 2160,
                 "avg_frame_rate": "60000/1001", "pix_fmt": "yuv420p10le", "color_transfer": "smpte2084",
                 "tags": {"BPS": "9000000"}, "disposition": {"attached_pic": 0}},
                {"codec_type": "audio", "codec_name": "eac3", "profile": "Dolby Digital Plus + Dolby Atmos",
                 "channels": 6, "sample_rate": "48000", "bit_rate": "448000", "tags": {"LANGUAGE": "und"}},
                {"codec_type": "subtitle", "codec_name": "ass", "tags": {"language": "chi", "title": "弹幕"}},
                {"codec_type": "attachment", "tags": {"mimetype": "image/jpeg"}},
            ],
            "format": {"format_name": "matroska,webm", "duration": "61.5", "bit_rate": "9500000",
                       "tags": {"bili23_source_key": "bili:ugc:1:2"}},
            "chapters": [{}, {}]
        });
        let i = from_probe(&raw);
        assert_eq!((i.duration_ms, i.chapters, i.has_cover), (61500, 2, true));
        assert_eq!(i.source_key.as_deref(), Some("bili:ugc:1:2"));
        let v = &i.video[0];
        assert_eq!((v.bit_depth, v.bit_rate), (10, 9_000_000));
        assert!((v.frame_rate - 59.94).abs() < 1e-9);
        assert_eq!(v.dynamic_range, DynamicRange::Hdr10);
        assert!(i.audio[0].atmos && i.audio[0].language.is_empty());
        assert_eq!(i.subtitles[0].title, "弹幕");
        assert_eq!(from_probe(&json!({})), MediaInfo::default());
    }
}
