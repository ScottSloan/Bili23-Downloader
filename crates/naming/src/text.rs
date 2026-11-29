//! 文本语法（草案 02 §9；FirstOf 一般形式见 P1 执行清单 Q12）：AST 与文本一一对应，用于 CLI、导入导出与高级模式。
//!
//! | 语法 | 含义 |
//! |---|---|
//! | `{var}` | 变量 |
//! | `{var\|fmt:arg\|fmt}` | 变量加格式化器链；参数用 `:` 分隔 |
//! | `{a ?? b}` | FirstOf 的简写（只适用于不带格式化器的变量） |
//! | `[分支1\|分支2]` | FirstOf 的一般形式 |
//! | `<...>` | 可选段 |
//! | `<.../>` | 可选目录层（只能作为一整个目录层） |
//! | `/` | 目录分隔 |
//!
//! 转义：`{{`、`}}` 表示字面量的花括号；其余特殊字符 `< > [ ] | / \` 用反斜杠转义（`\<`、`\[`……）。
//! 【偏离】Q12 原定用 `[[`、`]]` 转义方括号，但"嵌套的 FirstOf 紧跟在开括号之后"（`[[{a}|{b}]|{c}]`）
//! 与转义无法区分，`<<`、`>>` 对嵌套可选段也有同样的问题，所以除花括号外统一改用反斜杠（P1 报告登记）。
//!
//! 格式化器参数中的 `:`、`|`、`}`、`\` 同样用反斜杠转义。

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::ast::{Formatter, Fragment, MAX_DEPTH, PathSegment, Template, TzSpec, VarRef};

/// 文本语法错误的种类（稳定代码，前端据此查文案）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextErrorKind {
    /// 花括号没有闭合
    UnclosedVar,
    /// 游离的 `}`
    StrayCloseBrace,
    /// 可选段没有闭合
    UnclosedOptional,
    /// 游离的 `>`
    StrayCloseAngle,
    /// FirstOf 没有闭合
    UnclosedFirstOf,
    /// 游离的 `]`
    StrayCloseBracket,
    /// 游离的 `|`
    StrayPipe,
    /// FirstOf 至少要有两个分支，且分支不能为空
    FirstOfArity,
    /// 可选段或 FirstOf 跨了目录层（可选目录层只能写成一整层 `<.../>`）
    SeparatorInGroup,
    /// 变量名不合法
    BadVarName,
    /// 未知的格式化器
    UnknownFormatter,
    /// 格式化器参数个数或取值不对
    BadFormatterArgs,
    /// `??` 简写中混入了格式化器
    BadShorthand,
    /// 反斜杠后面没有字符
    DanglingEscape,
    /// 嵌套超过上限
    TooDeep,
}

/// 文本语法错误。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("命名规则文本在第 {offset} 个字符处有误：{kind:?}")]
pub struct TextError {
    /// 种类
    pub kind: TextErrorKind,
    /// 出错位置（按字符计，从 0 开始）
    pub offset: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Term {
    End,
    Slash,
    SlashGt,
    Gt,
    Pipe,
    RBracket,
}

/// 当前序列遇到哪些字符时结束。
#[derive(Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)] // 一组互相独立的终止符开关，不是状态机
struct Stops {
    slash: bool,
    slash_gt: bool,
    gt: bool,
    pipe: bool,
    rbracket: bool,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

type PResult<T> = Result<T, TextError>;

/// 解析文本为 AST。
///
/// # Errors
///
/// 文本不合法时返回 [`TextError`]，带错误种类与字符位置。
pub fn parse(text: &str) -> PResult<Template> {
    let mut p = Parser {
        chars: text.chars().collect(),
        pos: 0,
    };
    let mut segments = Vec::new();
    loop {
        let (seg, more) = p.segment()?;
        segments.push(seg);
        if !more {
            break;
        }
    }
    Ok(Template { segments })
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.pos + n).copied()
    }

    const fn err(&self, kind: TextErrorKind) -> TextError {
        TextError {
            kind,
            offset: self.pos,
        }
    }

    /// 解析一个目录层；返回（层，后面是否还有层）。
    fn segment(&mut self) -> PResult<(PathSegment, bool)> {
        let mut fragments = Vec::new();
        if self.peek() == Some('<') {
            let start = self.pos;
            self.pos += 1;
            let (inner, term) = self.seq(
                Stops {
                    gt: true,
                    slash_gt: true,
                    ..Stops::default()
                },
                1,
            )?;
            if term == Term::SlashGt {
                let more = self.pos < self.chars.len();
                return Ok((
                    PathSegment {
                        optional: true,
                        fragments: inner,
                    },
                    more,
                ));
            }
            debug_assert_eq!(term, Term::Gt);
            let _ = start;
            fragments.push(Fragment::Optional { fragments: inner });
        }
        let (rest, term) = self.seq(
            Stops {
                slash: true,
                ..Stops::default()
            },
            0,
        )?;
        fragments.extend(rest);
        merge_literals(&mut fragments);
        Ok((
            PathSegment {
                optional: false,
                fragments,
            },
            term == Term::Slash,
        ))
    }

    fn seq(&mut self, stops: Stops, depth: usize) -> PResult<(Vec<Fragment>, Term)> {
        if depth > MAX_DEPTH {
            return Err(self.err(TextErrorKind::TooDeep));
        }
        let mut out = Vec::new();
        let mut lit = String::new();
        let flush = |lit: &mut String, out: &mut Vec<Fragment>| {
            if !lit.is_empty() {
                out.push(Fragment::literal(std::mem::take(lit)));
            }
        };
        loop {
            let Some(c) = self.peek() else {
                flush(&mut lit, &mut out);
                return if stops.slash {
                    Ok((out, Term::End))
                } else if stops.gt {
                    Err(self.err(TextErrorKind::UnclosedOptional))
                } else {
                    Err(self.err(TextErrorKind::UnclosedFirstOf))
                };
            };
            match c {
                '\\' => {
                    let Some(n) = self.peek_at(1) else {
                        return Err(self.err(TextErrorKind::DanglingEscape));
                    };
                    lit.push(n);
                    self.pos += 2;
                }
                '{' if self.peek_at(1) == Some('{') => {
                    lit.push('{');
                    self.pos += 2;
                }
                '}' if self.peek_at(1) == Some('}') => {
                    lit.push('}');
                    self.pos += 2;
                }
                '{' => {
                    flush(&mut lit, &mut out);
                    out.push(self.var(depth)?);
                }
                '}' => return Err(self.err(TextErrorKind::StrayCloseBrace)),
                '<' => {
                    flush(&mut lit, &mut out);
                    self.pos += 1;
                    let (inner, _) = self.seq(
                        Stops {
                            gt: true,
                            ..Stops::default()
                        },
                        depth + 1,
                    )?;
                    out.push(Fragment::Optional { fragments: inner });
                }
                '>' if stops.gt => {
                    self.pos += 1;
                    flush(&mut lit, &mut out);
                    return Ok((out, Term::Gt));
                }
                '>' => return Err(self.err(TextErrorKind::StrayCloseAngle)),
                '/' if stops.slash_gt && self.peek_at(1) == Some('>') => {
                    self.pos += 2;
                    flush(&mut lit, &mut out);
                    return Ok((out, Term::SlashGt));
                }
                '/' if stops.slash => {
                    self.pos += 1;
                    flush(&mut lit, &mut out);
                    return Ok((out, Term::Slash));
                }
                '/' => return Err(self.err(TextErrorKind::SeparatorInGroup)),
                '[' => {
                    flush(&mut lit, &mut out);
                    out.push(self.first_of(depth)?);
                }
                '|' if stops.pipe => {
                    self.pos += 1;
                    flush(&mut lit, &mut out);
                    return Ok((out, Term::Pipe));
                }
                '|' => return Err(self.err(TextErrorKind::StrayPipe)),
                ']' if stops.rbracket => {
                    self.pos += 1;
                    flush(&mut lit, &mut out);
                    return Ok((out, Term::RBracket));
                }
                ']' => return Err(self.err(TextErrorKind::StrayCloseBracket)),
                _ => {
                    lit.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn first_of(&mut self, depth: usize) -> PResult<Fragment> {
        let open = self.pos;
        self.pos += 1;
        let mut alternatives = Vec::new();
        loop {
            let (alt, term) = self.seq(
                Stops {
                    pipe: true,
                    rbracket: true,
                    ..Stops::default()
                },
                depth + 1,
            )?;
            if alt.is_empty() {
                return Err(TextError {
                    kind: TextErrorKind::FirstOfArity,
                    offset: open,
                });
            }
            alternatives.push(alt);
            if term == Term::RBracket {
                break;
            }
        }
        if alternatives.len() < 2 {
            return Err(TextError {
                kind: TextErrorKind::FirstOfArity,
                offset: open,
            });
        }
        Ok(Fragment::FirstOf { alternatives })
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(' ') {
            self.pos += 1;
        }
    }

    fn ident(&mut self) -> PResult<String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s: String = self.chars[start..self.pos].iter().collect();
        if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(TextError {
                kind: TextErrorKind::BadVarName,
                offset: start,
            });
        }
        Ok(s)
    }

    fn var(&mut self, depth: usize) -> PResult<Fragment> {
        self.pos += 1; // '{'
        let name = self.ident()?;
        self.skip_spaces();
        if self.peek() == Some('?') && self.peek_at(1) == Some('?') {
            if depth + 1 > MAX_DEPTH {
                return Err(self.err(TextErrorKind::TooDeep));
            }
            let mut alternatives = vec![vec![Fragment::var(name)]];
            while self.peek() == Some('?') && self.peek_at(1) == Some('?') {
                self.pos += 2;
                self.skip_spaces();
                alternatives.push(vec![Fragment::var(self.ident()?)]);
                self.skip_spaces();
            }
            return match self.peek() {
                Some('}') => {
                    self.pos += 1;
                    Ok(Fragment::FirstOf { alternatives })
                }
                Some('|') => Err(self.err(TextErrorKind::BadShorthand)),
                _ => Err(self.err(TextErrorKind::UnclosedVar)),
            };
        }
        let mut formatters = Vec::new();
        loop {
            match self.peek() {
                Some('}') => {
                    self.pos += 1;
                    return Ok(Fragment::Var(VarRef { name, formatters }));
                }
                Some('|') => {
                    self.pos += 1;
                    formatters.push(self.formatter()?);
                }
                _ => return Err(self.err(TextErrorKind::UnclosedVar)),
            }
        }
    }

    fn arg(&mut self) -> PResult<String> {
        let mut s = String::new();
        loop {
            match self.peek() {
                Some('\\') => {
                    let Some(n) = self.peek_at(1) else {
                        return Err(self.err(TextErrorKind::DanglingEscape));
                    };
                    s.push(n);
                    self.pos += 2;
                }
                Some(':' | '|' | '}') => return Ok(s),
                Some(c) => {
                    s.push(c);
                    self.pos += 1;
                }
                None => return Err(self.err(TextErrorKind::UnclosedVar)),
            }
        }
    }

    fn formatter(&mut self) -> PResult<Formatter> {
        let start = self.pos;
        let name = self.ident().map_err(|_| TextError {
            kind: TextErrorKind::UnknownFormatter,
            offset: start,
        })?;
        let mut args = Vec::new();
        while self.peek() == Some(':') {
            self.pos += 1;
            args.push(self.arg()?);
        }
        let bad = || TextError {
            kind: TextErrorKind::BadFormatterArgs,
            offset: start,
        };
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let f = match (name.as_str(), a.as_slice()) {
            ("date", [p]) => Formatter::Date {
                pattern: (*p).to_owned(),
            },
            ("tz", [t]) => Formatter::Tz {
                tz: parse_tz(t).ok_or_else(bad)?,
            },
            ("pad", [w]) => Formatter::Pad {
                width: w.parse().map_err(|_| bad())?,
                fill: '0',
            },
            ("pad", [w, f]) => {
                let mut it = f.chars();
                let (Some(fill), None) = (it.next(), it.next()) else {
                    return Err(bad());
                };
                Formatter::Pad {
                    width: w.parse().map_err(|_| bad())?,
                    fill,
                }
            }
            ("offset", [n]) => Formatter::Offset {
                delta: n.parse().map_err(|_| bad())?,
            },
            ("truncate", [m]) => Formatter::Truncate {
                max: m.parse().map_err(|_| bad())?,
                ellipsis: None,
            },
            ("truncate", [m, e]) => Formatter::Truncate {
                max: m.parse().map_err(|_| bad())?,
                ellipsis: Some((*e).to_owned()),
            },
            ("replace", [from, to]) => Formatter::Replace {
                from: (*from).to_owned(),
                to: (*to).to_owned(),
            },
            ("upper", []) => Formatter::Upper,
            ("lower", []) => Formatter::Lower,
            ("default", [t]) => Formatter::Default {
                text: (*t).to_owned(),
            },
            (
                "date" | "tz" | "pad" | "offset" | "truncate" | "replace" | "upper" | "lower"
                | "default",
                _,
            ) => {
                return Err(bad());
            }
            _ => {
                return Err(TextError {
                    kind: TextErrorKind::UnknownFormatter,
                    offset: start,
                });
            }
        };
        Ok(f)
    }
}

/// 解析时区参数：`local`、`UTC`、`UTC+8`、`UTC-5`、`UTC+0530`。
pub fn parse_tz(s: &str) -> Option<TzSpec> {
    if s.eq_ignore_ascii_case("local") {
        return Some(TzSpec::Local);
    }
    let rest = s.strip_prefix("UTC").or_else(|| s.strip_prefix("utc"))?;
    if rest.is_empty() {
        return Some(TzSpec::Fixed(0));
    }
    let (sign, digits) = match rest.as_bytes()[0] {
        b'+' => (1, &rest[1..]),
        b'-' => (-1, &rest[1..]),
        _ => return None,
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (i32, i32) = match digits.len() {
        1 | 2 => (digits.parse().ok()?, 0),
        4 => (digits[..2].parse().ok()?, digits[2..].parse().ok()?),
        _ => return None,
    };
    if h > 14 || m > 59 {
        return None;
    }
    Some(TzSpec::Fixed(sign * (h * 3600 + m * 60)))
}

/// 时区参数的规范文本。
pub fn format_tz(tz: TzSpec) -> String {
    match tz {
        TzSpec::Local => "local".to_owned(),
        TzSpec::Fixed(0) => "UTC".to_owned(),
        TzSpec::Fixed(s) => {
            let sign = if s < 0 { '-' } else { '+' };
            let a = s.unsigned_abs();
            let (h, m) = (a / 3600, (a % 3600) / 60);
            if m == 0 {
                format!("UTC{sign}{h}")
            } else {
                format!("UTC{sign}{h:02}{m:02}")
            }
        }
    }
}

fn merge_literals(frags: &mut Vec<Fragment>) {
    let mut out: Vec<Fragment> = Vec::with_capacity(frags.len());
    for f in frags.drain(..) {
        if let (Some(Fragment::Literal { text: prev }), Fragment::Literal { text }) =
            (out.last_mut(), &f)
        {
            prev.push_str(text);
        } else {
            out.push(f);
        }
    }
    *frags = out;
}

/// 把 AST 打印为规范文本。对任意合法 AST 满足 `parse(&format(t)) == t`（字面量已合并的前提下）。
pub fn format(t: &Template) -> String {
    let mut s = String::new();
    let n = t.segments.len();
    for (i, seg) in t.segments.iter().enumerate() {
        if seg.optional {
            s.push('<');
            fragments(&mut s, &seg.fragments);
            s.push_str("/>");
        } else {
            fragments(&mut s, &seg.fragments);
            if i + 1 < n {
                s.push('/');
            }
        }
    }
    s
}

fn fragments(s: &mut String, frags: &[Fragment]) {
    for f in frags {
        match f {
            Fragment::Literal { text } => literal(s, text),
            Fragment::Var(v) => var(s, v),
            Fragment::Optional { fragments: inner } => {
                s.push('<');
                fragments(s, inner);
                s.push('>');
            }
            Fragment::FirstOf { alternatives } => {
                let bare: Option<Vec<&str>> = alternatives
                    .iter()
                    .map(|alt| match alt.as_slice() {
                        [Fragment::Var(VarRef { name, formatters })] if formatters.is_empty() => {
                            Some(name.as_str())
                        }
                        _ => None,
                    })
                    .collect();
                if let Some(names) = bare.filter(|n| n.len() >= 2) {
                    let _ = write!(s, "{{{}}}", names.join(" ?? "));
                } else {
                    s.push('[');
                    for (i, alt) in alternatives.iter().enumerate() {
                        if i > 0 {
                            s.push('|');
                        }
                        fragments(s, alt);
                    }
                    s.push(']');
                }
            }
        }
    }
}

fn literal(s: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '{' => s.push_str("{{"),
            '}' => s.push_str("}}"),
            '<' | '>' | '[' | ']' | '|' | '/' | '\\' => {
                s.push('\\');
                s.push(c);
            }
            _ => s.push(c),
        }
    }
}

fn arg(s: &mut String, a: &str) {
    s.push(':');
    for c in a.chars() {
        if matches!(c, ':' | '|' | '}' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
}

fn var(s: &mut String, v: &VarRef) {
    s.push('{');
    s.push_str(&v.name);
    for f in &v.formatters {
        s.push('|');
        s.push_str(f.name());
        match f {
            Formatter::Date { pattern } => arg(s, pattern),
            Formatter::Tz { tz } => arg(s, &format_tz(*tz)),
            Formatter::Pad { width, fill } => {
                arg(s, &width.to_string());
                if *fill != '0' {
                    arg(s, &fill.to_string());
                }
            }
            Formatter::Offset { delta } => arg(s, &delta.to_string()),
            Formatter::Truncate { max, ellipsis } => {
                arg(s, &max.to_string());
                if let Some(e) = ellipsis {
                    arg(s, e);
                }
            }
            Formatter::Replace { from, to } => {
                arg(s, from);
                arg(s, to);
            }
            Formatter::Upper | Formatter::Lower => {}
            Formatter::Default { text } => arg(s, text),
        }
    }
    s.push('}');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(text: &str) -> String {
        format(&parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}")))
    }

    fn kind(text: &str) -> TextErrorKind {
        parse(text).unwrap_err().kind
    }

    #[test]
    fn design_defaults_roundtrip() {
        for t in [
            "{leaf_title}",
            "{parent_title}/P{p|pad:2}-{leaf_title}",
            "{collection_title}/<{section_title}/><{parent_title}/><P{p|pad:2}->{leaf_title}",
            "{collection_title}/{parent_title ?? leaf_title}",
            "{favorites_owner_id}_{favorites_owner}/{favorites_name}/{parent_title}/<P{p|pad:2}->{leaf_title}",
            "{source_title}/{uploader} - {leaf_title}",
            "{pub_time|tz:UTC+8|date:YYYY-MM-DD HH_mm_ss}",
            "{n|pad:4:?}{aid|pad:12: }",
            "[{a}-{b}|{c}]",
            "{{x}}\\<\\>\\[\\]\\|\\/\\\\",
            "{t|truncate:80:…|replace:a\\:b:c|upper|lower|default:无|offset:-1}",
            "<{a}/>",
            "a//b/",
        ] {
            assert_eq!(rt(t), t);
        }
    }

    #[test]
    fn structure() {
        let t = parse("<{a}/>x<{b}>/[{c}|d]").unwrap();
        assert_eq!(t.segments.len(), 3);
        assert!(t.segments[0].optional);
        assert!(matches!(
            t.segments[2].fragments[0],
            Fragment::FirstOf { .. }
        ));
        assert_eq!(t.segments[1].fragments.len(), 2);
        assert!(matches!(
            t.segments[1].fragments[1],
            Fragment::Optional { .. }
        ));
        assert!(matches!(&t.segments[1].fragments[0], Fragment::Literal { text } if text == "x"));
        // 以可选段开头、但不是可选目录层
        let t = parse("<P{p}->{x}").unwrap();
        assert!(!t.segments[0].optional);
        assert_eq!(t.segments[0].fragments.len(), 2);
        // 简写与一般形式的打印
        assert_eq!(rt("[{a}|{b}]"), "{a ?? b}");
        assert_eq!(rt("{a??b??c}"), "{a ?? b ?? c}");
        assert_eq!(rt("[{a|upper}|{b}]"), "[{a|upper}|{b}]");
    }

    #[test]
    fn errors() {
        assert_eq!(kind("{a"), TextErrorKind::UnclosedVar);
        assert_eq!(kind("a}"), TextErrorKind::StrayCloseBrace);
        assert_eq!(kind("<{a}"), TextErrorKind::UnclosedOptional);
        assert_eq!(kind("{a}>"), TextErrorKind::StrayCloseAngle);
        assert_eq!(kind("[{a}|{b}"), TextErrorKind::UnclosedFirstOf);
        assert_eq!(kind("a]"), TextErrorKind::StrayCloseBracket);
        assert_eq!(kind("a|b"), TextErrorKind::StrayPipe);
        assert_eq!(kind("[{a}]"), TextErrorKind::FirstOfArity);
        assert_eq!(kind("[{a}||{b}]"), TextErrorKind::FirstOfArity);
        assert_eq!(kind("x<{a}/{b}>"), TextErrorKind::SeparatorInGroup);
        assert_eq!(kind("[{a}/|{b}]"), TextErrorKind::SeparatorInGroup);
        assert_eq!(kind("{1a}"), TextErrorKind::BadVarName);
        assert_eq!(kind("{}"), TextErrorKind::BadVarName);
        assert_eq!(kind("{a|nope}"), TextErrorKind::UnknownFormatter);
        assert_eq!(kind("{a|9}"), TextErrorKind::UnknownFormatter);
        assert_eq!(kind("{a|pad}"), TextErrorKind::BadFormatterArgs);
        assert_eq!(kind("{a|pad:x}"), TextErrorKind::BadFormatterArgs);
        assert_eq!(kind("{a|pad:2:ab}"), TextErrorKind::BadFormatterArgs);
        assert_eq!(kind("{a|tz:Mars}"), TextErrorKind::BadFormatterArgs);
        assert_eq!(kind("{a|upper:1}"), TextErrorKind::BadFormatterArgs);
        assert_eq!(kind("{a ?? b|upper}"), TextErrorKind::BadShorthand);
        assert_eq!(kind("{a ?? b"), TextErrorKind::UnclosedVar);
        assert_eq!(kind("a\\"), TextErrorKind::DanglingEscape);
        assert_eq!(kind("{a|date:x\\"), TextErrorKind::DanglingEscape);
        assert_eq!(kind("{a|date:x"), TextErrorKind::UnclosedVar);
        let deep = format!("{}{{a}}{}", "<".repeat(10), ">".repeat(10));
        assert_eq!(kind(&deep), TextErrorKind::TooDeep);
        let e = parse("abc}").unwrap_err();
        assert_eq!(e.offset, 3);
        assert!(e.to_string().contains('3'));
    }

    #[test]
    fn tz_specs() {
        assert_eq!(parse_tz("local"), Some(TzSpec::Local));
        assert_eq!(parse_tz("UTC"), Some(TzSpec::Fixed(0)));
        assert_eq!(parse_tz("UTC+8"), Some(TzSpec::Fixed(28_800)));
        assert_eq!(parse_tz("UTC-05"), Some(TzSpec::Fixed(-18_000)));
        assert_eq!(parse_tz("utc+0530"), Some(TzSpec::Fixed(19_800)));
        for bad in [
            "UTC+", "UTC+123", "UTC*1", "UTC+15", "UTC+0560", "GMT", "UTC+a",
        ] {
            assert_eq!(parse_tz(bad), None, "{bad}");
        }
        for tz in [
            TzSpec::Local,
            TzSpec::Fixed(0),
            TzSpec::Fixed(28_800),
            TzSpec::Fixed(-19_800),
        ] {
            assert_eq!(parse_tz(&format_tz(tz)), Some(tz));
        }
    }
}
