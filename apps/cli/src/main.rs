//! `bili23` 可执行文件：进程级的初始化（日志、panic hook、Ctrl-C、运行时），命令本身在库中（[`bili23_cli::run`]）。

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bili23_app::AppOptions;
use bili23_app::logging::{LogOptions, write_crash_report};
#[cfg(feature = "dev")]
use bili23_cli::cli::Cmd;
use bili23_cli::{Env, cli::Cli, exit, help, i18n, t};
use bili23_domain::Lang;
use clap::FromArgMatches;
use tokio_util::sync::CancellationToken;

/// 先定下界面语言，再用这种语言的命令定义解析参数（`--help` 与参数错误在这里直接退出）。
fn parse_args() -> (Lang, Cli) {
    let lang = i18n::detect(
        std::env::args_os().skip(1),
        std::env::var(i18n::LANG_ENV).ok().as_deref(),
        bili23_app::startup_language,
    );
    let mut cmd = help::command(lang);
    let cli = Cli::from_arg_matches(&cmd.clone().get_matches())
        .unwrap_or_else(|e| e.format(&mut cmd).exit());
    (lang, cli)
}

fn main() -> ExitCode {
    let (lang, cli) = parse_args();
    #[cfg(feature = "dev")]
    if let Some(Cmd::Dev(c)) = cli.cmd {
        return bili23_cli::dev::run(c);
    }
    let g = &cli.global;
    let color =
        !g.no_color && std::env::var_os("NO_COLOR").is_none() && std::io::stderr().is_terminal();
    // 日志目录：与 App 相同的规则（`--data-dir`、`BILI23_DATA_DIR`、便携模式、系统目录）
    let log_dir = bili23_app::logging::default_dir(g.data_dir.clone());
    let _log = log_dir.as_ref().and_then(|dir| {
        let stderr = if g.quiet {
            None
        } else {
            Some(
                match g.verbose {
                    0 => "warn",
                    1 => "info",
                    _ => "debug",
                }
                .to_owned(),
            )
        };
        match bili23_app::logging::init(&LogOptions {
            dir: dir.clone(),
            file_prefix: "bili23-cli".into(),
            stderr,
            file: "info".into(),
            ansi: color,
        }) {
            Ok((guard, warning)) => {
                if let Some(w) = warning {
                    tracing::warn!(code = %w.code, dev_message = %w.dev_message, "log directory unavailable");
                }
                Some(guard)
            }
            Err(_) => None,
        }
    });
    // panic hook：写本地崩溃报告（Plan 10.3），不联网上报
    let crash_dir = log_dir.clone();
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let message = format!("{info}\n\nbacktrace:\n{bt}");
        tracing::error!("panic: {info}");
        match crash_dir
            .as_deref()
            .and_then(|d| write_crash_report(d, "bili23", &message))
        {
            Some(p) => eprintln!("{}", t!(lang, "错误：内部错误，崩溃报告：{0}", p.display())),
            None => default_hook(info),
        }
    }));

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("{}", t!(lang, "错误：无法启动运行时：{0}", e));
            return ExitCode::from(exit::ERROR);
        }
    };
    let interrupt = CancellationToken::new();
    let stdin_tty = std::io::stdin().is_terminal();
    let stderr_tty = std::io::stderr().is_terminal();
    let env = Env {
        options: AppOptions {
            program: "bili23".into(),
            ..AppOptions::default()
        },
        lang,
        stdout: Env::shared(std::io::stdout()),
        stderr: Env::shared(std::io::stderr()),
        stdin: Arc::new(std::sync::Mutex::new(Box::new(std::io::BufReader::new(
            std::io::stdin(),
        )))),
        interactive: stdin_tty && stderr_tty,
        progress: stderr_tty,
        interrupt: interrupt.clone(),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.block_on(async move {
            // 第一次 Ctrl-C：按退出协议落盘后退出 130；第二次：立即退出 130（Q14）
            let token = interrupt.clone();
            tokio::spawn(async move {
                let pressed = AtomicBool::new(false);
                while tokio::signal::ctrl_c().await.is_ok() {
                    if pressed.swap(true, Ordering::SeqCst) {
                        std::process::exit(i32::from(exit::INTERRUPTED));
                    }
                    token.cancel();
                }
            });
            bili23_cli::run(cli, env).await
        })
    }));
    match result {
        Ok(code) => ExitCode::from(code),
        Err(_) => ExitCode::from(exit::ERROR),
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
        assert_eq!(help.contains("dev  "), cfg!(feature = "dev"), "{help}");
        Cli::command().debug_assert();
    }
}
