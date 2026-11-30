//! Bili23 Downloader Next 的命令行前端（ADR-004 D4：只依赖 `bili23-app` 与 `bili23-domain`）。
//!
//! P2 只有开发用的 `bili23 dev …` 子命令（feature `dev`，发布产物不开启，P2 清单 Q15）；正式命令在 P4。

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[cfg(feature = "dev")]
mod dev;
#[cfg(feature = "dev")]
mod dev_download;

/// Bili23 Downloader 3.x
#[derive(Debug, Parser)]
#[command(
    name = "bili23",
    version,
    about = "Bili23 Downloader 3.x（开发中，命令行功能在 P4 实现）"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// 开发用命令（回放、测试身份、真实接口冒烟）
    #[cfg(feature = "dev")]
    #[command(subcommand)]
    Dev(dev::DevCmd),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        #[cfg(feature = "dev")]
        Some(Cmd::Dev(c)) => dev::run(c),
        None => {
            println!(
                "Bili23 Downloader 3.x 仍在开发中，命令行功能尚未实现。使用 --help 查看帮助。"
            );
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// 发布产物（不开 `dev`）的帮助中不出现 `dev` 子命令（P2 清单 Q15）。
    #[test]
    fn help_lists_dev_only_with_feature() {
        let help = Cli::command().render_long_help().to_string();
        assert_eq!(help.contains("dev"), cfg!(feature = "dev"), "{help}");
        Cli::command().debug_assert();
    }
}
