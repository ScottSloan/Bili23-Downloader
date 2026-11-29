//! Bili23 Downloader Next 的命令行前端。
//!
//! P0 阶段只是空壳，用来验证三平台构建、打包与签名流程。正式的命令在 P4 实现（ADR-004、ADR-005）。

use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("--version" | "-V") => {
            println!("bili23 {VERSION}");
            ExitCode::SUCCESS
        }
        None | Some("--help" | "-h") => {
            println!("bili23 {VERSION}");
            println!("Bili23 Downloader 3.x 仍在开发中，命令行功能尚未实现。");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("未知参数：{other}");
            ExitCode::from(2)
        }
    }
}
