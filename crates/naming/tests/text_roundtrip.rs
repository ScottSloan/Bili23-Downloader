//! 属性测试（草案 02 §11 第 2 条）：任意合法 AST 满足"AST → 文本 → AST"相等；任意可解析文本满足"文本 → AST → 文本"稳定。

use bili23_naming::ast::{Formatter, Fragment, PathSegment, Template, TzSpec, VarRef};
use bili23_naming::text::{format, parse};
use proptest::prelude::*;

fn ident() -> impl Strategy<Value = String> {
    "[a-z_][a-z0-9_]{0,8}"
}

fn any_text() -> impl Strategy<Value = String> {
    // 刻意包含全部特殊字符
    proptest::collection::vec(
        prop_oneof![
            Just('{'),
            Just('}'),
            Just('<'),
            Just('>'),
            Just('['),
            Just(']'),
            Just('|'),
            Just('/'),
            Just('\\'),
            Just(':'),
            Just('?'),
            Just(' '),
            Just('中'),
            Just('😀'),
            Just('a'),
            Just('Y'),
        ],
        1..6,
    )
    .prop_map(|v| v.into_iter().collect())
}

fn formatter() -> impl Strategy<Value = Formatter> {
    prop_oneof![
        any_text().prop_map(|pattern| Formatter::Date { pattern }),
        prop_oneof![
            Just(TzSpec::Local),
            (-14_i32..=14, prop_oneof![Just(0_i32), Just(30), Just(45)])
                .prop_map(|(h, m)| TzSpec::Fixed(h * 3600 + h.signum() * m * 60)),
        ]
        .prop_map(|tz| Formatter::Tz { tz }),
        (
            0_u32..20,
            prop_oneof![Just('0'), Just(' '), Just('?'), Just(':'), Just('}')]
        )
            .prop_map(|(width, fill)| Formatter::Pad { width, fill }),
        any::<i64>().prop_map(|delta| Formatter::Offset { delta }),
        (0_u32..100, proptest::option::of(any_text()))
            .prop_map(|(max, ellipsis)| Formatter::Truncate { max, ellipsis }),
        (any_text(), prop_oneof![Just(String::new()), any_text()])
            .prop_map(|(from, to)| Formatter::Replace { from, to }),
        Just(Formatter::Upper),
        Just(Formatter::Lower),
        any_text().prop_map(|text| Formatter::Default { text }),
    ]
}

fn var() -> impl Strategy<Value = Fragment> {
    (ident(), proptest::collection::vec(formatter(), 0..3))
        .prop_map(|(name, formatters)| Fragment::Var(VarRef { name, formatters }))
}

fn fragment() -> impl Strategy<Value = Fragment> {
    let leaf = prop_oneof![any_text().prop_map(Fragment::literal), var()];
    leaf.prop_recursive(4, 24, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..3)
                .prop_map(|fragments| Fragment::Optional { fragments }),
            proptest::collection::vec(proptest::collection::vec(inner, 1..3), 2..4)
                .prop_map(|alternatives| Fragment::FirstOf { alternatives }),
        ]
    })
}

fn template() -> impl Strategy<Value = Template> {
    proptest::collection::vec(
        (any::<bool>(), proptest::collection::vec(fragment(), 1..4)).prop_map(
            |(optional, fragments)| PathSegment {
                optional,
                fragments,
            },
        ),
        1..4,
    )
    .prop_map(|segments| normalize(Template { segments }))
}

/// 合并相邻字面量（解析器总是产出合并后的形式）。
fn merge(frags: Vec<Fragment>) -> Vec<Fragment> {
    let mut out: Vec<Fragment> = Vec::new();
    for f in frags {
        let f = match f {
            Fragment::Optional { fragments } => Fragment::Optional {
                fragments: merge(fragments),
            },
            Fragment::FirstOf { alternatives } => Fragment::FirstOf {
                alternatives: alternatives.into_iter().map(merge).collect(),
            },
            other => other,
        };
        if let (Some(Fragment::Literal { text: prev }), Fragment::Literal { text }) =
            (out.last_mut(), &f)
        {
            prev.push_str(text);
        } else {
            out.push(f);
        }
    }
    out
}

fn normalize(t: Template) -> Template {
    Template {
        segments: t
            .segments
            .into_iter()
            .map(|s| PathSegment {
                optional: s.optional,
                fragments: merge(s.fragments),
            })
            .collect(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn ast_text_ast(t in template()) {
        let text = format(&t);
        let back = parse(&text).map_err(|e| TestCaseError::fail(format!("{text:?}: {e:?}")))?;
        prop_assert_eq!(back, t, "文本：{:?}", text);
    }

    #[test]
    fn text_ast_text_is_stable(s in "[{}<>\\[\\]|/\\\\a-c ?:]{0,24}") {
        if let Ok(t) = parse(&s) {
            let once = format(&t);
            let twice = format(&parse(&once).expect("规范文本必须可解析"));
            prop_assert_eq!(once, twice);
        }
    }
}
