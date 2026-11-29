//! 严格校验（草案 02 §5.4）：规则保存时执行。未知变量、类型不匹配、时间变量缺少 `date`、模式串中有非法字符，
//! 全部视为错误。

use bili23_domain::NamingContext;

use crate::ast::{AstPath, Fragment, MAX_DEPTH, Template};
use crate::catalog::{Availability, Catalog};
use crate::diag::{DiagCode, Diagnostic, Severity};
use crate::formatter;

/// 校验模板；传入 `context` 时，另外对"本类型下不可用的变量"给出警告。
pub fn validate(
    t: &Template,
    catalog: &Catalog,
    context: Option<NamingContext>,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (i, seg) in t.segments.iter().enumerate() {
        walk(&seg.fragments, &mut vec![i], 0, catalog, context, &mut out);
        if seg.optional && !has_var(&seg.fragments) {
            out.push(
                Diagnostic::new(Severity::Warning, DiagCode::OptionalWithoutVariable).at(vec![i]),
            );
        }
    }
    out
}

/// 是否有错误级的诊断。
pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(Diagnostic::is_error)
}

fn has_var(frags: &[Fragment]) -> bool {
    frags.iter().any(|f| match f {
        Fragment::Literal { .. } => false,
        Fragment::Var(_) | Fragment::FirstOf { .. } => true,
        Fragment::Optional { fragments } => has_var(fragments),
    })
}

fn walk(
    frags: &[Fragment],
    path: &mut AstPath,
    depth: usize,
    catalog: &Catalog,
    context: Option<NamingContext>,
    out: &mut Vec<Diagnostic>,
) {
    if depth > MAX_DEPTH {
        out.push(Diagnostic::new(Severity::Error, DiagCode::TooDeep).at(path.clone()));
        return;
    }
    for (j, f) in frags.iter().enumerate() {
        path.push(j);
        match f {
            Fragment::Literal { text } => {
                if text.contains('/') {
                    out.push(
                        Diagnostic::new(Severity::Error, DiagCode::LiteralSeparator)
                            .at(path.clone()),
                    );
                }
            }
            Fragment::Var(v) => match catalog.get(&v.name) {
                None => out.push(
                    Diagnostic::new(
                        Severity::Error,
                        DiagCode::UnknownVariable {
                            name: v.name.clone(),
                        },
                    )
                    .at(path.clone()),
                ),
                Some(def) => {
                    if let Err(e) = formatter::check(def.ty, &v.formatters) {
                        out.push(
                            Diagnostic::new(
                                Severity::Error,
                                DiagCode::Formatter {
                                    kind: e.kind,
                                    index: e.index,
                                },
                            )
                            .at(path.clone()),
                        );
                    }
                    if let Some(ctx) = context
                        && def.availability(ctx) == Availability::Never
                    {
                        out.push(
                            Diagnostic::new(
                                Severity::Warning,
                                DiagCode::UnavailableVariable {
                                    name: v.name.clone(),
                                },
                            )
                            .at(path.clone()),
                        );
                    }
                }
            },
            Fragment::Optional { fragments } => {
                if !has_var(fragments) {
                    out.push(
                        Diagnostic::new(Severity::Warning, DiagCode::OptionalWithoutVariable)
                            .at(path.clone()),
                    );
                }
                walk(fragments, path, depth + 1, catalog, context, out);
            }
            Fragment::FirstOf { alternatives } => {
                if alternatives.len() < 2 || alternatives.iter().any(Vec::is_empty) {
                    out.push(
                        Diagnostic::new(Severity::Error, DiagCode::FirstOfArity).at(path.clone()),
                    );
                }
                for (k, alt) in alternatives.iter().enumerate() {
                    path.push(k);
                    walk(alt, path, depth + 1, catalog, context, out);
                    path.pop();
                }
            }
        }
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::FormatErrorKind;
    use crate::text::parse;

    fn codes(text: &str, ctx: Option<NamingContext>) -> Vec<DiagCode> {
        validate(&parse(text).unwrap(), &Catalog::builtin(), ctx)
            .into_iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn strict_rules() {
        assert!(codes("{leaf_title}", None).is_empty());
        assert_eq!(
            codes("{titel}", None),
            [DiagCode::UnknownVariable {
                name: "titel".into()
            }]
        );
        // 未知变量位于会被丢弃的段里也报错
        assert_eq!(
            codes("<{parent_title}{typo}>", None),
            [DiagCode::UnknownVariable {
                name: "typo".into()
            }]
        );
        assert_eq!(
            codes("{pub_time}", None),
            [DiagCode::Formatter {
                kind: FormatErrorKind::TimeWithoutDate,
                index: None
            }]
        );
        assert_eq!(
            codes("{leaf_title|pad:2}", None),
            [DiagCode::Formatter {
                kind: FormatErrorKind::TypeMismatch,
                index: Some(0)
            }]
        );
        assert_eq!(codes("<abc>", None), [DiagCode::OptionalWithoutVariable]);
        assert_eq!(codes("<abc/>", None), [DiagCode::OptionalWithoutVariable]);
        assert_eq!(
            codes("[{a}|{leaf_title}]", None),
            [DiagCode::UnknownVariable { name: "a".into() }]
        );
        assert_eq!(
            codes("{favorites_name}", Some(NamingContext::Space)),
            [DiagCode::UnavailableVariable {
                name: "favorites_name".into()
            }]
        );
        assert!(codes("{favorites_name}", Some(NamingContext::Favorite)).is_empty());
    }

    #[test]
    fn ast_only_errors() {
        use crate::ast::PathSegment;
        let c = Catalog::builtin();
        let t = Template {
            segments: vec![PathSegment {
                optional: false,
                fragments: vec![
                    Fragment::literal("a/b"),
                    Fragment::FirstOf {
                        alternatives: vec![vec![Fragment::var("leaf_title")]],
                    },
                ],
            }],
        };
        let d = validate(&t, &c, None);
        assert!(has_errors(&d));
        assert!(
            d.iter()
                .any(|x| x.code == DiagCode::LiteralSeparator && x.path == Some(vec![0, 0]))
        );
        assert!(d.iter().any(|x| x.code == DiagCode::FirstOfArity));
        let mut frag = Fragment::var("leaf_title");
        for _ in 0..10 {
            frag = Fragment::Optional {
                fragments: vec![frag],
            };
        }
        let t = Template {
            segments: vec![PathSegment {
                optional: false,
                fragments: vec![frag],
            }],
        };
        assert!(
            validate(&t, &c, None)
                .iter()
                .any(|x| x.code == DiagCode::TooDeep)
        );
    }
}
