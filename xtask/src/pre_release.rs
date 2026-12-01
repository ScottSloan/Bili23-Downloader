//! 发布前的本地测试（2026-11-30 起，ADR-009）。
//!
//! CI 只做静态检查；测试只在本机运行，因为黄金样例与接口录制只留在本地（`fixtures/README.md`）。
//! 打 `v3.*` tag、推送之前手动运行一次：
//!
//! ```text
//! cargo xtask pre-release [--skip-realfs]
//! ```
//!
//! 依次执行（任何一步失败都继续跑完，最后汇总）：
//! 1. 取随包 FFmpeg（按 `tools/ffmpeg.lock.toml` 校验 SHA-256），核对组件需求清单；
//! 2. 全量测试与覆盖率：`BILI23_REQUIRE_FIXTURES=1`、`BILI23_REQUIRE_FFMPEG=1`，不允许跳过；
//!    其中包含 FFmpeg 产物比对与任务流水线端到端；之后按 crate 执行覆盖率门槛；
//! 3. CLI 的测试（开 `dev`，同样设置上面的严格变量，P4-15）与 GUI 的测试；
//! 4. 媒体库真实文件系统与回收站（`BILI23_REAL_FS=1`）。这一步会把测试文件真的移入本机回收站，
//!    可以用 `--skip-realfs` 跳过。
//!
//! 只覆盖本机所在的平台；其余平台要在对应的机器上各运行一次。

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::{coverage, ffmpeg};

fn cargo(root: &Path, args: &[&str], envs: &[(&str, &OsStr)]) -> Result<bool> {
    println!("\n== cargo {}", args.join(" "));
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(args)
        .envs(envs.iter().copied())
        .current_dir(root)
        .status()
        .with_context(|| format!("无法运行 cargo {}", args.join(" ")))?;
    Ok(status.success())
}

/// 命令入口。
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    let skip_realfs = args.iter().any(|a| a == "--skip-realfs");
    let one = OsStr::new("1");
    let mut failed: Vec<&str> = Vec::new();

    println!("== 随包 FFmpeg");
    let lock = ffmpeg::load_lock(root)?;
    let ffmpeg_dir = ffmpeg::fetch(root, &lock, ffmpeg::host_target()?)?;
    if !ffmpeg::check(root, &lock, &ffmpeg_dir)? {
        failed.push("组件需求清单核对");
    }

    let cov = root.join("target").join("llvm-cov.json");
    let cov = cov.to_string_lossy().into_owned();
    let envs = [
        ("BILI23_FFMPEG_DIR", ffmpeg_dir.as_os_str()),
        ("BILI23_REQUIRE_FFMPEG", one),
        ("BILI23_REQUIRE_FIXTURES", one),
    ];
    let tests = [
        "llvm-cov",
        "nextest",
        "--workspace",
        "--exclude",
        "bili23-gui",
        "--exclude",
        "bili23-cli",
        "--locked",
        "--no-fail-fast",
        "--json",
        "--output-path",
        &cov,
    ];
    if cargo(root, &tests, &envs)? {
        println!("\n== 覆盖率门槛");
        if !coverage::run(root, std::slice::from_ref(&cov))? {
            failed.push("覆盖率门槛");
        }
    } else {
        failed.push("全量测试与覆盖率");
    }

    // CLI 的端到端与开发命令的测试要开 `dev`，并且同样不允许跳过（P4-15）
    let cli = [
        "nextest",
        "run",
        "-p",
        "bili23-cli",
        "--features",
        "dev",
        "--locked",
        "--no-fail-fast",
    ];
    if !cargo(root, &cli, &envs)? {
        failed.push("CLI 的测试");
    }
    // GUI 在 P5 之前没有测试
    let gui = [
        "nextest",
        "run",
        "-p",
        "bili23-gui",
        "--locked",
        "--no-tests=pass",
    ];
    if !cargo(root, &gui, &[])? {
        failed.push("GUI 的测试");
    }

    if skip_realfs {
        println!("\n== 跳过媒体库真实文件系统（--skip-realfs）");
    } else {
        let realfs = [
            "nextest",
            "run",
            "-p",
            "bili23-app",
            "-p",
            "bili23-platform",
            "--locked",
            "-E",
            "test(realfs) | test(real_trash)",
        ];
        if !cargo(root, &realfs, &[("BILI23_REAL_FS", one)])? {
            failed.push("媒体库真实文件系统");
        }
    }

    println!();
    if failed.is_empty() {
        println!("pre-release：全部通过（只覆盖本机平台）");
        Ok(true)
    } else {
        println!("pre-release：失败 {}", failed.join("、"));
        Ok(false)
    }
}
