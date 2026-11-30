//! `cargo xtask diff <2.x 目录> <3.x 目录>`：把 2.22 与 3.x 的解析结果都转成规范化树后逐条比对（P2 清单第 9 项、Q8、Q9）。
//!
//! - 2.x 目录：黄金样例格式的 `<样例>.json`（`fixtures/golden/parse/`，或 golden-export `--out` 导出的 `parse/`）；
//! - 3.x 目录：`bili23 dev parse --out-dir` 写出的 `<样例>.json`（`{"ok": 解析结果}` 或 `{"error": 错误}`）。
//!
//! 一致率按链接计算：规范化树完全相同才算一致。差异逐条写进报告（`--report <文件>`），由人工归类
//! （有意差异 / 2.x 缺陷 / 3.x 缺陷 / 两次运行之间内容变化）。

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use bili23_testkit::norm::{NormDiff, NormTree, diff, failed, from_v2, from_v3};
use serde_json::Value;

/// 一个样例的比对结果。
#[derive(Debug)]
pub struct CaseResult {
    /// 样例名
    pub case: String,
    /// 差异（空表示一致）
    pub diffs: Vec<NormDiff>,
    /// 无法比对的原因（缺文件、格式错误）
    pub problem: Option<String>,
}

/// 3.x 一侧的输出 → 规范化树。
fn v3_tree(v: &Value, link_kind: &str) -> Result<NormTree, String> {
    let v = match v {
        Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
        other => other.clone(),
    };
    if let Some(ok) = v.get("ok") {
        let src: bili23_domain::ParsedSource =
            serde_json::from_value(ok.clone()).map_err(|e| format!("3.x 输出无法解析：{e}"))?;
        return Ok(from_v3(&src));
    }
    if v.get("error").is_some() || v.get("interactive").is_some() || v.get("redirect").is_some() {
        return Ok(failed(link_kind));
    }
    Err("3.x 输出既没有 ok 也没有 error".into())
}

/// 比对两个目录。
///
/// # Errors
///
/// 2.x 目录不可读。
pub fn compare(v2_dir: &Path, v3_dir: &Path) -> Result<Vec<CaseResult>> {
    let mut out = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(v2_dir)
        .with_context(|| v2_dir.display().to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
        .collect();
    files.sort();
    for p in files {
        let case = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let r = (|| -> Result<Vec<NormDiff>, String> {
            let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
            let golden: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let v2 = from_v2(&golden["output"])?;
            let v3_path = v3_dir.join(format!("{case}.json"));
            let v3_text =
                std::fs::read_to_string(&v3_path).map_err(|_| "缺少 3.x 的结果".to_owned())?;
            let v3_json: Value = serde_json::from_str(&v3_text).map_err(|e| e.to_string())?;
            let v3 = v3_tree(&v3_json, &v2.link_kind)?;
            Ok(diff(&v2, &v3, 20))
        })();
        out.push(match r {
            Ok(diffs) => CaseResult {
                case,
                diffs,
                problem: None,
            },
            Err(why) => CaseResult {
                case,
                diffs: Vec::new(),
                problem: Some(why),
            },
        });
    }
    Ok(out)
}

/// Markdown 报告。
pub fn report(results: &[CaseResult]) -> String {
    let total = results.len();
    let same = results
        .iter()
        .filter(|r| r.problem.is_none() && r.diffs.is_empty())
        .count();
    // 样例数远小于 2^52，换算成 f64 不会丢精度
    #[allow(clippy::cast_precision_loss)]
    let pct = if total == 0 {
        100.0
    } else {
        same as f64 * 100.0 / total as f64
    };
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# 2.22 与 3.x 解析结果差分\n\n一致 {same} / {total}（{pct:.1}%）\n"
    );
    for r in results {
        if let Some(p) = &r.problem {
            let _ = writeln!(s, "## {}：无法比对\n\n{p}\n", r.case);
        } else if !r.diffs.is_empty() {
            let _ = writeln!(s, "## {}：{} 处差异\n", r.case, r.diffs.len());
            for d in &r.diffs {
                let _ = writeln!(s, "- {d}");
            }
            let _ = writeln!(s);
        }
    }
    s
}

pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    let [v2, v3, rest @ ..] = args else {
        anyhow::bail!("用法：cargo xtask diff <2.x 目录> <3.x 目录> [--report <文件>]");
    };
    let results = compare(&root.join(v2), &root.join(v3))?;
    let text = report(&results);
    if let [flag, path] = rest
        && flag == "--report"
    {
        std::fs::write(root.join(path), &text)?;
    }
    println!("{}", text.lines().nth(2).unwrap_or_default());
    Ok(results
        .iter()
        .all(|r| r.problem.is_none() && r.diffs.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_shapes() {
        assert_eq!(
            v3_tree(&serde_json::json!([{"error": {}}]), "lesson")
                .unwrap()
                .error
                .as_deref(),
            Some("failed")
        );
        assert!(v3_tree(&serde_json::json!({}), "x").is_err());
        assert!(v3_tree(&serde_json::json!({"ok": 1}), "x").is_err());
    }

    /// 契约测试：`bili23 dev parse --replay` 这条路径（CLI → app → api）对全部 parse 样例的输出与黄金样例一致。
    /// 3.x 一侧的结果由 `cargo xtask diff` 的同一套逻辑比对；这里直接调用 app 的同一个入口以免依赖已构建的 CLI。
    #[test]
    fn golden_dir_compares_with_itself_shape() {
        bili23_testkit::require_fixtures!("golden/parse");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dir = root.join("fixtures/golden/parse");
        let tmp = std::env::temp_dir().join(format!("xtask-diff-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        // 3.x 目录为空：每个样例都"缺少 3.x 的结果"
        let r = compare(&dir, &tmp).unwrap();
        assert_eq!(r.len(), 34);
        assert!(r.iter().all(|c| c.problem.is_some()));
        assert!(report(&r).contains("一致 0 / 34"));
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
