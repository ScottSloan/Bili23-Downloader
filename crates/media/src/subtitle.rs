//! 字幕：B 站字幕 JSON → srt / lrc / txt / json / ass（ADR-001 必须等价）。
//! 对照 2.x `parse/additional/subtitles.py:_to_*`、`file/subtitle_ass.py`、`util/format/time.py`。

use std::fmt::Write as _;

use serde_json::Value;

use crate::pyfmt::{float_repr, floor_div, py_mod, py_strip, round_half_even, trunc};

/// 字幕的一句。
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// 开始（秒）
    pub from: f64,
    /// 结束（秒）
    pub to: f64,
    /// 内容（可能含换行，原样输出）
    pub content: String,
}

/// 从 B 站字幕 JSON 中取出 `body`；缺失的字段按 2.x 的默认值（0、空串）处理。
pub fn cues(data: &Value) -> Vec<Cue> {
    data.get("body")
        .and_then(Value::as_array)
        .map(|body| {
            body.iter()
                .map(|item| Cue {
                    from: item.get("from").and_then(Value::as_f64).unwrap_or(0.0),
                    to: item.get("to").and_then(Value::as_f64).unwrap_or(0.0),
                    content: item
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `Time.format_srt_time`：`HH:MM:SS,mmm`。
pub fn srt_time(seconds: f64) -> String {
    let mut h = trunc(floor_div(seconds, 3600.0));
    let mut m = trunc(floor_div(py_mod(seconds, 3600.0), 60.0));
    let mut s = trunc(py_mod(seconds, 60.0));
    let mut ms = trunc(round_half_even((seconds - seconds.trunc()) * 1000.0));
    if ms == 1000 {
        s += 1;
        ms = 0;
    }
    if s >= 60 {
        m += s / 60;
        s %= 60;
    }
    if m >= 60 {
        h += m / 60;
        m %= 60;
    }
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// `Time.format_ass_time_by_seconds`：`H:MM:SS.cc`。
pub fn ass_time(seconds: f64) -> String {
    let mut h = trunc(seconds / 3600.0);
    let mut m = trunc(py_mod(seconds, 3600.0) / 60.0);
    let mut s = trunc(py_mod(seconds, 60.0));
    let mut cs = trunc(round_half_even((seconds - seconds.trunc()) * 100.0));
    if cs == 100 {
        s += 1;
        cs = 0;
    }
    if s >= 60 {
        m += s / 60;
        s %= 60;
    }
    if m >= 60 {
        h += m / 60;
        m %= 60;
    }
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

/// srt。
pub fn to_srt(data: &Value) -> String {
    let mut lines = Vec::new();
    for (i, c) in cues(data).iter().enumerate() {
        lines.push((i + 1).to_string());
        lines.push(format!("{} --> {}", srt_time(c.from), srt_time(c.to)));
        lines.push(format!("{}\n", c.content));
    }
    py_strip(&lines.join("\n")).to_owned()
}

/// lrc。
pub fn to_lrc(data: &Value) -> String {
    let lines: Vec<String> = cues(data)
        .iter()
        .map(|c| {
            let m = trunc(floor_div(c.from, 60.0));
            let s = py_mod(c.from, 60.0);
            format!("[{m:02}:{s:05.2}]{}", c.content)
        })
        .collect();
    py_strip(&lines.join("\n")).to_owned()
}

/// txt。
pub fn to_txt(data: &Value) -> String {
    let lines: Vec<String> = cues(data).into_iter().map(|c| c.content).collect();
    py_strip(&lines.join("\n")).to_owned()
}

/// json（原样输出，保留服务端的键顺序）。
pub fn to_json(data: &Value) -> String {
    crate::json::dumps_indent2(data)
}

/// ASS 字幕样式；默认值与 2.x 的 `DefaultValue.subtitle_style`（`util/common/config.py:135-165`）一致。
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // 与 ASS 的 Style 行一一对应
pub struct AssStyle {
    /// 字体
    pub font_name: String,
    /// 字号
    pub font_size: u32,
    /// 粗体
    pub bold: bool,
    /// 斜体
    pub italic: bool,
    /// 下划线
    pub underline: bool,
    /// 删除线
    pub strike: bool,
    /// 描边宽度
    pub border: f64,
    /// 阴影
    pub shadow: f64,
    /// 主颜色
    pub primary: String,
    /// 次颜色
    pub secondary: String,
    /// 描边颜色
    pub border_color: String,
    /// 阴影颜色
    pub shadow_color: String,
    /// 左边距
    pub margin_l: u32,
    /// 右边距
    pub margin_r: u32,
    /// 垂直边距
    pub margin_v: u32,
    /// 分辨率宽
    pub width: u32,
    /// 分辨率高
    pub height: u32,
    /// 对齐方式（小键盘位置）
    pub alignment: u8,
}

impl Default for AssStyle {
    fn default() -> Self {
        Self {
            font_name: "黑体".into(),
            font_size: 36,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            border: 1.0,
            shadow: 0.0,
            primary: "&H00FFFFFF".into(),
            secondary: "&H000000FF".into(),
            border_color: "&H00000000".into(),
            shadow_color: "&H00000000".into(),
            margin_l: 10,
            margin_r: 10,
            margin_v: 20,
            width: 1280,
            height: 720,
            alignment: 2,
        }
    }
}

/// ASS 对话文本：换行（`\r\n`、`\n`、`\r`）改为 ASS 的硬换行 `\N`（有意差异 D23；P4-05）。
pub fn ass_text(content: &str) -> String {
    content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\N")
}

/// ass（2.x `SubtitlesASS.generate`）。对话内容中的换行写成硬换行 `\N`（有意差异 D23：2.x 原样写出换行，
/// ASS 解析器会把第二行当成一条格式错误的新行；P4-05），其余与 2.x 一致。
pub fn to_ass(data: &Value, title: &str, style: &AssStyle) -> String {
    let b = |v: bool| u8::from(v);
    let mut s = String::new();
    let _ = write!(
        s,
        "[Script Info]\n; Script generated by Bili23 Downloader\n; http://bili23.scott-sloan.cn\nTitle: {title}\n\
         ScriptType: v4.00+\nWrapStyle: 2\nCollisions: Normal\nScaledBorderAndShadow: yes\nAspect Ratio: {w}:{h}\n\
         YCbCr Matrix: TV.601\nPlayResX: {w}\nPlayResY: {h}\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, \
         Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, \
         MarginR, MarginV, Encoding\n\
         Style: Default,{font},{size},{pc},{sc},{bc},{shc},{bold},{italic},{underline},{strike},100,100,0,0,1,{border},\
         {shadow},{align},{ml},{mr},{mv},1\n\n[Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        w = style.width,
        h = style.height,
        font = style.font_name,
        size = style.font_size,
        pc = style.primary,
        sc = style.secondary,
        bc = style.border_color,
        shc = style.shadow_color,
        bold = b(style.bold),
        italic = b(style.italic),
        underline = b(style.underline),
        strike = b(style.strike),
        border = float_repr(style.border),
        shadow = float_repr(style.shadow),
        align = style.alignment,
        ml = style.margin_l,
        mr = style.margin_r,
        mv = style.margin_v,
    );
    let dialogues: Vec<String> = cues(data)
        .iter()
        .map(|c| {
            format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{}",
                ass_time(c.from),
                ass_time(c.to),
                ass_text(&c.content)
            )
        })
        .collect();
    s.push_str(&dialogues.join("\n"));
    s.push('\n');
    s
}

/// B 站的语言标签 → MKV 字幕轨的 ISO 639-2 语言码（2.x `subtitles.py:LANGUAGE_CODE_MAP`）。
/// AI 字幕（`ai-xx`）去掉前缀再查；表中没有的原样返回（不用 `und` 兜底，避免丢掉已知的语言信息）。
pub fn iso639_2(lan: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("zh", "chi"),
        ("zh-cn", "chi"),
        ("zh-hans", "chi"),
        ("zh-hant", "chi"),
        ("zh-hk", "chi"),
        ("zh-tw", "chi"),
        ("en", "eng"),
        ("en-us", "eng"),
        ("en-gb", "eng"),
        ("ja", "jpn"),
        ("jp", "jpn"),
        ("ko", "kor"),
        ("es", "spa"),
        ("ar", "ara"),
        ("pt", "por"),
        ("fr", "fre"),
        ("de", "ger"),
        ("ru", "rus"),
        ("it", "ita"),
        ("vi", "vie"),
        ("th", "tha"),
        ("id", "ind"),
        ("ms", "may"),
        ("hi", "hin"),
        ("tr", "tur"),
        ("pl", "pol"),
        ("nl", "dut"),
        ("tl", "tgl"),
    ];
    let key = lan.to_ascii_lowercase();
    let find = |k: &str| {
        MAP.iter()
            .find(|(a, _)| *a == k)
            .map(|(_, b)| (*b).to_owned())
    };
    find(&key)
        .or_else(|| key.strip_prefix("ai-").and_then(find))
        .unwrap_or_else(|| lan.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(srt_time(0.0), "00:00:00,000");
        assert_eq!(srt_time(59.9996), "00:01:00,000");
        assert_eq!(srt_time(3599.9999), "01:00:00,000");
        assert_eq!(srt_time(3725.123), "01:02:05,123");
        assert_eq!(ass_time(59.999), "0:01:00.00");
        // D23：ASS 中的换行写成硬换行
        assert_eq!(ass_text("a\nb"), "a\\Nb");
        assert_eq!(ass_text("a\r\nb\rc"), "a\\Nb\\Nc");
        assert_eq!(ass_text("plain"), "plain");
        assert_eq!(ass_time(3599.996), "1:00:00.00");
        assert_eq!(ass_time(61.04), "0:01:01.04");
    }

    #[test]
    fn empty_and_missing() {
        let v = serde_json::json!({});
        assert_eq!(to_srt(&v), "");
        assert_eq!(to_lrc(&v), "");
        assert_eq!(to_txt(&v), "");
        let v = serde_json::json!({"body": [{}]});
        assert_eq!(
            cues(&v)[0],
            Cue {
                from: 0.0,
                to: 0.0,
                content: String::new()
            }
        );
        assert!(
            to_ass(&v, "t", &AssStyle::default())
                .ends_with("Dialogue: 0,0:00:00.00,0:00:00.00,Default,,0,0,0,,\n")
        );
    }

    #[test]
    fn language_codes() {
        assert_eq!(iso639_2("zh-CN"), "chi");
        assert_eq!(iso639_2("ai-es"), "spa");
        assert_eq!(iso639_2("AI-ZH"), "chi");
        assert_eq!(iso639_2("ase"), "ase");
        assert_eq!(iso639_2("ai-xx"), "ai-xx");
    }
}
