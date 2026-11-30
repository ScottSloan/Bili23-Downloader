//! 弹幕 ASS（P3 清单第 8 项；ADR-001"仅参考"：字体度量无法复刻，不做黄金比对）。
//!
//! 布局算法移植自 2.x `parse/additional/file/danmaku_ass.py`：
//! - 滚动弹幕（模式 1 / 2 / 3）按行分配轨道，一条弹幕能进某一行的条件是：前一条的尾部已经离开右边缘并留出最小间距，
//!   而且前一条的尾部到达左边缘时，这一条的头部还没追上它；
//! - 顶部（5）与底部（4）弹幕各自按行占用，直到显示结束；
//! - 分配不到行（满屏）的弹幕丢弃，避免重叠；模式 7、8（高级、代码弹幕）不输出。
//!
//! 与 2.x 的不同：2.x 用 Qt 的 `QFontMetrics` 量文字宽度与行高，3.x 没有字体栅格化，改为估算：
//! 全角字符（CJK、全角标点、表情等）按一个字号宽，其余按 0.55 个字号宽；行高按"字号 + 4"（2.x 是字体高度 + 4，
//! 常见中文字体的高度约等于像素字号）。

use crate::danmaku::DanmakuElem;
use crate::pyfmt::round_half_even;

/// ASS 弹幕的样式（对应 2.x 配置 `danmaku_style`，默认值相同）。
#[allow(clippy::struct_excessive_bools)] // 粗体、斜体、下划线、删除线是互相独立的字体开关
#[derive(Debug, Clone, PartialEq)]
pub struct DanmakuStyle {
    /// 字体名
    pub font: String,
    /// 字号（像素）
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
    /// 显示区域占画面高度的百分比
    pub display_area: u32,
    /// 不透明度百分比
    pub opacity: u32,
    /// 滚动弹幕的显示时长（秒）
    pub scroll_duration: f64,
    /// 顶部 / 底部弹幕的显示时长（秒）
    pub static_duration: f64,
    /// 同一行相邻滚动弹幕的最小间距（像素）
    pub min_gap: u32,
    /// 画面宽
    pub width: u32,
    /// 画面高
    pub height: u32,
}

impl Default for DanmakuStyle {
    fn default() -> Self {
        Self {
            font: "黑体".into(),
            font_size: 36,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            border: 1.0,
            shadow: 0.0,
            display_area: 60,
            opacity: 80,
            scroll_duration: 10.0,
            static_duration: 5.0,
            min_gap: 100,
            width: 1280,
            height: 720,
        }
    }
}

/// 是否按全角宽度计算。
fn is_wide(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD)
}

/// 估算文字的像素宽度（多行时取最宽的一行）。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 宽度远小于 u32 上限
pub fn text_width(text: &str, font_size: u32) -> u32 {
    let size = f64::from(font_size);
    text.lines()
        .map(|line| {
            let w: f64 = line
                .chars()
                .map(|c| if is_wide(c) { size } else { size * 0.55 })
                .sum();
            w.round() as u32
        })
        .max()
        .unwrap_or(0)
}

/// `Time.format_ass_time_by_ms`：`H:MM:SS.cc`（厘秒四舍六入五成双，满 100 记为 99）。
#[allow(clippy::cast_possible_truncation)]
pub fn ass_time_ms(ms: i64) -> String {
    let ms = ms.max(0);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    #[allow(clippy::cast_precision_loss)]
    let cs = (round_half_even((ms % 1000) as f64 / 10.0) as i64).min(99);
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

#[derive(Debug, Clone, Copy)]
#[allow(clippy::struct_field_names)] // 字段都描述"上一条"弹幕，与 2.x 的命名对应
struct ScrollTrack {
    last_stime: Option<f64>,
    last_duration: f64,
    last_width: f64,
    last_speed: f64,
}

impl ScrollTrack {
    const EMPTY: Self = Self {
        last_stime: None,
        last_duration: 0.0,
        last_width: 0.0,
        last_speed: 1.0,
    };

    fn can_fit(&self, stime: f64, speed: f64, screen_width: f64, min_gap: f64) -> bool {
        let Some(last) = self.last_stime else {
            return true;
        };
        // 条件 1：前一条的尾部离开右边缘，并保持最小间距
        let cond1 = stime >= last + (self.last_width + min_gap) / self.last_speed;
        // 条件 2：前一条尾部到达左边缘时，当前这条的头部还没到左边缘
        let cond2 = stime >= last + self.last_duration - (screen_width - min_gap) / speed;
        cond1 && cond2
    }
}

/// 把弹幕转换为 ASS。条目先按出现时间排序（稳定排序，同时出现的保持原有顺序）。
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // 像素与毫秒都远小于 2^52
pub fn to_ass(elems: &[DanmakuElem], title: &str, style: &DanmakuStyle) -> String {
    let mut sorted: Vec<&DanmakuElem> = elems.iter().collect();
    sorted.sort_by_key(|e| e.stime);

    let width = style.width.max(1);
    let height = style.height.max(1);
    let line_height = style.font_size + 4;
    let rows = ((f64::from(height) * f64::from(style.display_area) / 100.0)
        / f64::from(line_height)) as usize;
    let rows = rows.max(1);
    let scroll_ms = (style.scroll_duration * 1000.0) as i64;
    let static_ms = (style.static_duration * 1000.0) as i64;
    let mut scroll = vec![ScrollTrack::EMPTY; rows];
    let mut top: Vec<i64> = vec![-1; rows];
    let mut bottom: Vec<i64> = vec![-1; rows];

    let mut dialogues = Vec::new();
    for e in sorted {
        let duration = match e.mode {
            1..=3 => scroll_ms,
            4 | 5 => static_ms,
            _ => continue,
        };
        if e.text.is_empty() {
            continue;
        }
        let stime = i64::from(e.stime);
        let tw = text_width(&e.text, style.font_size);
        let label = match e.mode {
            1..=3 => {
                let speed = (f64::from(width) + f64::from(tw)) / duration.max(1) as f64;
                let row = scroll.iter().position(|t| {
                    t.can_fit(
                        stime as f64,
                        speed,
                        f64::from(width),
                        f64::from(style.min_gap),
                    )
                });
                row.map(|r| {
                    scroll[r] = ScrollTrack {
                        last_stime: Some(stime as f64),
                        last_duration: duration as f64,
                        last_width: f64::from(tw),
                        last_speed: speed,
                    };
                    let y = r as u32 * line_height;
                    format!("\\move({width},{y},-{tw},{y})")
                })
            }
            5 => top.iter().position(|end| stime >= *end).map(|r| {
                top[r] = stime + duration;
                let y = r as u32 * line_height;
                format!("\\an8\\pos({},{y})", width / 2)
            }),
            _ => bottom.iter().position(|end| stime >= *end).map(|r| {
                bottom[r] = stime + duration;
                let y = height.saturating_sub(r as u32 * line_height);
                format!("\\an2\\pos({},{y})", width / 2)
            }),
        };
        let Some(label) = label else {
            continue;
        };
        let color = if e.color == 0xFF_FFFF {
            String::new()
        } else {
            let c = e.color;
            let bgr = ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF);
            format!("\\c&H{bgr:06X}&")
        };
        // 换行在 ASS 中写作 \N
        let text = e.text.replace("\r\n", "\\N").replace('\n', "\\N");
        dialogues.push(format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{{{label}{color}}}{text}",
            ass_time_ms(stime),
            ass_time_ms(stime + duration)
        ));
    }

    let alpha = ((1.0 - f64::from(style.opacity.min(100)) / 100.0) * 255.0) as u32;
    let b = |v: bool| u8::from(v);
    let style_line = format!(
        "Style: Default,{font},{size},&H{a:02X}FFFFFF,&H{a:02X}0000FF,&H{a:02X}000000,&H{a:02X}000000,\
         {bold},{italic},{underline},{strike},100,100,0,0,1,{border},{shadow},7,0,0,0,1",
        font = style.font,
        size = style.font_size,
        a = alpha,
        bold = b(style.bold),
        italic = b(style.italic),
        underline = b(style.underline),
        strike = b(style.strike),
        border = fmt_num(style.border),
        shadow = fmt_num(style.shadow),
    );
    format!(
        "[Script Info]\n\
         ; Script generated by Bili23 Downloader\n\
         Title: {title}\n\
         ScriptType: v4.00+\n\
         WrapStyle: 2\n\
         Collisions: Normal\n\
         ScaledBorderAndShadow: yes\n\
         Aspect Ratio: {width}:{height}\n\
         YCbCr Matrix: TV.601\n\
         PlayResX: {width}\n\
         PlayResY: {height}\n\
         \n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, \
         Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, \
         MarginR, MarginV, Encoding\n\
         {style_line}\n\
         \n\
         [Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
         {}\n",
        dialogues.join("\n")
    )
}

/// 数字：整数不带小数点，其余保留原样（与 Python 的 `str(float)` 对整数值的区别无关紧要，ASS 两种都接受）。
fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dm(stime: i32, mode: i32, text: &str, color: u32) -> DanmakuElem {
        DanmakuElem {
            stime,
            mode,
            text: text.into(),
            color,
            ..DanmakuElem::default()
        }
    }

    #[test]
    fn widths_and_times() {
        assert_eq!(text_width("弹幕", 36), 72);
        assert_eq!(text_width("ab", 36), 40); // 2 × 19.8
        assert_eq!(text_width("", 36), 0);
        assert_eq!(ass_time_ms(0), "0:00:00.00");
        assert_eq!(ass_time_ms(3_723_456), "1:02:03.46");
        assert_eq!(ass_time_ms(999), "0:00:00.99"); // 99.9 → 100 → 99
        assert_eq!(ass_time_ms(-5), "0:00:00.00");
    }

    #[test]
    fn layout_is_deterministic() {
        let style = DanmakuStyle::default();
        // 两条同时出现的滚动弹幕进不同的行。"零"宽 36、速度 (1280+36)/10000 px/ms，
        // 同一行要等 (36+100)/0.1316 ≈ 1033 ms 后才能再进；2.4 秒的第三条可以回到第 1 行
        let elems = vec![
            dm(1000, 1, "第一条", 0xFF_FFFF),
            dm(0, 1, "零", 0xFF_0000),
            dm(1000, 1, "第二条", 0xFF_FFFF),
            dm(2400, 1, "第三条", 0xFF_FFFF),
            dm(500, 5, "顶部", 0x00_FF00),
            dm(600, 5, "顶部二", 0xFF_FFFF),
            dm(700, 4, "底部", 0xFF_FFFF),
            dm(800, 7, "高级弹幕不输出", 0xFF_FFFF),
            dm(900, 1, "", 0xFF_FFFF),
            dm(950, 1, "换\n行", 0xFF_FFFF),
        ];
        let ass = to_ass(&elems, "标题", &style);
        let lines: Vec<&str> = ass.lines().filter(|l| l.starts_with("Dialogue:")).collect();
        assert_eq!(
            lines,
            [
                "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\\move(1280,0,-36,0)\\c&H0000FF&}零",
                "Dialogue: 0,0:00:00.50,0:00:05.50,Default,,0,0,0,,{\\an8\\pos(640,0)\\c&H00FF00&}顶部",
                "Dialogue: 0,0:00:00.60,0:00:05.60,Default,,0,0,0,,{\\an8\\pos(640,40)}顶部二",
                "Dialogue: 0,0:00:00.70,0:00:05.70,Default,,0,0,0,,{\\an2\\pos(640,720)}底部",
                "Dialogue: 0,0:00:00.95,0:00:10.95,Default,,0,0,0,,{\\move(1280,40,-36,40)}换\\N行",
                "Dialogue: 0,0:00:01.00,0:00:11.00,Default,,0,0,0,,{\\move(1280,80,-108,80)}第一条",
                "Dialogue: 0,0:00:01.00,0:00:11.00,Default,,0,0,0,,{\\move(1280,120,-108,120)}第二条",
                "Dialogue: 0,0:00:02.40,0:00:12.40,Default,,0,0,0,,{\\move(1280,0,-108,0)}第三条",
            ]
        );
        assert!(ass.contains("Title: 标题\n"));
        assert!(ass.contains("PlayResX: 1280\nPlayResY: 720\n"));
        assert!(ass.contains(
            "Style: Default,黑体,36,&H32FFFFFF,&H320000FF,&H32000000,&H32000000,0,0,0,0,100,100,0,0,1,1.0,0.0,7,0,0,0,1"
        ));
        // 再算一次结果相同
        assert_eq!(to_ass(&elems, "标题", &style), ass);
    }

    #[test]
    fn full_screen_drops_danmaku() {
        let style = DanmakuStyle {
            height: 40,
            display_area: 100,
            ..DanmakuStyle::default()
        };
        // 只有 1 行：同时出现的第二条滚动弹幕、第二条顶部弹幕都被丢弃
        let elems = vec![
            dm(0, 1, "一", 0xFF_FFFF),
            dm(0, 1, "二", 0xFF_FFFF),
            dm(0, 5, "顶", 0xFF_FFFF),
            dm(10, 5, "顶二", 0xFF_FFFF),
            dm(6000, 5, "顶三", 0xFF_FFFF),
        ];
        let ass = to_ass(&elems, "t", &style);
        let n = ass.lines().filter(|l| l.starts_with("Dialogue:")).count();
        assert_eq!(n, 3);
        assert!(!ass.contains("}二"));
        assert!(!ass.contains("}顶二"));
        assert!(ass.contains("}顶三"));
    }
}
