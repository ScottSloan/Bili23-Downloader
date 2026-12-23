//! ffprobe 的调用与产物信息的规范化。
//!
//! 规范化的字段集合与 2.x 黄金样例导出器（`tools/golden-export/golden_export/exporters/ffmpeg.py` 的
//! `probe()`）相同，FFmpeg 产物比对（ADR-001"必须等价"）与真实产物比对共用这一份。
//! 杜比视界的配置记录只在流里有时才输出（键 `dovi`），所以不影响没有 DV 的样例。

use std::collections::BTreeMap;
use std::path::Path;

use bili23_domain::{CoreError, ErrorCode};
use serde_json::{Map, Value, json};

/// 保留的流字段。
pub const KEEP_STREAM: [&str; 11] = [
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

/// 保留的流标签（键转小写后比较）。
pub const KEEP_TAGS: [&str; 4] = ["language", "title", "mimetype", "filename"];

/// 杜比视界配置记录中保留的字段。
pub const KEEP_DOVI: [&str; 6] = [
    "dv_profile",
    "dv_level",
    "rpu_present_flag",
    "el_present_flag",
    "bl_present_flag",
    "dv_bl_signal_compatibility_id",
];

/// ffprobe 的参数（不含可执行文件与输入路径）。
pub const ARGS: [&str; 7] = [
    "-v",
    "error",
    "-print_format",
    "json",
    "-show_streams",
    "-show_format",
    "-show_chapters",
];

fn round_to(x: f64, digits: usize) -> Value {
    format!("{x:.digits$}")
        .parse::<f64>()
        .map_or(Value::Null, |v| json!(v))
}

fn parse_f64(v: &Value) -> Option<f64> {
    v.as_str().and_then(|s| s.parse::<f64>().ok())
}

fn stream(s: &Value) -> Value {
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
    let dovi = s["side_data_list"].as_array().and_then(|l| {
        l.iter().find(|sd| {
            sd["side_data_type"]
                .as_str()
                .is_some_and(|t| t.contains("DOVI"))
        })
    });
    if let Some(sd) = dovi {
        let mut m = Map::new();
        for k in KEEP_DOVI {
            if let Some(v) = sd.get(k) {
                m.insert(k.into(), v.clone());
            }
        }
        d.insert("dovi".into(), Value::Object(m));
    }
    Value::Object(d)
}

/// 把 ffprobe 的 JSON 输出规范化。
pub fn normalize(raw: &Value) -> Value {
    let streams: Vec<Value> = raw["streams"]
        .as_array()
        .map(|a| a.iter().map(stream).collect())
        .unwrap_or_default();
    let fmt = &raw["format"];
    let chapters: Vec<Value> = raw["chapters"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let f = |k: &str| parse_f64(&c[k]).unwrap_or_default();
                    json!({
                        "start_s": round_to(f("start_time"), 3),
                        "end_s": round_to(f("end_time"), 3),
                        "title": c["tags"]["title"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "format_name": fmt["format_name"],
        "nb_streams": fmt["nb_streams"],
        "duration_s": parse_f64(&fmt["duration"]).map_or(Value::Null, |d| round_to(d, 1)),
        "streams": streams,
        "chapters": chapters,
    })
}

/// 运行 ffprobe 并返回规范化结果。
///
/// # Errors
///
/// ffprobe 无法启动时 `MEDIA_FFMPEG_MISSING`；退出码非 0 或输出不是 JSON 时 `MEDIA_FFMPEG_FAILED`。
pub async fn probe_file(ffprobe: &Path, input: &Path) -> Result<Value, CoreError> {
    run(ffprobe, &ARGS, input).await.map(|raw| normalize(&raw))
}

/// 运行 ffprobe，返回它输出的 JSON。
///
/// # Errors
///
/// 同 [`probe_file`]。
pub(crate) async fn run(ffprobe: &Path, args: &[&str], input: &Path) -> Result<Value, CoreError> {
    let out = crate::spawn::command(ffprobe)
        .args(args)
        .arg(input)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| {
            CoreError::new(ErrorCode::MediaFfmpegMissing, format!("spawn ffprobe: {e}"))
                .with("program", "ffprobe")
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(CoreError::new(
            ErrorCode::MediaFfmpegFailed,
            format!("ffprobe failed: {}", crate::runner::tail_chars(&err, 2048)),
        )
        .with("program", "ffprobe")
        .with("exit_code", out.status.code().unwrap_or(-1)));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| {
        CoreError::new(ErrorCode::MediaFfmpegFailed, format!("ffprobe output: {e}"))
            .with("program", "ffprobe")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_keeps_selected_fields() {
        let raw = json!({
            "streams": [{
                "index": 0, "codec_type": "video", "codec_name": "hevc", "codec_tag_string": "hvc1",
                "extra": 1, "disposition": {"default": 1, "attached_pic": 0},
                "tags": {"LANGUAGE": "chi", "handler_name": "x"},
                "side_data_list": [{"side_data_type": "DOVI configuration record", "dv_profile": 8, "dv_level": 6, "junk": 1}]
            }, {"index": 1, "codec_type": "audio"}],
            "format": {"format_name": "mov,mp4", "nb_streams": 2, "duration": "3.0464"},
            "chapters": [{"start_time": "0.000000", "end_time": "1.0004", "tags": {"title": "一"}}]
        });
        let n = normalize(&raw);
        assert_eq!(n["duration_s"], 3.0);
        assert_eq!(n["streams"][0]["disposition"], json!(["default"]));
        assert_eq!(n["streams"][0]["tags"], json!({"language": "chi"}));
        assert_eq!(
            n["streams"][0]["dovi"],
            json!({"dv_profile": 8, "dv_level": 6})
        );
        assert!(n["streams"][0].get("extra").is_none());
        assert!(n["streams"][1].get("dovi").is_none());
        assert_eq!(n["chapters"][0]["end_s"], 1.0);
        assert_eq!(n["chapters"][0]["title"], "一");
        let empty = normalize(&json!({}));
        assert_eq!(empty["duration_s"], Value::Null);
        assert_eq!(empty["streams"], json!([]));
    }

    #[tokio::test]
    async fn probe_missing_program() {
        let e = probe_file(Path::new("/definitely/not/ffprobe"), Path::new("x"))
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::MediaFfmpegMissing);
    }
}
