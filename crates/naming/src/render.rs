//! 渲染管线（草案 02 §5；顺序按 P1 执行清单 Q4③ 调整）：
//!
//! ```text
//! 1 取值（Option）→ 2 按格式化器链格式化 → 3 清洗字段文本 → 4 判断 Optional / FirstOf 的取舍
//! → 5 拼接，并清洗字面量 → 6 路径段规范化 → 7 Unicode 规范化（NFC）→ 8 平台限制处理
//! ```
//!
//! NFC 放在平台限制之前：NFC 可能改变字符串长度，先截断再 NFC 有可能重新超限。

use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::ast::{AstPath, Fragment, RuleOptions, Template};
use crate::catalog::{Catalog, EvalStage};
use crate::diag::{DiagCode, Diagnostic, Severity};
use crate::formatter;
use crate::limits::{self, LimitEvent, LimitOptions};
use crate::sanitize::{normalize_segments, sanitize};
use crate::validate::{has_errors, validate};
use crate::value::{Value, VarSource};

/// 渲染上下文。
#[derive(Debug, Clone)]
pub struct RenderContext<'a> {
    /// 变量目录
    pub catalog: &'a Catalog,
    /// 本地时区（W3：默认系统本地时区，由 `bili23-platform` 读取后传入）
    pub local_tz: TimeZone,
    /// 规则选项
    pub options: RuleOptions,
    /// 平台限制；`None` 表示不处理（只用于对照 2.x 的行为）
    pub limits: Option<LimitOptions>,
    /// 是否已选定码流（草案 02 §7.2）。未选定时，`on_stream_selected` 的变量显示为占位符 `{变量名}`
    pub stream_selected: bool,
}

impl<'a> RenderContext<'a> {
    /// 默认上下文：开启平台限制（含"兼容 260 路径"），已选定码流。
    pub fn new(catalog: &'a Catalog, local_tz: TimeZone) -> Self {
        Self {
            catalog,
            local_tz,
            options: RuleOptions::default(),
            limits: Some(LimitOptions::default()),
            stream_selected: true,
        }
    }
}

/// 一个变量片段的渲染过程。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VarTrace {
    /// AST 位置
    pub path: AstPath,
    /// 变量名
    pub name: String,
    /// 原始值
    pub raw: Option<Value>,
    /// 格式化之后、清洗之前
    pub formatted: Option<String>,
    /// 清洗之后
    pub output: Option<String>,
    /// 被清洗替换的字符位置（按字符计）
    pub replaced: Vec<usize>,
}

/// 被丢弃的可选段、可选目录层或 FirstOf 分支。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DropTrace {
    /// AST 位置
    pub path: AstPath,
    /// 因为哪些变量为空
    pub because: Vec<String>,
}

/// 渲染结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rendered {
    /// 路径段（最后一段是文件基名，不含扩展名）
    pub segments: Vec<String>,
    /// 变量的渲染过程
    pub vars: Vec<VarTrace>,
    /// 被丢弃的段
    pub dropped: Vec<DropTrace>,
    /// 诊断
    pub diagnostics: Vec<Diagnostic>,
}

impl Rendered {
    /// 用 `/` 连接的相对路径（展示用；写盘时由调用方按平台拼接）。
    pub fn joined(&self) -> String {
        self.segments.join("/")
    }
}

/// 渲染失败：模板没有通过严格校验。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("命名规则没有通过校验（{} 条错误）", .diagnostics.iter().filter(|d| d.is_error()).count())]
pub struct RenderError {
    /// 校验诊断
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Default)]
struct Out {
    text: String,
    missing: Vec<String>,
    has_var: bool,
    nested_total: usize,
    nested_dropped: usize,
}

impl Out {
    fn should_drop(&self) -> bool {
        !self.missing.is_empty()
            || (!self.has_var && self.nested_total > 0 && self.nested_dropped == self.nested_total)
    }
}

struct Run<'c, 's> {
    ctx: &'c RenderContext<'c>,
    src: &'s dyn VarSource,
    vars: Vec<VarTrace>,
    dropped: Vec<DropTrace>,
    diags: Vec<Diagnostic>,
}

impl Run<'_, '_> {
    fn lookup(&self, name: &str) -> Option<Value> {
        let target = if name == "number" {
            self.ctx.options.number.target()
        } else {
            name
        };
        self.src.get(target).or_else(|| {
            if target == name {
                None
            } else {
                self.src.get(name)
            }
        })
    }

    fn seq(&mut self, frags: &[Fragment], path: &mut AstPath) -> Out {
        let mut out = Out::default();
        for (j, f) in frags.iter().enumerate() {
            path.push(j);
            match f {
                Fragment::Literal { text } => {
                    let (s, replaced) = sanitize(text);
                    if !replaced.is_empty() {
                        self.diags.push(
                            Diagnostic::new(
                                Severity::Info,
                                DiagCode::Sanitized {
                                    count: replaced.len(),
                                },
                            )
                            .at(path.clone()),
                        );
                    }
                    out.text.push_str(&s);
                }
                Fragment::Var(v) => {
                    out.has_var = true;
                    let def = self.ctx.catalog.get(&v.name).expect("已通过校验");
                    if !self.ctx.stream_selected && def.eval_stage == EvalStage::OnStreamSelected {
                        self.diags.push(
                            Diagnostic::new(
                                Severity::Info,
                                DiagCode::PendingStreamVariable {
                                    name: v.name.clone(),
                                },
                            )
                            .at(path.clone()),
                        );
                        out.text.push('{');
                        out.text.push_str(&v.name);
                        out.text.push('}');
                    } else {
                        let raw = self.lookup(&v.name);
                        let formatted =
                            formatter::apply(raw.clone(), &v.formatters, &self.ctx.local_tz)
                                .expect("已通过校验");
                        let (output, replaced) = formatted.as_deref().map(sanitize).unzip();
                        match &output {
                            Some(s) => out.text.push_str(s),
                            None => out.missing.push(v.name.clone()),
                        }
                        self.vars.push(VarTrace {
                            path: path.clone(),
                            name: v.name.clone(),
                            raw,
                            formatted,
                            output,
                            replaced: replaced.unwrap_or_default(),
                        });
                    }
                }
                Fragment::Optional { fragments } => {
                    out.nested_total += 1;
                    let inner = self.seq(fragments, path);
                    if inner.should_drop() {
                        out.nested_dropped += 1;
                        self.dropped.push(DropTrace {
                            path: path.clone(),
                            because: inner.missing,
                        });
                    } else {
                        out.text.push_str(&inner.text);
                    }
                }
                Fragment::FirstOf { alternatives } => {
                    out.has_var = true;
                    let mut because = Vec::new();
                    let mut chosen = None;
                    for (k, alt) in alternatives.iter().enumerate() {
                        path.push(k);
                        let r = self.seq(alt, path);
                        if r.missing.is_empty() {
                            chosen = Some(r.text);
                            path.pop();
                            break;
                        }
                        self.dropped.push(DropTrace {
                            path: path.clone(),
                            because: r.missing.clone(),
                        });
                        because.extend(r.missing);
                        path.pop();
                    }
                    match chosen {
                        Some(t) => out.text.push_str(&t),
                        None => out.missing.extend(because),
                    }
                }
            }
            path.pop();
        }
        out
    }
}

/// 渲染一个模板。
///
/// # Errors
///
/// 模板没有通过严格校验时返回 [`RenderError`]，其中带有全部诊断。
pub fn render(
    t: &Template,
    src: &dyn VarSource,
    ctx: &RenderContext<'_>,
) -> Result<Rendered, RenderError> {
    let diags = validate(t, ctx.catalog, None);
    if has_errors(&diags) {
        return Err(RenderError { diagnostics: diags });
    }
    let mut run = Run {
        ctx,
        src,
        vars: Vec::new(),
        dropped: Vec::new(),
        diags,
    };
    let mut raw_segments = Vec::new();
    for (i, seg) in t.segments.iter().enumerate() {
        let mut path = vec![i];
        let out = run.seq(&seg.fragments, &mut path);
        if seg.optional && out.should_drop() {
            run.dropped.push(DropTrace {
                path: vec![i],
                because: out.missing,
            });
            continue;
        }
        for name in &out.missing {
            run.diags.push(
                Diagnostic::new(
                    Severity::Warning,
                    DiagCode::EmptyVariable { name: name.clone() },
                )
                .at(vec![i]),
            );
        }
        raw_segments.push(out.text);
    }
    // 6 路径段规范化
    let any_content = raw_segments
        .iter()
        .any(|s| !crate::sanitize::trim_segment(s).is_empty());
    let mut segments = normalize_segments(&raw_segments);
    if !any_content {
        run.diags
            .push(Diagnostic::new(Severity::Warning, DiagCode::EmptyResult));
    }
    // 7 NFC
    for s in &mut segments {
        *s = s.nfc().collect();
    }
    // 8 平台限制
    if let Some(opts) = &ctx.limits {
        for e in limits::apply(&mut segments, opts) {
            let d = match e {
                LimitEvent::ReservedName { segment } => {
                    Diagnostic::new(Severity::Info, DiagCode::ReservedName).in_segment(segment)
                }
                LimitEvent::Truncated {
                    segment,
                    from_chars,
                    kept_chars,
                } => Diagnostic::new(
                    Severity::Warning,
                    DiagCode::Truncated {
                        from_chars,
                        kept_chars,
                    },
                )
                .in_segment(segment),
                LimitEvent::RootTooLong { total_utf16 } => {
                    Diagnostic::new(Severity::Warning, DiagCode::RootTooLong { total_utf16 })
                }
            };
            run.diags.push(d);
        }
    }
    Ok(Rendered {
        segments,
        vars: run.vars,
        dropped: run.dropped,
        diagnostics: run.diags,
    })
}

/// 批量预览（草案 02 §8.2）：逐个样本渲染，并对批量结果中的重名给出诊断（不区分大小写，按最严格的平台处理）。
///
/// # Errors
///
/// 模板没有通过严格校验时返回 [`RenderError`]。
pub fn preview(
    t: &Template,
    samples: &[&dyn VarSource],
    ctx: &RenderContext<'_>,
) -> Result<Vec<Rendered>, RenderError> {
    let mut out: Vec<Rendered> = samples
        .iter()
        .map(|s| render(t, *s, ctx))
        .collect::<Result<_, _>>()?;
    let keys: Vec<String> = out.iter().map(|r| r.joined().to_lowercase()).collect();
    for i in 0..out.len() {
        if let Some(j) = (0..i).find(|&j| keys[j] == keys[i]) {
            out[i].diagnostics.push(Diagnostic::new(
                Severity::Warning,
                DiagCode::Duplicate { with: j },
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::ast::NumberAlias;
    use crate::catalog::VarDef;
    use crate::text::parse;
    use crate::value::VarType;

    fn catalog() -> Catalog {
        let t = |n: &str| VarDef::new(n, VarType::Text, Value::Text("x".into()));
        let i = |n: &str| VarDef::new(n, VarType::Int, Value::Int(1));
        let mut vq = t("video_quality");
        vq.eval_stage = EvalStage::OnStreamSelected;
        Catalog::new(vec![
            t("a"),
            t("b"),
            t("c"),
            t("title"),
            i("p"),
            i("n"),
            i("number"),
            i("order"),
            i("episode_number"),
            VarDef::new("t", VarType::Time, Value::Time(jiff::Timestamp::UNIX_EPOCH)),
            vq,
        ])
    }

    fn data(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    fn txt(s: &str) -> Value {
        Value::Text(s.into())
    }

    fn go(rule: &str, d: &BTreeMap<String, Value>) -> Rendered {
        let c = catalog();
        let ctx = RenderContext::new(&c, TimeZone::UTC);
        render(&parse(rule).unwrap(), d, &ctx).unwrap()
    }

    fn segs(rule: &str, d: &BTreeMap<String, Value>) -> Vec<String> {
        go(rule, d).segments
    }

    #[test]
    fn optional_semantics() {
        let none = data(&[("title", txt("标题"))]);
        assert_eq!(segs("<P{p|pad:2}->{title}", &none), ["标题"]);
        let one = data(&[("p", Value::Int(1)), ("title", txt("标题"))]);
        assert_eq!(segs("<P{p|pad:2}->{title}", &one), ["P01-标题"]);
        // 任一为空即丢弃
        let ab = data(&[("a", txt("1"))]);
        assert_eq!(segs("<S{a}E{b}>x", &ab), ["x"]);
        // 只有字面量的外层段，嵌套子段全被丢弃时也丢弃
        assert_eq!(segs("x<-<{b}>>y", &ab), ["xy"]);
        let b = data(&[("b", txt("B"))]);
        assert_eq!(segs("x<-<{b}>>y", &b), ["x-By"]);
        assert_eq!(segs("【<{a}>】", &data(&[])), ["【】"]);
        // 可选目录层
        let r = go("<{a}/>{b}", &b);
        assert_eq!(r.segments, ["B"]);
        assert_eq!(r.dropped[0].path, vec![0]);
        assert_eq!(
            segs("<{a}/>{b}", &data(&[("a", txt("x/y")), ("b", txt("n"))])),
            ["x_y", "n"]
        );
        // 只有字面量的可选目录层不丢
        assert_eq!(segs("<lit/>{b}", &b), ["lit", "B"]);
        // 可选目录层：嵌套的可选段全被丢弃且自身没有变量 → 丢弃
        assert_eq!(segs("<x<{a}>/>{b}", &b), ["B"]);
    }

    #[test]
    fn first_of_and_default() {
        let only_b = data(&[("b", txt("B"))]);
        assert_eq!(segs("{a ?? b}", &only_b), ["B"]);
        assert_eq!(segs("[{a}-x|{b}-y]", &only_b), ["B-y"]);
        assert_eq!(
            segs("<[{a}|{c}]>z", &only_b),
            ["z"],
            "全部分支失败 → 外层可选段丢弃"
        );
        assert_eq!(segs("{a|default:无}", &only_b), ["无"]);
        assert_eq!(
            segs("<{a|default:无}>", &only_b),
            ["无"],
            "default 使变量不再触发丢弃"
        );
    }

    #[test]
    fn sanitize_and_normalize() {
        let d = data(&[("title", txt("../../etc/passwd"))]);
        let r = go("{title}", &d);
        assert_eq!(r.segments, ["_.._etc_passwd"]);
        assert_eq!(r.vars[0].replaced.len(), 3);
        assert_eq!(
            segs("{a}/{b}", &data(&[("a", txt("..")), ("b", txt("evil"))])),
            ["evil"]
        );
        // 字面量也清洗
        let r = go("a\\|b{title}", &data(&[("title", txt("c"))]));
        assert_eq!(r.segments, ["a_bc"]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::Sanitized { count: 1 }))
        );
        // 空结果回退 `_` 并给出诊断
        let r = go("{title}", &data(&[]));
        assert_eq!(r.segments, ["_"]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EmptyResult)
        );
        assert!(
            r.diagnostics
                .iter()
                .any(|d| matches!(&d.code, DiagCode::EmptyVariable { name } if name == "title"))
        );
        // NFC：分解形式的 é 合成为一个字符
        let r = go("{title}", &data(&[("title", txt("e\u{301}"))]));
        assert_eq!(r.segments, ["\u{e9}"]);
    }

    #[test]
    fn limits_and_reserved() {
        let r = go("{title}", &data(&[("title", txt("CON"))]));
        assert_eq!(r.segments, ["CON_"]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == DiagCode::ReservedName)
        );
        let r = go(
            "{title}",
            &data(&[("title", Value::Text("长".repeat(300)))]),
        );
        assert!(r.segments[0].len() <= 255);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::Truncated { .. }))
        );
        let c = catalog();
        let mut ctx = RenderContext::new(&c, TimeZone::UTC);
        ctx.limits = None;
        let r = render(
            &parse("{title}").unwrap(),
            &data(&[("title", txt("CON"))]),
            &ctx,
        )
        .unwrap();
        assert_eq!(r.segments, ["CON"]);
        ctx.limits = Some(LimitOptions {
            root: "r".repeat(300),
            ..LimitOptions::default()
        });
        let r = render(
            &parse("{title}").unwrap(),
            &data(&[("title", txt("x"))]),
            &ctx,
        )
        .unwrap();
        assert!(
            r.diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::RootTooLong { .. }))
        );
    }

    #[test]
    fn number_alias_and_stream_placeholder() {
        let c = catalog();
        let mut ctx = RenderContext::new(&c, TimeZone::UTC);
        let d = data(&[
            ("order", Value::Int(3)),
            ("episode_number", Value::Int(9)),
            ("video_quality", txt("1080P")),
        ]);
        let t = parse("{number}-{video_quality}").unwrap();
        assert_eq!(render(&t, &d, &ctx).unwrap().segments, ["3-1080P"]);
        ctx.options.number = NumberAlias::EpisodeNumber;
        assert_eq!(render(&t, &d, &ctx).unwrap().segments, ["9-1080P"]);
        // 目标变量取不到时退回 number 本身
        ctx.options.number = NumberAlias::BatchIndex;
        let d2 = data(&[("number", Value::Int(5))]);
        assert_eq!(
            render(&parse("{number}").unwrap(), &d2, &ctx)
                .unwrap()
                .segments,
            ["5"]
        );
        ctx.stream_selected = false;
        let r = render(&t, &d, &ctx).unwrap();
        assert_eq!(r.segments[0], "-{video_quality}");
        assert!(
            r.diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::PendingStreamVariable { .. }))
        );
    }

    #[test]
    fn errors_and_preview() {
        let cat = catalog();
        let ctx = RenderContext::new(&cat, TimeZone::UTC);
        let err = render(&parse("{nope}").unwrap(), &data(&[]), &ctx).unwrap_err();
        assert!(err.to_string().contains('1'));
        let upper = data(&[("title", txt("A"))]);
        let lower = data(&[("title", txt("a"))]);
        let other = data(&[("title", txt("B"))]);
        let r = preview(&parse("{title}").unwrap(), &[&upper, &other, &lower], &ctx).unwrap();
        assert!(
            r[2].diagnostics
                .iter()
                .any(|d| d.code == DiagCode::Duplicate { with: 0 })
        );
        assert!(
            !r[1]
                .diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::Duplicate { .. }))
        );
        assert_eq!(r[0].joined(), "A");
        assert!(preview(&parse("{nope}").unwrap(), &[&upper], &ctx).is_err());
    }

    #[test]
    fn time_rendering_uses_local_tz() {
        let c = catalog();
        let tz = TimeZone::fixed(jiff::tz::Offset::from_hours(8).unwrap());
        let ctx = RenderContext::new(&c, tz);
        let d = data(&[(
            "t",
            Value::Time(jiff::Timestamp::from_second(1_772_841_600).unwrap()),
        )]);
        assert_eq!(
            render(&parse("{t|date:YYYY-MM-DD HH}").unwrap(), &d, &ctx)
                .unwrap()
                .segments,
            ["2026-03-07 08"]
        );
        assert_eq!(
            render(&parse("{t|tz:UTC|date:HH}").unwrap(), &d, &ctx)
                .unwrap()
                .segments,
            ["00"]
        );
        // 时间缺失时，可选段整段丢弃，不再输出 1970 年（草案 02 §11 第 3 条）
        assert_eq!(
            render(&parse("<{t|date:YYYY}->x").unwrap(), &data(&[]), &ctx)
                .unwrap()
                .segments,
            ["x"]
        );
    }
}
