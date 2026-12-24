//! 格式化器的类型检查与执行（草案 02 §3）。格式化器按书写顺序执行；类型不匹配在保存时就报错（见 `validate`）。

use jiff::tz::{Offset, TimeZone};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ast::{Formatter, TzSpec};
use crate::sanitize::is_forbidden;
use crate::value::{Value, VarType};

/// 格式化器链的错误（稳定代码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FormatErrorKind {
    /// 格式化器不适用于当前值的类型
    TypeMismatch,
    /// 时间变量没有经过 `date` 格式化器
    TimeWithoutDate,
    /// `date` 模式串中含有文件名非法字符
    IllegalCharInPattern,
    /// `tz` 写在了 `date` 之后（此时值已经是文本）
    TzAfterDate,
}

/// 格式化器链中的错误及其位置（第几个格式化器；`None` 表示链的末尾）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatError {
    /// 种类
    pub kind: FormatErrorKind,
    /// 第几个格式化器
    pub index: Option<usize>,
}

/// 链中间的值类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Text,
    Int,
    Time,
}

const fn flow(t: VarType) -> Flow {
    match t {
        VarType::Text => Flow::Text,
        VarType::Int => Flow::Int,
        VarType::Time => Flow::Time,
    }
}

/// 静态检查格式化器链，返回最终类型是否为可输出的文本 / 整数。
///
/// # Errors
///
/// 链不合法时返回 [`FormatError`]：类型不匹配、时间变量缺少 `date`、模式串中有非法字符、`tz` 写在 `date` 之后。
pub fn check(ty: VarType, chain: &[Formatter]) -> Result<(), FormatError> {
    let mut cur = flow(ty);
    for (i, f) in chain.iter().enumerate() {
        let err = |kind| FormatError {
            kind,
            index: Some(i),
        };
        cur = match (f, cur) {
            (Formatter::Default { .. }, c) => c,
            (Formatter::Tz { .. }, Flow::Time) => Flow::Time,
            (Formatter::Tz { .. }, Flow::Text)
                if chain[..i]
                    .iter()
                    .any(|f| matches!(f, Formatter::Date { .. })) =>
            {
                return Err(err(FormatErrorKind::TzAfterDate));
            }
            (Formatter::Date { pattern }, Flow::Time) => {
                if pattern.chars().any(is_forbidden) {
                    return Err(err(FormatErrorKind::IllegalCharInPattern));
                }
                Flow::Text
            }
            (Formatter::Offset { .. }, Flow::Int) => Flow::Int,
            (Formatter::Pad { .. }, Flow::Int)
            | (
                Formatter::Truncate { .. }
                | Formatter::Replace { .. }
                | Formatter::Upper
                | Formatter::Lower,
                Flow::Text,
            ) => Flow::Text,
            _ => return Err(err(FormatErrorKind::TypeMismatch)),
        };
    }
    if cur == Flow::Time {
        return Err(FormatError {
            kind: FormatErrorKind::TimeWithoutDate,
            index: None,
        });
    }
    Ok(())
}

/// 把时区设置换成 jiff 的时区。`local` 取渲染上下文给出的本地时区。
pub fn time_zone(tz: TzSpec, local: &TimeZone) -> TimeZone {
    match tz {
        TzSpec::Local => local.clone(),
        TzSpec::Fixed(secs) => Offset::from_seconds(secs).map_or(TimeZone::UTC, TimeZone::fixed),
    }
}

/// 按受限 token 格式化时间。
pub fn format_date(ts: jiff::Timestamp, tz: &TimeZone, pattern: &str) -> String {
    let dt = tz.to_datetime(ts);
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let starts = |i: usize, tok: &str| {
        let t: Vec<char> = tok.chars().collect();
        chars.len() >= i + t.len() && chars[i..i + t.len()] == t[..]
    };
    while i < chars.len() {
        let (text, len) = if starts(i, "YYYY") {
            (format!("{:04}", dt.year()), 4)
        } else if starts(i, "YY") {
            (format!("{:02}", dt.year().rem_euclid(100)), 2)
        } else if starts(i, "MM") {
            (format!("{:02}", dt.month()), 2)
        } else if starts(i, "M") {
            (dt.month().to_string(), 1)
        } else if starts(i, "DD") {
            (format!("{:02}", dt.day()), 2)
        } else if starts(i, "D") {
            (dt.day().to_string(), 1)
        } else if starts(i, "HH") {
            (format!("{:02}", dt.hour()), 2)
        } else if starts(i, "mm") {
            (format!("{:02}", dt.minute()), 2)
        } else if starts(i, "ss") {
            (format!("{:02}", dt.second()), 2)
        } else {
            (chars[i].to_string(), 1)
        };
        out.push_str(&text);
        i += len;
    }
    out
}

fn pad(n: i64, width: u32, fill: char) -> String {
    let width = width as usize;
    let digits = n.unsigned_abs().to_string();
    if fill == '0' {
        // 与 Python 的 `{n:0Nd}` 一致：符号在补零之前
        let sign = if n < 0 { "-" } else { "" };
        let body = width.saturating_sub(sign.len());
        format!("{sign}{digits:0>body$}")
    } else {
        let s = n.to_string();
        let count = width.saturating_sub(s.chars().count());
        let mut out: String = std::iter::repeat_n(fill, count).collect();
        out.push_str(&s);
        out
    }
}

/// 中间值。
#[derive(Debug, Clone)]
enum Cur {
    Text(String),
    Int(i64),
    Time(jiff::Timestamp, TimeZone),
}

/// 执行格式化器链。链已经通过 [`check`]；返回 `None` 表示变量为空（且没有 `default`）。
///
/// # Errors
///
/// 链没有先通过 [`check`] 时，可能返回 [`FormatError`]。
pub fn apply(
    value: Option<Value>,
    chain: &[Formatter],
    local: &TimeZone,
) -> Result<Option<String>, FormatError> {
    let mut cur = value.map(|v| match v {
        Value::Text(s) => Cur::Text(s),
        Value::Int(n) => Cur::Int(n),
        Value::Time(t) => Cur::Time(t, local.clone()),
    });
    for (i, f) in chain.iter().enumerate() {
        let mismatch = FormatError {
            kind: FormatErrorKind::TypeMismatch,
            index: Some(i),
        };
        cur = match (f, cur) {
            (Formatter::Default { text }, None) => Some(Cur::Text(text.clone())),
            (_, None) => None,
            (Formatter::Default { .. }, Some(c)) => Some(c),
            (Formatter::Tz { tz }, Some(Cur::Time(t, _))) => {
                Some(Cur::Time(t, time_zone(*tz, local)))
            }
            (Formatter::Date { pattern }, Some(Cur::Time(t, tz))) => {
                Some(Cur::Text(format_date(t, &tz, pattern)))
            }
            (Formatter::Pad { width, fill }, Some(Cur::Int(n))) => {
                Some(Cur::Text(pad(n, *width, *fill)))
            }
            (Formatter::Offset { delta }, Some(Cur::Int(n))) => {
                Some(Cur::Int(n.saturating_add(*delta)))
            }
            (Formatter::Truncate { max, ellipsis }, Some(Cur::Text(s))) => {
                let max = *max as usize;
                if s.chars().count() > max {
                    let mut t: String = s.chars().take(max).collect();
                    t.push_str(ellipsis.as_deref().unwrap_or(""));
                    Some(Cur::Text(t))
                } else {
                    Some(Cur::Text(s))
                }
            }
            (Formatter::Replace { from, to }, Some(Cur::Text(s))) => {
                Some(Cur::Text(if from.is_empty() {
                    s
                } else {
                    s.replace(from.as_str(), to)
                }))
            }
            (Formatter::Upper, Some(Cur::Text(s))) => Some(Cur::Text(s.to_ascii_uppercase())),
            (Formatter::Lower, Some(Cur::Text(s))) => Some(Cur::Text(s.to_ascii_lowercase())),
            _ => return Err(mismatch),
        };
    }
    match cur {
        None => Ok(None),
        Some(Cur::Text(s)) => Ok(Some(s)),
        Some(Cur::Int(n)) => Ok(Some(n.to_string())),
        Some(Cur::Time(..)) => Err(FormatError {
            kind: FormatErrorKind::TimeWithoutDate,
            index: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts() -> jiff::Timestamp {
        // 2026-03-07 08:09:10 +08:00
        jiff::Timestamp::from_second(1_772_842_150).unwrap()
    }

    fn cst() -> TimeZone {
        TimeZone::fixed(Offset::from_hours(8).unwrap())
    }

    #[test]
    fn date_tokens() {
        let tz = cst();
        assert_eq!(
            format_date(ts(), &tz, "YYYY-MM-DD_HH-mm-ss"),
            "2026-03-07_08-09-10"
        );
        assert_eq!(format_date(ts(), &tz, "YYYY年MM月DD日"), "2026年03月07日");
        assert_eq!(format_date(ts(), &tz, "YYMMDD"), "260307");
        assert_eq!(format_date(ts(), &tz, "M/D"), "3/7");
        assert_eq!(
            format_date(ts(), &tz, "YYYY-MM-DD HH_mm_ss"),
            "2026-03-07 08_09_10"
        );
        assert_eq!(format_date(ts(), &TimeZone::UTC, "HH"), "00");
        assert_eq!(format_date(ts(), &tz, "Y x"), "Y x");
    }

    #[test]
    fn check_chains() {
        use Formatter as F;
        let date = F::Date {
            pattern: "YYYY".into(),
        };
        assert!(check(VarType::Time, &[F::Tz { tz: TzSpec::Local }, date.clone()]).is_ok());
        assert_eq!(
            check(VarType::Time, &[]).unwrap_err().kind,
            FormatErrorKind::TimeWithoutDate
        );
        assert_eq!(
            check(VarType::Time, &[F::Tz { tz: TzSpec::Local }])
                .unwrap_err()
                .index,
            None
        );
        assert_eq!(
            check(
                VarType::Time,
                &[F::Date {
                    pattern: "HH:mm".into()
                }]
            )
            .unwrap_err()
            .kind,
            FormatErrorKind::IllegalCharInPattern
        );
        assert_eq!(
            check(VarType::Time, &[date.clone(), F::Tz { tz: TzSpec::Local }])
                .unwrap_err()
                .kind,
            FormatErrorKind::TzAfterDate
        );
        assert!(
            check(
                VarType::Int,
                &[
                    F::Offset { delta: 1 },
                    F::Pad {
                        width: 2,
                        fill: '0'
                    },
                    F::Upper
                ]
            )
            .is_ok()
        );
        let e = check(
            VarType::Text,
            &[F::Pad {
                width: 2,
                fill: '0',
            }],
        )
        .unwrap_err();
        assert_eq!((e.kind, e.index), (FormatErrorKind::TypeMismatch, Some(0)));
        assert!(
            check(
                VarType::Text,
                &[
                    F::Default { text: "x".into() },
                    F::Truncate {
                        max: 1,
                        ellipsis: None
                    }
                ]
            )
            .is_ok()
        );
        assert!(check(VarType::Int, &[]).is_ok());
        assert!(check(VarType::Text, &[F::Tz { tz: TzSpec::Local }]).is_err());
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 逐个格式化器的用例清单
    fn apply_chains() {
        use Formatter as F;
        let local = cst();
        let int = |n| Some(Value::Int(n));
        assert_eq!(
            apply(
                int(7),
                &[F::Pad {
                    width: 3,
                    fill: '0'
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "007"
        );
        assert_eq!(
            apply(
                int(-7),
                &[F::Pad {
                    width: 3,
                    fill: '0'
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "-07"
        );
        assert_eq!(
            apply(
                int(7),
                &[F::Pad {
                    width: 4,
                    fill: '?'
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "???7"
        );
        assert_eq!(
            apply(
                int(12_345),
                &[F::Pad {
                    width: 2,
                    fill: '0'
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "12345"
        );
        assert_eq!(
            apply(int(1), &[F::Offset { delta: 1 }], &local)
                .unwrap()
                .unwrap(),
            "2"
        );
        assert_eq!(
            apply(int(i64::MAX), &[F::Offset { delta: 1 }], &local)
                .unwrap()
                .unwrap(),
            i64::MAX.to_string()
        );
        let text = |s: &str| Some(Value::Text(s.into()));
        let t = [F::Truncate {
            max: 2,
            ellipsis: Some("…".into()),
        }];
        assert_eq!(
            apply(text("中文标题"), &t, &local).unwrap().unwrap(),
            "中文…"
        );
        assert_eq!(apply(text("中"), &t, &local).unwrap().unwrap(), "中");
        assert_eq!(
            apply(
                text("abc"),
                &[F::Truncate {
                    max: 1,
                    ellipsis: None
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "a"
        );
        let r = [F::Replace {
            from: "【官方】".into(),
            to: String::new(),
        }];
        assert_eq!(
            apply(text("【官方】标题"), &r, &local).unwrap().unwrap(),
            "标题"
        );
        let r = [F::Replace {
            from: String::new(),
            to: "x".into(),
        }];
        assert_eq!(apply(text("ab"), &r, &local).unwrap().unwrap(), "ab");
        assert_eq!(
            apply(text("aÄb"), &[F::Upper], &local).unwrap().unwrap(),
            "AÄB"
        );
        assert_eq!(
            apply(text("AB"), &[F::Lower], &local).unwrap().unwrap(),
            "ab"
        );
        let d = [F::Default { text: "无".into() }, F::Upper];
        assert_eq!(apply(None, &d, &local).unwrap().unwrap(), "无");
        assert_eq!(apply(text("x"), &d, &local).unwrap().unwrap(), "X");
        assert_eq!(apply(None, &[F::Upper], &local).unwrap(), None);
        let time = Some(Value::Time(ts()));
        let chain = [
            F::Tz {
                tz: TzSpec::Fixed(0),
            },
            F::Date {
                pattern: "HH".into(),
            },
        ];
        assert_eq!(apply(time.clone(), &chain, &local).unwrap().unwrap(), "00");
        assert_eq!(
            apply(
                time.clone(),
                &[F::Date {
                    pattern: "HH".into()
                }],
                &local
            )
            .unwrap()
            .unwrap(),
            "08"
        );
        assert_eq!(
            apply(time, &[], &local).unwrap_err().kind,
            FormatErrorKind::TimeWithoutDate
        );
        assert_eq!(
            apply(text("x"), &[F::Offset { delta: 1 }], &local)
                .unwrap_err()
                .index,
            Some(0)
        );
    }

    #[test]
    fn tz_conversion() {
        let local = cst();
        assert_eq!(time_zone(TzSpec::Local, &local), local);
        assert_eq!(time_zone(TzSpec::Fixed(0), &local), TimeZone::UTC);
        assert_eq!(
            time_zone(TzSpec::Fixed(10_000_000), &local),
            TimeZone::UTC,
            "越界的偏移退回 UTC"
        );
    }
}
