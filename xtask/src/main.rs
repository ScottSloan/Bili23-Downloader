//! 工程辅助命令（ADR-004）。通过 `cargo xtask <命令>` 调用。
//!
//! - `check-deps`：依赖规则 D1～D6
//! - `check-compliance`：合规禁用关键字门禁（R5 §7）
//! - `check-endpoints`：端点只能定义在 `bili23-api` 的接口目录中（ADR-000、R5 §5）
//! - `diff <2.x 目录> <3.x 目录>`：2.22 与 3.x 解析结果的规范化树差分（P2）
//! - `smoke --live`：本机手动运行的真实接口冒烟（ADR-007，不进 CI）
//! - `artifacts-manifest <目录>`：发布产物的 SHA256SUMS 与清单
//! - `coverage-gate <llvm-cov.json>`：按 crate 执行覆盖率门槛（P1 执行清单 Q5）
//! - `ffmpeg fetch | check | dir`：随包 FFmpeg 的下载校验与组件核对（P3 清单第 2 项）
//! - `probe-diff <2.x 目录> <3.x 目录> --pairs <文件>`：真实产物的流信息比对（P3 清单 Q17，本机手动运行）
//! - `pre-release [--skip-realfs]`：发布前在本机运行的全部测试（ADR-009，不进 CI）

mod compliance;
mod coverage;
mod deps;
mod diff;
mod endpoints;
mod ffmpeg;
mod manifest;
mod pre_release;
mod probe_diff;
mod smoke;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "用法：cargo xtask <check-deps | check-compliance | check-endpoints | diff <2.x 目录> <3.x 目录> [--report <文件>] | smoke --live | artifacts-manifest <目录> [--verification <文件>] [--require <检查项>]… | coverage-gate <llvm-cov.json> | ffmpeg <fetch [--target <三元组>] | dir [--target <三元组>] | check [--dir <目录>] | stage --target <三元组> --out <目录> [--sidecar] | notices --out <目录> | verify --target <三元组> <目录> [--signed]> | probe-diff <2.x 目录> <3.x 目录> --pairs <文件> | pre-release [--skip-realfs]>";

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
        Some("diff") => diff::run(&root, &args[1..]),
        Some("smoke") => smoke::run(&root, &args[1..]),
        Some("artifacts-manifest") => manifest::run(&args[1..]),
        Some("coverage-gate") => coverage::run(&root, &args[1..]),
        Some("ffmpeg") => ffmpeg::run(&root, &args[1..]),
        Some("probe-diff") => probe_diff::run(&root, &args[1..]),
        Some("pre-release") => pre_release::run(&root, &args[1..]),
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
