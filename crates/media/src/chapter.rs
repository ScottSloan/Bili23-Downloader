//! 章节：B 站 `view_points` → FFmpeg 的 ffmetadata（ADR-001 必须等价）。对照 2.x `parse/additional/chapter.py:41-75`。

use serde_json::Value;

use crate::pyfmt::trunc;

/// ffmetadata 中 `= ; # \` 和换行要转义。
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "=;#\\\n".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn secs(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_f64).map_or(0, trunc)
}

/// 生成 ffmetadata。`to <= from` 时用下一段的起点兜底，没有下一段时用视频总时长；仍无法确定时跳过该段。
pub fn to_ffmetadata(view_points: &[Value], duration_secs: i64) -> String {
    let mut lines: Vec<String> = vec![";FFMETADATA1".into(), String::new()];
    for (i, vp) in view_points.iter().enumerate() {
        let start = secs(vp, "from");
        let mut end = secs(vp, "to");
        if end <= start {
            end = view_points
                .get(i + 1)
                .map_or(duration_secs, |next| secs(next, "from"));
            if end <= start {
                continue;
            }
        }
        lines.extend([
            "[CHAPTER]".into(),
            "TIMEBASE=1/1000".into(),
            format!("START={}", start * 1000),
            format!("END={}", end * 1000),
            format!(
                "title={}",
                escape(
                    vp.get("content")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                )
            ),
            String::new(),
        ]);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty() {
        assert_eq!(to_ffmetadata(&[], 10), ";FFMETADATA1\n");
        assert_eq!(escape("a=b"), "a\\=b");
    }
}
