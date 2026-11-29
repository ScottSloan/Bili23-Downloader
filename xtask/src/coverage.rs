//! `cargo xtask coverage-gate <llvm-cov.json>`：按 crate 计算行覆盖率并执行门槛（P1 执行清单 Q5）。
//!
//! `cargo llvm-cov --fail-under-lines` 只能判断总数，做不到"每个纯逻辑 crate 各自不低于 80%"，
//! 所以读取 `cargo llvm-cov --json` 的导出结果，在这里逐个 crate 判定。

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

/// 规则配置，对应 `xtask/coverage-rules.toml`。
#[derive(Debug, Deserialize)]
struct Rules {
    crates: Vec<CrateRule>,
}

#[derive(Debug, Deserialize)]
struct CrateRule {
    name: String,
    dir: String,
    min_lines: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct Export {
    data: Vec<ExportData>,
}

#[derive(Debug, Deserialize)]
struct ExportData {
    files: Vec<ExportFile>,
}

#[derive(Debug, Deserialize)]
struct ExportFile {
    filename: String,
    summary: Summary,
}

#[derive(Debug, Deserialize)]
struct Summary {
    lines: Counts,
}

#[derive(Debug, Deserialize)]
struct Counts {
    count: u64,
    covered: u64,
}

/// 一个 crate 的统计结果。
#[derive(Debug, PartialEq)]
struct Row {
    name: String,
    count: u64,
    covered: u64,
    min: Option<f64>,
}

impl Row {
    #[allow(clippy::cast_precision_loss)] // 行数远小于 2^52
    fn percent(&self) -> f64 {
        if self.count == 0 {
            100.0
        } else {
            self.covered as f64 * 100.0 / self.count as f64
        }
    }

    fn passed(&self) -> bool {
        self.min.is_none_or(|m| self.percent() + 1e-9 >= m)
    }
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/")
}

/// 按规则统计。`root` 为 workspace 根目录（用来把绝对路径转成相对路径）。
fn tally(root: &Path, export: &Export, rules: &Rules) -> Vec<Row> {
    let root = normalize(&root.to_string_lossy());
    let root = root.trim_end_matches('/');
    rules
        .crates
        .iter()
        .map(|r| {
            let prefix = format!("{}/src/", r.dir.trim_end_matches('/'));
            let (mut count, mut covered) = (0, 0);
            for f in export.data.iter().flat_map(|d| &d.files) {
                let name = normalize(&f.filename);
                let rel = name
                    .strip_prefix(root)
                    .map_or(name.as_str(), |s| s.trim_start_matches('/'));
                if rel.starts_with(&prefix) {
                    count += f.summary.lines.count;
                    covered += f.summary.lines.covered;
                }
            }
            Row {
                name: r.name.clone(),
                count,
                covered,
                min: r.min_lines,
            }
        })
        .collect()
}

fn render(rows: &[Row]) -> String {
    let mut s = String::from(
        "| crate | 行数 | 已覆盖 | 行覆盖率 | 门槛 | 结果 |\n|---|---:|---:|---:|---:|---|\n",
    );
    for r in rows {
        let min = r
            .min
            .map_or_else(|| "—（只统计）".to_owned(), |m| format!("{m:.0}%"));
        let result = match (r.count, r.passed()) {
            (0, _) => "无可统计代码",
            (_, true) => "✅",
            (_, false) => "❌",
        };
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {:.2}% | {min} | {result} |",
            r.name,
            r.count,
            r.covered,
            r.percent()
        );
    }
    s
}

/// 命令入口：`coverage-gate <llvm-cov.json>`。摘要同时写入 `$GITHUB_STEP_SUMMARY`（如果设置了）。
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    let input = args
        .first()
        .context("用法：cargo xtask coverage-gate <llvm-cov.json>")?;
    let rules_path = root.join("xtask/coverage-rules.toml");
    let rules: Rules = toml::from_str(
        &std::fs::read_to_string(&rules_path)
            .with_context(|| format!("读取 {} 失败", rules_path.display()))?,
    )
    .with_context(|| format!("解析 {} 失败", rules_path.display()))?;
    let export: Export = serde_json::from_str(
        &std::fs::read_to_string(input).with_context(|| format!("读取 {input} 失败"))?,
    )
    .with_context(|| format!("解析 {input} 失败（应为 cargo llvm-cov --json 的输出）"))?;
    let rows = tally(root, &export, &rules);
    let table = render(&rows);
    println!("{table}");
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        let mut text = String::from("## 覆盖率（P1 执行清单 Q5）\n\n");
        text.push_str(&table);
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
            .with_context(|| format!("写入 {path} 失败"))?;
    }
    let failed: Vec<&Row> = rows.iter().filter(|r| !r.passed()).collect();
    for r in &failed {
        eprintln!(
            "[COV] `{}` 的行覆盖率 {:.2}% 低于门槛 {:.0}%",
            r.name,
            r.percent(),
            r.min.unwrap_or_default()
        );
    }
    Ok(failed.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(files: &[(&str, u64, u64)]) -> Export {
        Export {
            data: vec![ExportData {
                files: files
                    .iter()
                    .map(|(f, count, covered)| ExportFile {
                        filename: (*f).to_owned(),
                        summary: Summary {
                            lines: Counts {
                                count: *count,
                                covered: *covered,
                            },
                        },
                    })
                    .collect(),
            }],
        }
    }

    fn rules(min: f64) -> Rules {
        let rule = |name: &str, min_lines| CrateRule {
            name: name.into(),
            dir: format!("crates/{name}"),
            min_lines,
        };
        Rules {
            crates: vec![rule("a", Some(min)), rule("b", None), rule("c", Some(min))],
        }
    }

    #[test]
    fn per_crate_gate() {
        let e = export(&[
            ("C:\\ws\\crates\\a\\src\\lib.rs", 100, 85),
            ("C:\\ws\\crates\\a\\tests\\it.rs", 100, 0), // 不计入
            ("C:/ws/crates/b/src/lib.rs", 10, 1),
        ]);
        let rows = tally(Path::new("C:\\ws"), &e, &rules(80.0));
        assert_eq!(rows[0].count, 100);
        assert!(rows[0].passed());
        assert_eq!(rows[1].count, 10);
        assert!(rows[1].passed(), "没有门槛的 crate 只统计");
        assert_eq!(rows[2].count, 0);
        assert!(rows[2].passed(), "没有代码视为通过");
        let rows = tally(Path::new("C:\\ws"), &e, &rules(90.0));
        assert!(!rows[0].passed());
        let table = render(&rows);
        assert!(table.contains("❌") && table.contains("无可统计代码") && table.contains("只统计"));
    }

    #[test]
    fn real_rules_file_parses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let text = std::fs::read_to_string(root.join("xtask/coverage-rules.toml")).unwrap();
        let r: Rules = toml::from_str(&text).unwrap();
        assert!(
            r.crates
                .iter()
                .any(|c| c.name == "bili23-naming" && c.min_lines == Some(80.0))
        );
    }
}
