//! 2.x 规则转换工具（草案 02 §9.1，`naming.import_v2`）。
//!
//! 只处理用户手动粘贴的 2.x 规则文本，**不读取 2.x 的配置文件**（ADR-002）。遇到无法转换的写法时不猜测，
//! 逐项指出问题。语义沿用 2.x（`util/format/rule_template.py`、`file_name.py`）：
//!
//! - `{var}` / `{var:spec}` 是 Python `str.format` 字段，`{{`、`}}` 是转义；
//! - `<` `>` 在花括号之外是可选段定界符，游离的定界符一律丢弃（2.x 的宽松模式）；
//! - `/` 和 `\` 都是目录分隔（2.x 在 Windows 上用 `Path` 拆分）；
//! - `<…/>` 形式的可选段是可选目录层；其他跨 `/` 的可选段 3.x 无法表达（草案 02 §2.1），报"不支持"。
//!
//! 不带格式的时间变量转写为 `date:YYYY-MM-DD HH_mm_ss`，与 2.22 的实际输出（`str(datetime)` 后冒号被清洗）逐字节一致
//! （P1 执行清单 Q4②）。strftime 模式中的文件名非法字符（例如 `%H:%M` 的冒号）转写为 `_`，渲染结果与 2.x 相同。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ast::{Formatter, Fragment, MAX_DEPTH, PathSegment, Template, VarRef};
use crate::catalog::{Catalog, RENAMED_FROM_V2};
use crate::sanitize::is_forbidden;
use crate::text;
use crate::value::VarType;

/// 转换中发现的问题。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum ImportIssue {
    /// 未知变量（2.x 同样拒绝这条规则）
    UnknownVariable {
        /// 变量名
        name: String,
    },
    /// 无法转换的写法，需要手动处理
    Unsupported {
        /// 原文片段
        text: String,
        /// 原因
        reason: UnsupportedReason,
    },
    /// 变量已改名
    Renamed {
        /// 2.x 变量名
        from: String,
        /// 3.x 变量名
        to: String,
    },
    /// 时间戳单位已统一为秒（2.x 的 `create_ts` 是毫秒）
    TimestampUnit {
        /// 变量名
        name: String,
    },
    /// 游离的 `<` 或 `>` 已丢弃
    DroppedDelimiter {
        /// 位置（按字符计）
        offset: usize,
    },
    /// strftime 模式中的非法字符已转写为 `_`
    PatternSanitized {
        /// 变量名
        name: String,
    },
}

/// 无法转换的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedReason {
    /// 花括号没有闭合，或有游离的 `}`
    BadBraces,
    /// `!r` 之类的转换符
    Conversion,
    /// 嵌套的格式串 `{t:{w}}`
    NestedSpec,
    /// 不支持的格式说明
    FormatSpec,
    /// 不支持的 strftime 指令，或模式中的字面量会被 3.x 当成 token
    Strftime,
    /// 跨目录层的可选段
    CrossLayerOptional,
    /// 嵌套超过上限
    TooDeep,
}

/// 转换结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportResult {
    /// 转换出的模板；有 `UnknownVariable` 或 `Unsupported` 时为 `None`
    pub template: Option<Template>,
    /// 模板的规范文本
    pub text: Option<String>,
    /// 发现的问题
    pub issues: Vec<ImportIssue>,
}

#[derive(Debug, Clone)]
enum Tok {
    Lit(char),
    Field(String),
    Open(usize),
    Close(usize),
    Sep,
}

#[derive(Debug, Clone)]
enum Node {
    Lit(char),
    Field(String),
    Opt(Vec<Node>),
    Sep,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, ImportIssue> {
    let chars: Vec<char> = s.chars().collect();
    let bad = |text: &str| ImportIssue::Unsupported {
        text: text.to_owned(),
        reason: UnsupportedReason::BadBraces,
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' if chars.get(i + 1) == Some(&'{') => {
                out.push(Tok::Lit('{'));
                i += 2;
            }
            '}' if chars.get(i + 1) == Some(&'}') => {
                out.push(Tok::Lit('}'));
                i += 2;
            }
            '{' => {
                let mut depth = 1;
                let mut j = i + 1;
                while j < chars.len() && depth > 0 {
                    match chars[j] {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                if depth > 0 {
                    return Err(bad(&chars[i..].iter().collect::<String>()));
                }
                out.push(Tok::Field(chars[i + 1..j - 1].iter().collect()));
                i = j;
            }
            '}' => return Err(bad("}")),
            '<' => {
                out.push(Tok::Open(i));
                i += 1;
            }
            '>' => {
                out.push(Tok::Close(i));
                i += 1;
            }
            '/' | '\\' => {
                out.push(Tok::Sep);
                i += 1;
            }
            c => {
                out.push(Tok::Lit(c));
                i += 1;
            }
        }
    }
    Ok(out)
}

/// 配对定界符；游离的一律丢弃（2.x 宽松模式），返回树与被丢弃的位置。
fn build(toks: Vec<Tok>) -> (Vec<Node>, Vec<usize>) {
    let mut opens = Vec::new();
    let mut matched = vec![false; toks.len()];
    let mut dropped = Vec::new();
    for (k, t) in toks.iter().enumerate() {
        match t {
            Tok::Open(_) => opens.push(k),
            Tok::Close(off) => match opens.pop() {
                Some(o) => {
                    matched[o] = true;
                    matched[k] = true;
                }
                None => dropped.push(*off),
            },
            _ => {}
        }
    }
    for o in opens {
        if let Tok::Open(off) = toks[o] {
            dropped.push(off);
        }
    }
    dropped.sort_unstable();
    let mut stack: Vec<Vec<Node>> = vec![Vec::new()];
    for (k, t) in toks.into_iter().enumerate() {
        match t {
            Tok::Lit(c) => stack.last_mut().expect("非空").push(Node::Lit(c)),
            Tok::Field(f) => stack.last_mut().expect("非空").push(Node::Field(f)),
            Tok::Sep => stack.last_mut().expect("非空").push(Node::Sep),
            Tok::Open(_) if matched[k] => stack.push(Vec::new()),
            Tok::Close(_) if matched[k] => {
                let inner = stack.pop().expect("已配对");
                stack.last_mut().expect("非空").push(Node::Opt(inner));
            }
            Tok::Open(_) | Tok::Close(_) => {}
        }
    }
    (stack.pop().expect("非空"), dropped)
}

struct Conv<'a> {
    catalog: &'a Catalog,
    issues: Vec<ImportIssue>,
}

/// Python 格式说明的子集：`[[fill]align][0][width][type]`。
struct Spec {
    fill: Option<char>,
    align: Option<char>,
    zero: bool,
    width: Option<u32>,
    ty: Option<char>,
}

fn parse_spec(spec: &str) -> Option<Spec> {
    let c: Vec<char> = spec.chars().collect();
    let mut i = 0;
    let is_align = |ch: char| matches!(ch, '<' | '>' | '^' | '=');
    let (mut fill, mut align) = (None, None);
    if c.len() >= 2 && is_align(c[1]) {
        fill = Some(c[0]);
        align = Some(c[1]);
        i = 2;
    } else if !c.is_empty() && is_align(c[0]) {
        align = Some(c[0]);
        i = 1;
    }
    let mut zero = false;
    if c.get(i) == Some(&'0') {
        zero = true;
        i += 1;
    }
    let start = i;
    while c.get(i).is_some_and(char::is_ascii_digit) {
        i += 1;
    }
    let width = if i > start {
        c[start..i].iter().collect::<String>().parse().ok()
    } else {
        None
    };
    let ty = c.get(i).copied();
    if ty.is_some() {
        i += 1;
    }
    (i == c.len()).then_some(Spec {
        fill,
        align,
        zero,
        width,
        ty,
    })
}

fn strftime(pattern: &str) -> Result<(String, bool), ()> {
    let mut out = String::new();
    let mut sanitized = false;
    let mut it = pattern.chars();
    while let Some(c) = it.next() {
        if c == '%' {
            let tok = match it.next() {
                Some('Y') => "YYYY",
                Some('y') => "YY",
                Some('m') => "MM",
                Some('d') => "DD",
                Some('H') => "HH",
                Some('M') => "mm",
                Some('S') => "ss",
                _ => return Err(()),
            };
            out.push_str(tok);
        } else if matches!(c, 'Y' | 'M' | 'D' | 'H' | 'm' | 's') {
            return Err(());
        } else if is_forbidden(c) {
            out.push('_');
            sanitized = true;
        } else {
            out.push(c);
        }
    }
    Ok((out, sanitized))
}

impl Conv<'_> {
    fn unsupported(&mut self, text: &str, reason: UnsupportedReason) {
        self.issues.push(ImportIssue::Unsupported {
            text: text.to_owned(),
            reason,
        });
    }

    fn field(&mut self, raw: &str) -> Option<Fragment> {
        let shown = format!("{{{raw}}}");
        let (head, spec) = match raw.split_once(':') {
            Some((h, s)) => (h, Some(s)),
            None => (raw, None),
        };
        if head.contains('!') {
            self.unsupported(&shown, UnsupportedReason::Conversion);
            return None;
        }
        if spec.is_some_and(|s| s.contains('{')) {
            self.unsupported(&shown, UnsupportedReason::NestedSpec);
            return None;
        }
        let name = RENAMED_FROM_V2
            .iter()
            .find(|(o, _)| *o == head)
            .map_or(head, |(_, n)| *n);
        if name != head {
            self.issues.push(ImportIssue::Renamed {
                from: head.to_owned(),
                to: name.to_owned(),
            });
        }
        let Some(def) = self.catalog.get(name) else {
            self.issues.push(ImportIssue::UnknownVariable {
                name: head.to_owned(),
            });
            return None;
        };
        if name == "create_ts" {
            self.issues.push(ImportIssue::TimestampUnit {
                name: name.to_owned(),
            });
        }
        let spec = spec.unwrap_or("");
        let formatters = match def.ty {
            VarType::Time if spec.is_empty() => vec![Formatter::Date {
                pattern: "YYYY-MM-DD HH_mm_ss".into(),
            }],
            VarType::Time => self.time_formatters(name, spec, &shown)?,
            VarType::Int => match parse_spec(spec) {
                Some(Spec {
                    ty: None | Some('d'),
                    width: None,
                    align: None,
                    zero: false,
                    ..
                }) => Vec::new(),
                Some(Spec {
                    ty: None | Some('d'),
                    width: Some(w),
                    align: None,
                    zero,
                    ..
                }) => {
                    vec![Formatter::Pad {
                        width: w,
                        fill: if zero { '0' } else { ' ' },
                    }]
                }
                Some(Spec {
                    ty: None | Some('d'),
                    width: Some(w),
                    align: Some('>'),
                    fill,
                    zero: false,
                }) => {
                    vec![Formatter::Pad {
                        width: w,
                        fill: fill.unwrap_or(' '),
                    }]
                }
                _ => {
                    self.unsupported(&shown, UnsupportedReason::FormatSpec);
                    return None;
                }
            },
            VarType::Text => {
                if spec.is_empty() || spec == "s" {
                    Vec::new()
                } else {
                    self.unsupported(&shown, UnsupportedReason::FormatSpec);
                    return None;
                }
            }
        };
        Some(Fragment::Var(VarRef {
            name: name.to_owned(),
            formatters,
        }))
    }

    fn time_formatters(&mut self, name: &str, spec: &str, shown: &str) -> Option<Vec<Formatter>> {
        let Ok((pattern, sanitized)) = strftime(spec) else {
            self.unsupported(shown, UnsupportedReason::Strftime);
            return None;
        };
        if sanitized {
            self.issues.push(ImportIssue::PatternSanitized {
                name: name.to_owned(),
            });
        }
        Some(vec![Formatter::Date { pattern }])
    }

    /// 转换一串不含目录分隔的节点。
    fn frags(&mut self, nodes: &[Node], depth: usize) -> Vec<Fragment> {
        if depth > MAX_DEPTH {
            self.unsupported("<…>", UnsupportedReason::TooDeep);
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut lit = String::new();
        for n in nodes {
            match n {
                Node::Lit(c) => lit.push(*c),
                Node::Field(f) => {
                    if !lit.is_empty() {
                        out.push(Fragment::literal(std::mem::take(&mut lit)));
                    }
                    if let Some(f) = self.field(f) {
                        out.push(f);
                    }
                }
                Node::Opt(inner) => {
                    if !lit.is_empty() {
                        out.push(Fragment::literal(std::mem::take(&mut lit)));
                    }
                    if inner.iter().any(contains_sep) {
                        self.unsupported("<…/…>", UnsupportedReason::CrossLayerOptional);
                    } else {
                        out.push(Fragment::Optional {
                            fragments: self.frags(inner, depth + 1),
                        });
                    }
                }
                Node::Sep => unreachable!("调用方已按目录分隔拆开"),
            }
        }
        if !lit.is_empty() {
            out.push(Fragment::literal(lit));
        }
        out
    }

    fn template(&mut self, nodes: &[Node]) -> Template {
        let mut segments = Vec::new();
        let mut cur: Vec<Node> = Vec::new();
        let flush = |this: &mut Self, cur: &mut Vec<Node>, segments: &mut Vec<PathSegment>| {
            let fragments = this.frags(cur, 1);
            cur.clear();
            segments.push(PathSegment {
                optional: false,
                fragments,
            });
        };
        for n in nodes {
            match n {
                Node::Sep => flush(self, &mut cur, &mut segments),
                // `<…/>` 出现在目录层开头，且唯一的分隔符在末尾：可选目录层
                Node::Opt(inner)
                    if cur.is_empty()
                        && matches!(inner.last(), Some(Node::Sep))
                        && !inner[..inner.len() - 1].iter().any(contains_sep) =>
                {
                    let fragments = self.frags(&inner[..inner.len() - 1], 1);
                    segments.push(PathSegment {
                        optional: true,
                        fragments,
                    });
                }
                other => cur.push(other.clone()),
            }
        }
        if !cur.is_empty() || segments.is_empty() {
            flush(self, &mut cur, &mut segments);
        }
        Template { segments }
    }
}

fn contains_sep(n: &Node) -> bool {
    match n {
        Node::Sep => true,
        Node::Opt(inner) => inner.iter().any(contains_sep),
        Node::Lit(_) | Node::Field(_) => false,
    }
}

/// 把一条 2.x 规则文本转换为 3.x 模板。`catalog` 决定哪些变量名合法以及各自的类型。
pub fn import_v2(rule: &str, catalog: &Catalog) -> ImportResult {
    let toks = match tokenize(rule) {
        Ok(t) => t,
        Err(issue) => {
            return ImportResult {
                template: None,
                text: None,
                issues: vec![issue],
            };
        }
    };
    let (nodes, dropped) = build(toks);
    let mut conv = Conv {
        catalog,
        issues: dropped
            .into_iter()
            .map(|offset| ImportIssue::DroppedDelimiter { offset })
            .collect(),
    };
    let template = conv.template(&nodes);
    let failed = conv.issues.iter().any(|i| {
        matches!(
            i,
            ImportIssue::UnknownVariable { .. } | ImportIssue::Unsupported { .. }
        )
    });
    if failed {
        return ImportResult {
            template: None,
            text: None,
            issues: conv.issues,
        };
    }
    let text = text::format(&template);
    ImportResult {
        template: Some(template),
        text: Some(text),
        issues: conv.issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(rule: &str) -> ImportResult {
        import_v2(rule, &Catalog::builtin())
    }

    fn text_of(rule: &str) -> String {
        let r = conv(rule);
        r.text.unwrap_or_else(|| panic!("{rule}: {:?}", r.issues))
    }

    #[test]
    fn v2_defaults_convert() {
        let cases = [
            ("{leaf_title}", "{leaf_title}"),
            (
                "{parent_title}/P{p}-{leaf_title}",
                "{parent_title}/P{p}-{leaf_title}",
            ),
            (
                "{favorites_owner_id}_{favorites_owner}/{favorites_name}/{parent_title}/<P{p:02d}->{leaf_title}",
                "{favorites_owner_id}_{favorites_owner}/{favorites_name}/{parent_title}/<P{p|pad:2}->{leaf_title}",
            ),
            (
                "{source_title}/{uploader} - {leaf_title}",
                "{source_title}/{uploader} - {leaf_title}",
            ),
            ("{pub_time}", "{pub_time|date:YYYY-MM-DD HH_mm_ss}"),
            ("{pub_time:%Y年%m月%d日}", "{pub_time|date:YYYY年MM月DD日}"),
            ("{pub_time:%H:%M}", "{pub_time|date:HH_mm}"),
            ("{aid:>12}", "{aid|pad:12: }"),
            ("{p:?>4}", "{p|pad:4:?}"),
            ("{p:3}", "{p|pad:3: }"),
            ("{p:d}", "{p}"),
            ("{leaf_title:s}", "{leaf_title}"),
            (
                "<{section_title}/>{leaf_title}",
                "<{section_title}/>{leaf_title}",
            ),
            ("{{{leaf_title}}}", "{{{leaf_title}}}"),
            (
                "{parent_title}\\{leaf_title}",
                "{parent_title}/{leaf_title}",
            ),
        ];
        for (v2, v3) in cases {
            assert_eq!(text_of(v2), v3, "{v2}");
        }
    }

    #[test]
    fn issues_reported() {
        let r = conv("{section_id}");
        assert_eq!(r.text.as_deref(), Some("{lesson_section_id}"));
        assert!(matches!(&r.issues[0], ImportIssue::Renamed { from, .. } if from == "section_id"));
        assert!(
            conv("{create_ts}")
                .issues
                .iter()
                .any(|i| matches!(i, ImportIssue::TimestampUnit { .. }))
        );
        assert!(
            conv("{pub_time:%H:%M}")
                .issues
                .iter()
                .any(|i| matches!(i, ImportIssue::PatternSanitized { .. }))
        );
        let r = conv("<{leaf_title}");
        assert_eq!(r.text.as_deref(), Some("{leaf_title}"));
        assert_eq!(r.issues, [ImportIssue::DroppedDelimiter { offset: 0 }]);
        assert_eq!(
            conv("{leaf_title}>").issues,
            [ImportIssue::DroppedDelimiter { offset: 12 }]
        );
        let unsupported = |rule: &str, reason: UnsupportedReason| {
            let r = conv(rule);
            assert!(r.template.is_none(), "{rule}");
            assert!(
                r.issues.iter().any(
                    |i| matches!(i, ImportIssue::Unsupported { reason: x, .. } if *x == reason)
                ),
                "{rule}: {:?}",
                r.issues
            );
        };
        unsupported("{leaf_title!r}", UnsupportedReason::Conversion);
        unsupported("{leaf_title:{w}}", UnsupportedReason::NestedSpec);
        unsupported("{leaf_title:>6}", UnsupportedReason::FormatSpec);
        unsupported("{p:+d}", UnsupportedReason::FormatSpec);
        unsupported("{p:<4}", UnsupportedReason::FormatSpec);
        unsupported("{pub_time:%A}", UnsupportedReason::Strftime);
        unsupported("{pub_time:%Y Day}", UnsupportedReason::Strftime);
        unsupported(
            "<{parent_title}/<{section_title}/>>{leaf_title}",
            UnsupportedReason::CrossLayerOptional,
        );
        unsupported("x<{parent_title}/>", UnsupportedReason::CrossLayerOptional);
        unsupported("{leaf_title", UnsupportedReason::BadBraces);
        unsupported("a}b", UnsupportedReason::BadBraces);
        let deep = format!("{}{{leaf_title}}{}", "<".repeat(10), ">".repeat(10));
        unsupported(&deep, UnsupportedReason::TooDeep);
        let r = conv("<{parent_title}{typo}>{leaf_title}");
        assert_eq!(
            r.issues,
            [ImportIssue::UnknownVariable {
                name: "typo".into()
            }]
        );
        assert!(conv("{a.__class__}").template.is_none());
        assert!(conv("{}").template.is_none());
    }

    #[test]
    fn empty_rule() {
        let r = conv("");
        assert_eq!(r.template.unwrap().segments.len(), 1);
    }
}
