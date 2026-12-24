//! Bili23 Downloader 3.x 的命令行（P4：CLI alpha；ADR-004 D4：只依赖 `bili23-app` 与 `bili23-domain`）。
//!
//! 命令层做成库：[`run`] 接受解析好的参数与 [`Env`]（应用选项、输出流、是否交互、中断令牌），返回退出码。
//! `main.rs` 只做进程级的初始化（日志、panic hook、Ctrl-C、运行时）；端到端测试在进程内调用 [`run`]，
//! 注入回放传输层与假 CDN（P4 清单第 4、8 项）。
//!
//! 约定（Plan 9.3）：结果写标准输出，提示、进度与日志写标准错误；`--json` 输出一个 JSON 文档，`--jsonl` 逐行输出事件封套、
//! 最后一行是结果；退出码见 [`exit`]。命令只做"参数 → App 用例 → 输出"，不写业务逻辑。

// 命令行的文案都是逐段拼接的中文句子，用 push_str(format!) 比 write! 更好读
#![allow(clippy::format_push_string)]

pub mod cli;
mod cmd;
mod ctx;
#[cfg(feature = "dev")]
pub mod dev;
#[cfg(feature = "dev")]
mod dev_download;
pub mod exit;
pub mod help;
pub mod i18n;
mod msg;
mod show;
mod wait;

pub use ctx::{Env, Shared};

use cli::{Cli, Cmd};
use ctx::Ctx;

/// CLI 顶层 JSON 输出的格式版本（W21-b：`schema_version` 只在事件封套与 CLI 顶层输出上）。
pub const CLI_SCHEMA_VERSION: u32 = 1;

/// 运行一条命令，返回退出码。中断（`env.interrupt`）时按退出协议落盘后返回 130。
pub async fn run(cli: Cli, env: Env) -> u8 {
    let interrupt = env.interrupt.clone();
    let resumable = matches!(cli.cmd, Some(Cmd::Download(_) | Cmd::Task(_)));
    let mut ctx = Ctx::new(cli.global, env);
    let code = match cli.cmd {
        None => {
            // 只给了全局选项（不带任何参数时 clap 已经显示帮助并以 2 退出）：用法错误
            ctx.note(t!(
                ctx.lang,
                "缺少命令：bili23 <命令> …（命令列表见 bili23 --help）"
            ));
            exit::USAGE
        }
        Some(cmd) => {
            tokio::select! {
                code = dispatch(&mut ctx, cmd) => code,
                () = interrupt.cancelled() => {
                    ctx.note(t!(ctx.lang, "已中断，保存进度中（再按 Ctrl-C 立即退出）"));
                    exit::INTERRUPTED
                }
            }
        }
    };
    ctx.shutdown().await;
    if code == exit::INTERRUPTED && resumable {
        ctx.note(t!(ctx.lang, "续传：重新运行同一条命令，或 bili23 task run"));
    }
    code
}

async fn dispatch(ctx: &mut Ctx, cmd: Cmd) -> u8 {
    let r = match cmd {
        Cmd::Login(c) => cmd::account::login(ctx, c).await,
        Cmd::Logout => cmd::account::logout(ctx).await,
        Cmd::Parse(a) => cmd::parse::run(ctx, a).await,
        Cmd::Download(a) => cmd::download::run(ctx, a).await,
        Cmd::Task(c) => cmd::task::run(ctx, c).await,
        Cmd::Config(c) => cmd::config::run(ctx, c).await,
        Cmd::Library(c) => cmd::library::run(ctx, c).await,
        Cmd::Doctor {
            offline,
            bundle: None,
        } => cmd::system::doctor(ctx, offline).await,
        Cmd::Doctor {
            offline,
            bundle: Some(path),
        } => cmd::system::doctor_bundle(ctx, path, offline).await,
        Cmd::Version { check } => cmd::system::version(ctx, check).await,
        Cmd::Mcp { read_only } => cmd::mcp::run(ctx, read_only).await,
        Cmd::Completions { shell } => cmd::system::completions(ctx, shell),
        #[cfg(feature = "dev")]
        Cmd::Dev(_) => Ok(exit::USAGE),
    };
    match r {
        Ok(code) => code,
        Err(e) => ctx.fail(&e),
    }
}
