//! 清洗与路径段规范化（草案 02 §5.1、§5.2，**必须等价**，ADR-001）。
//!
//! 与 2.x 一致：
//! - 字段文本中的 `< > : " / \ | ? *` 以及控制字符 `\x00-\x1f` 一律替换为 `_`（2.x `file_name.py:72-77`）；
//! - 每个路径段去掉首尾的空格和点，空段丢弃，所有段都为空时返回 `_`（2.x `file_name.py:79-99`）。
//!
//! 3.x 额外对字面量也做同样的清洗（草案 02 §1 第 5 条）。

/// 清洗时替换成的字符。
pub const REPLACEMENT: char = '_';

/// 是否是需要清洗掉的字符。
pub const fn is_forbidden(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
}

/// 清洗一段文本；返回结果和被替换字符的位置（按字符计）。
pub fn sanitize(text: &str) -> (String, Vec<usize>) {
    let mut replaced = Vec::new();
    let out = text
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if is_forbidden(c) {
                replaced.push(i);
                REPLACEMENT
            } else {
                c
            }
        })
        .collect();
    (out, replaced)
}

/// 去掉首尾的 ASCII 空格和点（Python 的 `str.strip(" .")`）。
pub fn trim_segment(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '.')
}

/// 路径段规范化：逐段去掉首尾空格和点，丢弃空段；全部为空时返回 `["_"]`。
pub fn normalize_segments<I, S>(segments: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let out: Vec<String> = segments
        .into_iter()
        .map(|s| trim_segment(s.as_ref()).to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if out.is_empty() {
        vec![REPLACEMENT.to_string()]
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_reserved_and_control() {
        let (s, r) = sanitize("a<b>c:d\"e/f\\g|h?i*j");
        assert_eq!(s, "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(r.len(), 9);
        assert_eq!(sanitize("a\u{0}b\u{1f}c\nd\te").0, "a_b_c_d_e");
        assert_eq!(sanitize("🎬 ／ 全角＊符号？").0, "🎬 ／ 全角＊符号？");
        assert_eq!(sanitize("\u{7f}").0, "\u{7f}", "DEL 不在 2.x 的清洗范围内");
    }

    #[test]
    fn normalize() {
        assert_eq!(normalize_segments(["dir. ", "file ."]), ["dir", "file"]);
        assert_eq!(normalize_segments(["x", "", "y"]), ["x", "y"]);
        assert_eq!(normalize_segments(["..", "evil"]), ["evil"]);
        assert_eq!(normalize_segments(["..."]), ["_"]);
        assert_eq!(normalize_segments(Vec::<String>::new()), ["_"]);
        assert_eq!(
            normalize_segments(["　标题　"]),
            ["　标题　"],
            "只去 ASCII 空格"
        );
    }
}
