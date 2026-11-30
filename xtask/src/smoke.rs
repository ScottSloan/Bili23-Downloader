//! `cargo xtask smoke --live`：本机手动运行的真实接口冒烟（ADR-007：不进 CI；P2 清单 Q9、第 10 项）。
//!
//! 同一天内先后：① golden-export 用 2.22 按 `tools/golden-export/smoke.toml` 联网解析并导出；
//! ② `bili23 dev parse` 用 3.x 联网解析同一批链接；③ `cargo xtask diff` 比对。
//! 全部输出放在 `.cache/smoke-<时间>/`，**不进仓库**（含测试账号的私有列表）。
//!
//! 账号保护（R5 §8.2）：请求之间间隔 ≥ 3 秒；风控即停（golden-export 与 3.x 都不重试 412 类错误）。

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct SampleFile {
    sample: Vec<Sample>,
}

#[derive(Debug, Deserialize)]
struct Sample {
    id: String,
    url: String,
    identities: Vec<String>,
}

fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("{secs}")
}

fn check(status: std::io::Result<std::process::ExitStatus>, what: &str) -> Result<()> {
    let s = status.with_context(|| what.to_owned())?;
    if !s.success() {
        bail!("{what} 失败：{s}");
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // 三个步骤按顺序写在一起，便于对照模块文档
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    if !args.iter().any(|a| a == "--live") {
        bail!("真实接口冒烟会用测试账号访问 B 站，必须显式加 --live（ADR-007：只在本机手动运行）");
    }
    let opt = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let identities: Vec<String> = opt("--identities")
        .unwrap_or_else(|| "anon,normal,vip".into())
        .split(',')
        .map(str::to_owned)
        .collect();
    let http2 = args.iter().any(|a| a == "--http2");
    let dir: PathBuf = opt("--dir").map_or_else(
        || root.join(".cache").join(format!("smoke-{}", stamp())),
        |d| root.join(d),
    );
    let samples_path = root.join("tools/golden-export/smoke.toml");
    let samples: SampleFile =
        toml::from_str(&std::fs::read_to_string(&samples_path).with_context(|| {
            format!(
                "读取 {} 失败（tools/golden-export/ 只留在本地，不入库）",
                samples_path.display()
            )
        })?)?;
    std::fs::create_dir_all(&dir)?;
    let ge = root.join("tools/golden-export");
    let api = dir.join("api");
    let v2 = dir.join("v2");
    let v3 = dir.join(if http2 { "v3-h2" } else { "v3" });

    if !args.iter().any(|a| a == "--skip-v2") {
        for id in &identities {
            println!("== 2.22 联网解析（{id}）");
            check(
                Command::new("python")
                    .current_dir(&ge)
                    .args([
                        "-B",
                        "-m",
                        "golden_export",
                        "record",
                        "--identity",
                        id,
                        "--samples",
                    ])
                    .arg(&samples_path)
                    .arg("--store")
                    .arg(&api)
                    .status(),
                "golden_export record",
            )
            .or_else(|e| {
                // 单个样例失败（含风控中止）不阻止后续比对，记在报告里
                eprintln!("{e}");
                Ok::<(), anyhow::Error>(())
            })?;
        }
        println!("== 2.22 导出");
        check(
            Command::new("python")
                .current_dir(&ge)
                .args(["-B", "-m", "golden_export", "export", "--samples"])
                .arg(&samples_path)
                .arg("--store")
                .arg(&api)
                .arg("--out")
                .arg(&v2)
                .status(),
            "golden_export export",
        )
        .or_else(|e| {
            eprintln!("{e}");
            Ok::<(), anyhow::Error>(())
        })?;
    }

    if !args.iter().any(|a| a == "--skip-v3") {
        println!("== 构建 bili23（dev）");
        check(
            Command::new("cargo")
                .current_dir(root)
                .args(["build", "-p", "bili23-cli", "--features", "dev"])
                .status(),
            "cargo build",
        )?;
        let target =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
        let exe = target
            .join("debug")
            .join(format!("bili23{}", std::env::consts::EXE_SUFFIX));
        std::fs::create_dir_all(&v3)?;
        for id in &identities {
            let todo: Vec<&Sample> = samples
                .sample
                .iter()
                .filter(|s| s.identities.contains(id))
                .collect();
            if todo.is_empty() {
                continue;
            }
            println!("== 3.x 联网解析（{id}，{} 条）", todo.len());
            let mut cmd = Command::new(&exe);
            cmd.args([
                "dev",
                "parse",
                "--identity",
                id,
                "--interval-ms",
                "3000",
                "--out-dir",
            ])
            .arg(&v3);
            if http2 {
                cmd.arg("--http2");
            }
            let names: Vec<String> = todo.iter().map(|s| format!("{}.{id}", s.id)).collect();
            cmd.arg("--names").arg(names.join(","));
            cmd.args(todo.iter().map(|s| s.url.as_str()));
            check(cmd.status(), "bili23 dev parse")?;
        }
    }

    let results = crate::diff::compare(&v2.join("parse"), &v3)?;
    let report = crate::diff::report(&results);
    std::fs::write(
        dir.join(if http2 { "report-h2.md" } else { "report.md" }),
        &report,
    )?;
    println!("{}", report.lines().nth(2).unwrap_or_default());
    println!("报告：{}", dir.display());
    Ok(true)
}
