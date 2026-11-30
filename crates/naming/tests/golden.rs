//! 黄金样例：`sanitize/`（必须等价）与 `naming/`（Plan 8.1"命名引擎能表达 2.x 全部内置预设"）。
//!
//! 2.x 的规则文本先经 `import_v2` 转写为 3.x 模板，再用 3.x 渲染器渲染，比对 `output.parts`。
//! 数据按 3.x 的语义换算：2.x 视为空的值（空串、只有空白或点、数字 0，见 2.x `rule_template.py:is_blank`）
//! 在数据源阶段就是 `None`（草案 02 §2.2）。已知差异登记在 `crates/testkit/golden-diffs.toml`。

use std::collections::BTreeMap;

use bili23_naming::catalog::{Catalog, VarDef};
use bili23_naming::{RenderContext, Value, VarType, import_v2, render};
use bili23_testkit::{Case, run_category};
use jiff::tz::{Offset, TimeZone};
use serde_json::Value as Json;

fn datetime(v: &Json, tz: &TimeZone) -> Option<jiff::Timestamp> {
    let s = v.get("$datetime")?.as_str()?;
    let dt: jiff::civil::DateTime = s.parse().expect("合法的 ISO 时间");
    Some(tz.to_timestamp(dt).expect("可换算"))
}

fn json_type(v: &Json) -> VarType {
    match v {
        Json::Number(_) => VarType::Int,
        Json::Object(_) => VarType::Time,
        _ => VarType::Text,
    }
}

/// 按 3.x 的类型换算一个 2.x 的值；2.x 视为空的值换成 `None`。
fn convert(v: &Json, ty: VarType, tz: &TimeZone) -> Option<Value> {
    match (ty, v) {
        (VarType::Time, _) => datetime(v, tz).map(Value::Time),
        (VarType::Int, Json::Number(n)) => n.as_i64().filter(|n| *n != 0).map(Value::Int),
        (VarType::Int, Json::String(s)) => s
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|n| *n != 0)
            .map(Value::Int),
        (VarType::Text, Json::String(s)) => Value::text(s.clone()),
        (VarType::Text, Json::Number(n)) => Some(Value::Text(n.to_string())),
        _ => None,
    }
}

/// 由样例数据推断一个临时目录（2.x 测试用例里用的是 `title`、`a`、`t` 这类任意变量名）。
fn adhoc_catalog(data: &serde_json::Map<String, Json>) -> Catalog {
    Catalog::new(
        data.iter()
            .map(|(k, v)| {
                let ty = json_type(v);
                let sample = match ty {
                    VarType::Text => Value::Text("x".into()),
                    VarType::Int => Value::Int(1),
                    VarType::Time => Value::Time(jiff::Timestamp::UNIX_EPOCH),
                };
                VarDef::new(k, ty, sample)
            })
            .collect(),
    )
}

fn values(
    data: &serde_json::Map<String, Json>,
    catalog: &Catalog,
    tz: &TimeZone,
) -> BTreeMap<String, Value> {
    let renamed = |k: &str| {
        bili23_naming::catalog::RENAMED_FROM_V2
            .iter()
            .find(|(o, _)| *o == k)
            .map_or(k.to_owned(), |(_, n)| (*n).to_owned())
    };
    data.iter()
        .filter_map(|(k, v)| {
            let name = renamed(k);
            let def = catalog.get(&name)?;
            convert(v, def.ty, tz).map(|val| (name, val))
        })
        .collect()
}

fn check(case: &Case, catalog: &Catalog, tz: &TimeZone) -> Result<(), String> {
    let rule = case.input_field("rule").as_str().ok_or("rule 不是字符串")?;
    let data = case
        .input_field("data")
        .as_object()
        .ok_or("data 不是对象")?;
    let expected: Option<Vec<String>> =
        serde_json::from_value(case.output["parts"].clone()).map_err(|e| e.to_string())?;
    let imported = import_v2(rule, catalog);
    let Some(template) = imported.template else {
        return match expected {
            None => Ok(()),
            Some(parts) => Err(format!(
                "import_v2 拒绝了这条规则：{:?}；2.x 的结果为 {parts:?}",
                imported.issues
            )),
        };
    };
    let Some(parts) = expected else {
        return Err(format!(
            "2.x 拒绝了这条规则，但 import_v2 接受了：{:?}",
            imported.text
        ));
    };
    let src = values(data, catalog, tz);
    let ctx = RenderContext::new(catalog, tz.clone());
    let rendered =
        render(&template, &src, &ctx).map_err(|e| format!("{e}: {:?}", e.diagnostics))?;
    if rendered.segments == parts {
        Ok(())
    } else {
        Err(format!(
            "3.x 规则 {:?}\n  期望（2.x）：{parts:?}\n  实际（3.x）：{:?}",
            imported.text, rendered.segments
        ))
    }
}

#[test]
fn sanitize_golden() {
    bili23_testkit::require_fixtures!("golden/sanitize");
    run_category("sanitize", |case| {
        let data = case.input_field("data").as_object().expect("对象");
        check(case, &adhoc_catalog(data), &TimeZone::UTC)
    });
}

#[test]
fn naming_golden() {
    bili23_testkit::require_fixtures!("golden/naming");
    let builtin = Catalog::builtin();
    let report = run_category("naming", |case| {
        let tz = case
            .input
            .get("tz_offset_seconds")
            .and_then(Json::as_i64)
            .map_or(TimeZone::UTC, |s| {
                TimeZone::fixed(
                    Offset::from_seconds(i32::try_from(s).expect("偏移")).expect("偏移"),
                )
            });
        if case.case.starts_with("preset_") {
            check(case, &builtin, &tz)
        } else {
            let data = case.input_field("data").as_object().expect("对象");
            check(case, &adhoc_catalog(data), &tz)
        }
    });
    // Plan 8.1：2.x 的全部内置预设都必须能表达，不允许登记差异
    assert!(
        report.known.iter().all(|c| !c.starts_with("preset_")),
        "内置预设不允许有已登记差异：{:?}",
        report.known
    );
    assert!(
        report
            .passed
            .iter()
            .filter(|c| c.starts_with("preset_"))
            .count()
            >= 22
    );
}

#[test]
fn v3_defaults_render_on_v2_samples() {
    bili23_testkit::require_fixtures!("golden/naming");
    // 3.x 默认规则在 2.x 预览样本上都能渲染出非空结果
    let builtin = Catalog::builtin();
    for case in bili23_testkit::load("naming")
        .iter()
        .filter(|c| c.case.starts_with("preset_"))
    {
        let Some(ctx_name) = case.input_field("context").as_str() else {
            continue;
        };
        let ctx = match ctx_name {
            "NORMAL" | "DOWNLOAD_AS_SINGLE_VIDEO" => bili23_domain::NamingContext::Normal,
            "PART" => bili23_domain::NamingContext::Part,
            "COLLECTION" => bili23_domain::NamingContext::Collection,
            "INTERACTIVE_VIDEO" => bili23_domain::NamingContext::Interactive,
            "BANGUMI" => bili23_domain::NamingContext::Bangumi,
            "CHEESE" => bili23_domain::NamingContext::Course,
            "FAVORITE" => bili23_domain::NamingContext::Favorite,
            "SPACE" => bili23_domain::NamingContext::Space,
            "HISTORY" => bili23_domain::NamingContext::History,
            "WATCH_LATER" => bili23_domain::NamingContext::WatchLater,
            "WEEKLY" => bili23_domain::NamingContext::Weekly,
            "AUDIO" => bili23_domain::NamingContext::Audio,
            other => panic!("未知上下文 {other}"),
        };
        let data = case.input_field("data").as_object().expect("对象");
        let src = values(data, &builtin, &TimeZone::UTC);
        let rule = bili23_naming::defaults::default_rule(ctx);
        let r = render(
            &rule.template,
            &src,
            &RenderContext::new(&builtin, TimeZone::UTC),
        )
        .expect("默认规则合法");
        assert!(
            r.segments.iter().all(|s| !s.is_empty()),
            "{}: {:?}",
            case.case,
            r.segments
        );
        assert_ne!(r.segments, ["_"], "{}", case.case);
    }
    // 合集默认规则：单P稿件不再多出一层同名目录
    let case = bili23_testkit::load("naming")
        .into_iter()
        .find(|c| c.case == "preset_collection_single")
        .expect("样例");
    let src = values(
        case.input_field("data").as_object().expect("对象"),
        &builtin,
        &TimeZone::UTC,
    );
    let rule = bili23_naming::defaults::default_rule(bili23_domain::NamingContext::Collection);
    let r = render(
        &rule.template,
        &src,
        &RenderContext::new(&builtin, TimeZone::UTC),
    )
    .expect("合法");
    assert_eq!(
        r.segments,
        ["艾尔登法环白金攻略", "游戏科学新作《黑神话：钟馗》先导预告"]
    );
}
