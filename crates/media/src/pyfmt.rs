//! 与 Python 行为对齐的数值与文本工具。2.x 的产物直接由 Python 的格式化规则决定，3.x 必须逐字节复现（ADR-001）。

/// Python 的 `round(x)`：四舍六入五成双。
pub fn round_half_even(x: f64) -> f64 {
    x.round_ties_even()
}

/// Python 的 `int(x)`：向零截断。
#[allow(clippy::cast_possible_truncation)] // 时间、计数都远小于 i64 的范围
pub fn trunc(x: f64) -> i64 {
    x.trunc() as i64
}

/// Python 的浮点 `a // b`（`b > 0`）：`(a - a % b) / b` 再向下取整。
pub fn floor_div(a: f64, b: f64) -> f64 {
    let m = py_mod(a, b);
    ((a - m) / b).floor()
}

/// Python 的浮点 `a % b`（结果与除数同号）。
pub fn py_mod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && (m < 0.0) != (b < 0.0) {
        m + b
    } else {
        m
    }
}

/// Python 的 `repr(float)`：最短往返表示；指数小于 -4 或不小于 16 时用科学计数法（`1e-07`、`1e+16`）。
///
/// # Panics
///
/// 不会 panic：内部解析的是 Rust 自己用 `{:e}` 格式化出的文本。
pub fn float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    // Rust 的 `{:e}` 给出最短往返的有效数字，例如 `1.5e3`、`1e-7`
    let sci = format!("{x:e}");
    let (mantissa, exp) = sci.split_once('e').expect("{:e} 必有 e");
    let exp: i32 = exp.parse().expect("指数是整数");
    let (sign, mantissa) = mantissa
        .strip_prefix('-')
        .map_or(("", mantissa), |m| ("-", m));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    if (-4..16).contains(&exp) {
        let len = i32::try_from(digits.len()).expect("f64 最多 17 位有效数字");
        let point = exp + 1; // 小数点在第几位数字之后
        let body = if point <= 0 {
            format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
        } else if point >= len {
            format!(
                "{digits}{}.0",
                "0".repeat((point - len).unsigned_abs() as usize)
            )
        } else {
            let (int_part, frac_part) = digits.split_at(point.unsigned_abs() as usize);
            format!("{int_part}.{frac_part}")
        };
        format!("{sign}{body}")
    } else {
        let m = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits
        };
        let es = if exp < 0 { '-' } else { '+' };
        format!("{sign}{m}e{es}{:02}", exp.unsigned_abs())
    }
}

/// Python 的 `str.isspace()` 所认的空白（比 Rust 的 `char::is_whitespace` 多了 `\x1c`～`\x1f`）。
pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python 的 `str.strip()`。
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_matches_python() {
        for (x, s) in [
            (1.0, "1.0"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.5, "1.5"),
            (0.1, "0.1"),
            (59.999, "59.999"),
            (1e-7, "1e-07"),
            (0.0001, "0.0001"),
            (1e16, "1e+16"),
            (1.5e16, "1.5e+16"),
            (123_456.0, "123456.0"),
            (-2.5, "-2.5"),
            (1e22, "1e+22"),
            (f64::NAN, "nan"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
        ] {
            assert_eq!(float_repr(x), s, "{x}");
        }
    }

    #[test]
    #[allow(clippy::float_cmp)] // 这些值都能精确表示
    fn arithmetic() {
        assert_eq!(round_half_even(2.5), 2.0);
        assert_eq!(round_half_even(3.5), 4.0);
        assert_eq!(trunc(-1.7), -1);
        assert_eq!(floor_div(125.5, 60.0), 2.0);
        assert_eq!(py_mod(125.5, 60.0), 5.5);
        assert_eq!(py_mod(-1.0, 60.0), 59.0);
        assert_eq!(py_strip("\u{1f} a \n"), "a");
        assert_eq!(py_strip("\u{3000}a"), "a");
    }
}
