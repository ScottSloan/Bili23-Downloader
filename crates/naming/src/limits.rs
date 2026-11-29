//! 平台限制（草案 02 §5.3，3.x 新增）。默认按最严格的规则处理，保证三个平台的结果一致。
//!
//! - Windows 保留名（不区分大小写，带扩展名也算）：在主名后追加 `_`，例如 `CON` → `CON_`、`nul.txt` → `nul_.txt`；
//! - 单个路径段：不超过 255 字节（UTF-8）且不超过 255 个 UTF-16 单元；文件基名还要给后缀预留空间；
//! - "兼容 260 路径"（W5，默认开启）：完整路径（下载根目录 + 相对路径 + 后缀）尽量控制在 240 个 UTF-16 单元以内，
//!   先截断文件基名，再从最深的目录层往上依次截断；
//! - 截断保留前面的部分，末尾追加 `…`，结果是确定的。

use serde::{Deserialize, Serialize};

use crate::sanitize::trim_segment;

/// 单个路径段的上限（字节与 UTF-16 单元都不超过它）。
pub const SEGMENT_MAX: usize = 255;
/// "兼容 260 路径"的完整路径预算（UTF-16 单元）。
pub const COMPAT_PATH_BUDGET: usize = 240;
/// 截断时每一层至少保留的字符数。
pub const MIN_KEEP_CHARS: usize = 16;
/// 截断时追加的省略符。
pub const ELLIPSIS: char = '…';

/// 平台限制的选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitOptions {
    /// "兼容 260 路径"（W5：默认开启）
    pub compat_260: bool,
    /// 下载根目录（用来计算完整路径的长度；未知时留空）
    pub root: String,
    /// 本组产物中最长的后缀（例如 `.弹幕.ass`），文件基名要为它预留空间
    pub reserved_suffix: String,
}

impl Default for LimitOptions {
    fn default() -> Self {
        Self {
            compat_260: true,
            root: String::new(),
            reserved_suffix: String::new(),
        }
    }
}

/// 处理平台限制时发生的改写，供预览诊断使用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LimitEvent {
    /// Windows 保留名已改写
    ReservedName {
        /// 段下标
        segment: usize,
    },
    /// 段被截断
    Truncated {
        /// 段下标
        segment: usize,
        /// 截断前的字符数
        from_chars: usize,
        /// 截断后保留的字符数（不含省略符）
        kept_chars: usize,
    },
    /// 根目录本身已经超出 260 预算，无法再截断到预算以内
    RootTooLong {
        /// 截断后的完整路径长度（UTF-16 单元）
        total_utf16: usize,
    },
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL"];

/// 段名的主名（第一个 `.` 之前的部分）是否是 Windows 保留名。
pub fn is_reserved_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        return true;
    }
    let b = upper.as_bytes();
    b.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && (b'1'..=b'9').contains(&b[3])
}

fn fix_reserved(segment: &str) -> String {
    match segment.find('.') {
        Some(i) => format!("{}_{}", &segment[..i], &segment[i..]),
        None => format!("{segment}_"),
    }
}

/// 截断到 `max_bytes` 字节且 `max_utf16` 个 UTF-16 单元以内（已含省略符）。返回 `None` 表示不需要截断。
fn truncate_to(s: &str, max_bytes: usize, max_utf16: usize) -> Option<(String, usize)> {
    if s.len() <= max_bytes && utf16_len(s) <= max_utf16 {
        return None;
    }
    let budget_bytes = max_bytes.saturating_sub(ELLIPSIS.len_utf8());
    let budget_utf16 = max_utf16.saturating_sub(1);
    let (mut bytes, mut units, mut kept) = (0, 0, String::new());
    for c in s.chars() {
        if bytes + c.len_utf8() > budget_bytes || units + c.len_utf16() > budget_utf16 {
            break;
        }
        bytes += c.len_utf8();
        units += c.len_utf16();
        kept.push(c);
    }
    let kept = trim_segment(&kept).to_owned();
    let kept_chars = kept.chars().count();
    Some((format!("{kept}{ELLIPSIS}"), kept_chars))
}

/// 对规范化之后的路径段施加平台限制。最后一段是文件基名。
pub fn apply(segments: &mut [String], opts: &LimitOptions) -> Vec<LimitEvent> {
    let mut events = Vec::new();
    let last = segments.len().saturating_sub(1);
    for (i, seg) in segments.iter_mut().enumerate() {
        if is_reserved_name(seg) {
            *seg = fix_reserved(seg);
            events.push(LimitEvent::ReservedName { segment: i });
        }
        let (rb, ru) = if i == last {
            (opts.reserved_suffix.len(), utf16_len(&opts.reserved_suffix))
        } else {
            (0, 0)
        };
        let from_chars = seg.chars().count();
        if let Some((t, kept_chars)) = truncate_to(
            seg,
            SEGMENT_MAX.saturating_sub(rb),
            SEGMENT_MAX.saturating_sub(ru),
        ) {
            *seg = t;
            events.push(LimitEvent::Truncated {
                segment: i,
                from_chars,
                kept_chars,
            });
        }
    }
    if opts.compat_260 {
        compat_260(segments, opts, &mut events);
    }
    events
}

fn total_len(segments: &[String], opts: &LimitOptions) -> usize {
    let root = utf16_len(&opts.root);
    let seps = if root > 0 {
        segments.len()
    } else {
        segments.len().saturating_sub(1)
    };
    root + seps
        + segments.iter().map(|s| utf16_len(s)).sum::<usize>()
        + utf16_len(&opts.reserved_suffix)
}

fn compat_260(segments: &mut [String], opts: &LimitOptions, events: &mut Vec<LimitEvent>) {
    // 先截文件基名，再从最深的目录层往上
    let order: Vec<usize> = (0..segments.len()).rev().collect();
    for i in order {
        let total = total_len(segments, opts);
        if total <= COMPAT_PATH_BUDGET {
            return;
        }
        let over = total - COMPAT_PATH_BUDGET;
        let seg = &segments[i];
        let len = utf16_len(seg);
        let chars = seg.chars().count();
        if chars <= MIN_KEEP_CHARS {
            continue;
        }
        let target = len.saturating_sub(over).max(MIN_KEEP_CHARS + 1);
        if let Some((t, kept_chars)) = truncate_to(seg, usize::MAX, target) {
            events.push(LimitEvent::Truncated {
                segment: i,
                from_chars: chars,
                kept_chars,
            });
            segments[i] = t;
        }
    }
    let total = total_len(segments, opts);
    if total > COMPAT_PATH_BUDGET {
        events.push(LimitEvent::RootTooLong { total_utf16: total });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(segs: &[&str], opts: &LimitOptions) -> (Vec<String>, Vec<LimitEvent>) {
        let mut v: Vec<String> = segs.iter().map(|s| (*s).to_owned()).collect();
        let e = apply(&mut v, opts);
        (v, e)
    }

    #[test]
    fn reserved_names() {
        for n in ["CON", "con", "Nul", "COM1", "lpt9", "AUX.txt", "CON .x"] {
            assert!(is_reserved_name(n), "{n}");
        }
        for n in ["CONSOLE", "COM0", "COM10", "LPT", "xCON", "", "COMa"] {
            assert!(!is_reserved_name(n), "{n}");
        }
        let (v, e) = run(&["CON", "nul.txt"], &LimitOptions::default());
        assert_eq!(v, ["CON_", "nul_.txt"]);
        assert_eq!(e.len(), 2);
    }

    #[test]
    fn segment_byte_limit() {
        let long = "长".repeat(300);
        let (v, e) = run(&[&long], &LimitOptions::default());
        assert!(v[0].len() <= SEGMENT_MAX);
        assert_eq!(v[0], format!("{}…", "长".repeat(84)));
        assert!(matches!(
            e[0],
            LimitEvent::Truncated {
                from_chars: 300,
                kept_chars: 84,
                ..
            }
        ));
        // 不截断时不产生事件
        let (v, e) = run(&["短"], &LimitOptions::default());
        assert_eq!(v, ["短"]);
        assert!(e.is_empty());
    }

    #[test]
    fn utf16_limit_for_astral_chars() {
        // 每个 emoji 4 字节、2 个 UTF-16 单元：字节限制更严
        let s = "😀".repeat(100);
        let (v, _) = run(
            &[&s],
            &LimitOptions {
                compat_260: false,
                ..LimitOptions::default()
            },
        );
        assert!(v[0].len() <= SEGMENT_MAX && utf16_len(&v[0]) <= SEGMENT_MAX);
        // ASCII 255 个正好不截
        let a = "a".repeat(255);
        let (v, e) = run(
            &["d", &a],
            &LimitOptions {
                compat_260: false,
                ..LimitOptions::default()
            },
        );
        assert_eq!(v[1].len(), 255);
        assert!(e.is_empty());
    }

    #[test]
    fn reserved_suffix_on_basename_only() {
        let a = "a".repeat(250);
        let opts = LimitOptions {
            compat_260: false,
            reserved_suffix: ".弹幕.ass".into(),
            ..LimitOptions::default()
        };
        let (v, _) = run(&[&a, &a], &opts);
        assert_eq!(v[0].len(), 250, "目录层不预留后缀");
        assert!(v[1].len() + opts.reserved_suffix.len() <= SEGMENT_MAX);
        assert!(v[1].ends_with('…'));
    }

    #[test]
    fn compat_260_truncates_basename_then_dirs() {
        let dir = "d".repeat(100);
        let base = "b".repeat(100);
        let opts = LimitOptions {
            root: "C:\\Downloads".into(),
            ..LimitOptions::default()
        };
        let (v, e) = run(&[&dir, &dir, &base], &opts);
        assert!(total_len(&v, &opts) <= COMPAT_PATH_BUDGET, "{v:?}");
        assert!(v[2].chars().count() < 100, "先截文件基名");
        assert!(e.iter().all(|x| matches!(x, LimitEvent::Truncated { .. })));
        // 结果确定
        let (v2, _) = run(&[&dir, &dir, &base], &opts);
        assert_eq!(v, v2);
        // 关闭时不做完整路径截断
        let off = LimitOptions {
            compat_260: false,
            ..opts.clone()
        };
        let (v3, e3) = run(&[&dir, &dir, &base], &off);
        assert_eq!(v3[2].len(), 100);
        assert!(e3.is_empty());
    }

    #[test]
    fn compat_260_root_too_long() {
        let opts = LimitOptions {
            root: "r".repeat(300),
            ..LimitOptions::default()
        };
        let (v, e) = run(&["short", "name"], &opts);
        assert_eq!(v, ["short", "name"], "短段不再截");
        assert!(matches!(e.last(), Some(LimitEvent::RootTooLong { .. })));
        let long = "x".repeat(200);
        let (v, e) = run(&[&long], &opts);
        assert_eq!(v[0].chars().count(), MIN_KEEP_CHARS + 1);
        assert!(matches!(e.last(), Some(LimitEvent::RootTooLong { .. })));
    }

    #[test]
    fn truncation_trims_trailing_dots() {
        let s = format!("{}{}", "a".repeat(250), ". . . . . . . .");
        let (v, _) = run(
            &[&s],
            &LimitOptions {
                compat_260: false,
                ..LimitOptions::default()
            },
        );
        assert!(v[0].ends_with("a…"), "{}", v[0]);
    }
}
