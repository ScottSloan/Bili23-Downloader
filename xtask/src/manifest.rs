//! `cargo xtask artifacts-manifest`：为发布产物生成 `SHA256SUMS` 与产物清单（ADR-005 §验证方式）。
//!
//! 用法：`cargo xtask artifacts-manifest <产物目录> [--verification <结果文件>] [--require <检查项>]…`
//!
//! 结果文件由各平台的验证步骤追加写入，每行 `文件名<TAB>检查项<TAB>结果`，
//! 例如 `Bili23-Downloader-Next_3.0.0_macos_aarch64.dmg<TAB>notarize<TAB>Accepted`。
//!
//! `--require <检查项>`：每个产物都必须有这一项检查，且结果以 `ok` 开头，否则命令失败
//! （P3：`--require ffmpeg`，每个产物都随附并核对过 FFmpeg）。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

const SKIP: &[&str] = &["SHA256SUMS", "manifest.md", "verification.tsv"];

/// 命令入口。
pub fn run(args: &[String]) -> Result<bool> {
    let dir = args.first().context("缺少参数：产物目录")?;
    let dir = Path::new(dir);
    let verification = match args.iter().position(|a| a == "--verification") {
        Some(i) => Some(args.get(i + 1).context("--verification 后缺少文件路径")?),
        None => None,
    };
    let mut required = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "--require" {
            required.push(args.get(i + 1).context("--require 后缺少检查项")?.clone());
        }
    }

    let mut checks: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    if let Some(v) = verification {
        let text = std::fs::read_to_string(v).with_context(|| format!("读取 {v} 失败"))?;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let mut parts = line.splitn(3, '\t');
            let (Some(file), Some(check), Some(result)) =
                (parts.next(), parts.next(), parts.next())
            else {
                anyhow::bail!("验证结果格式错误：{line}");
            };
            checks
                .entry(file.to_owned())
                .or_default()
                .push((check.to_owned(), result.to_owned()));
        }
    }

    let mut sums = String::new();
    let mut table = String::from("| 文件 | 大小 | SHA-256 | 验证 |\n|---|---:|---|---|\n");
    let mut count = 0usize;
    let mut unmet = Vec::new();
    for entry in WalkDir::new(dir).sort_by_file_name() {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        let hash = Sha256::digest(&bytes)
            .iter()
            .fold(String::new(), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            });
        let _ = writeln!(sums, "{hash}  {name}");
        for req in &required {
            let passed = checks
                .get(&name)
                .is_some_and(|c| c.iter().any(|(k, v)| k == req && v.starts_with("ok")));
            if !passed {
                unmet.push(format!("{name}：缺少通过的 `{req}` 检查"));
            }
        }
        let verified = checks.get(&name).map_or_else(
            || "—".to_owned(),
            |c| {
                c.iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("<br>")
            },
        );
        #[allow(clippy::cast_precision_loss)]
        let mib = bytes.len() as f64 / 1024.0 / 1024.0;
        let _ = writeln!(table, "| `{name}` | {mib:.2} MiB | `{hash}` | {verified} |");
        count += 1;
    }
    std::fs::write(dir.join("SHA256SUMS"), &sums)?;
    std::fs::write(dir.join("manifest.md"), &table)?;
    println!("{table}");
    println!("artifacts-manifest：共 {count} 个产物");
    for u in &unmet {
        println!("✗ {u}");
    }
    Ok(count > 0 && unmet.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_checks() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("dist");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.zip"), b"a").unwrap();
        std::fs::write(d.join("b.dmg"), b"b").unwrap();
        let v = dir.path().join("v.tsv");
        let s = |x: &str| x.to_owned();
        let args = |req: bool| {
            let mut a = vec![
                d.to_string_lossy().into_owned(),
                s("--verification"),
                v.to_string_lossy().into_owned(),
            ];
            if req {
                a.extend([s("--require"), s("ffmpeg")]);
            }
            a
        };
        std::fs::write(
            &v,
            "a.zip\tffmpeg\tok FFmpeg 9.0.1 (…)\nb.dmg\tffmpeg\tFAILED ffprobe missing\nb.dmg\tnotarize\tAccepted\n",
        )
        .unwrap();
        assert!(run(&args(false)).unwrap());
        assert!(!run(&args(true)).unwrap());
        std::fs::write(&v, "a.zip\tffmpeg\tok\nb.dmg\tffmpeg\tok\n").unwrap();
        assert!(run(&args(true)).unwrap());
        assert!(d.join("SHA256SUMS").is_file());
        std::fs::write(&v, "bad line\n").unwrap();
        assert!(run(&args(true)).is_err());
    }
}
