//! 工程辅助命令（ADR-004）。通过 `cargo xtask <命令>` 调用。
//!
//! - `check-deps`：依赖规则 D1～D6
//! - `check-compliance`：合规禁用关键字门禁（R5 §7）
//! - `check-endpoints`：端点只能定义在 `bili23-api` 的接口目录中（ADR-000、R5 §5）
//! - `artifacts-manifest <目录>`：发布产物的 SHA256SUMS 与清单
//! - `coverage-gate <llvm-cov.json>`：按 crate 执行覆盖率门槛（P1 执行清单 Q5）

mod compliance;
mod coverage;
mod deps;
mod endpoints;
mod manifest;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "用法：cargo xtask <check-deps | check-compliance | check-endpoints | artifacts-manifest <目录> [--verification <文件>] | coverage-gate <llvm-cov.json>>";

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask 位于 workspace 根目录之下")
        .to_path_buf()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = workspace_root();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(&root),
        Some("check-compliance") => compliance::run(&root),
        Some("check-endpoints") => endpoints::run(&root),
        Some("artifacts-manifest") => manifest::run(&args[1..]),
        Some("coverage-gate") => coverage::run(&root, &args[1..]),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("错误：{e:#}");
            ExitCode::FAILURE
        }
    }
}
