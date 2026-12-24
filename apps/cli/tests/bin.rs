#![allow(clippy::format_push_string, clippy::similar_names)]
//! 黑盒运行 `bili23` 可执行文件（不联网、不需要本地录制）：用法错误、退出码、`--json` 的形状、帮助与输出约定。

mod common;

use clap::{CommandFactory, Parser};
use common::bin;
use serde_json::Value;

#[test]
fn usage_errors_exit_2() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(bin(&["no-such-command"], tmp.path()).code, 2);
    assert_eq!(bin(&["download"], tmp.path()).code, 2);
    assert_eq!(bin(&["--json", "--jsonl", "version"], tmp.path()).code, 2);
    // 不带任何参数：显示帮助，退出码 2（B12）；只给全局选项（`bin` 总会带 --data-dir）同样是用法错误
    let e = bili23_cli::cli::Cli::try_parse_from(["bili23"]).unwrap_err();
    assert_eq!(e.exit_code(), 2);
    assert!(e.to_string().contains("Usage"), "{e}");
    let o = bin(&[], tmp.path());
    assert_eq!(o.code, 2, "{}", o.stderr);
    assert!(o.stderr.contains("缺少命令"), "{}", o.stderr);
    assert_eq!(bin(&["-v"], tmp.path()).code, 2);
    // 链接改由命令自己检查（B16）：一个链接都没有时仍是用法错误
    let o = bin(
        &["--json", "download", "--danmaku", "--dry-run"],
        tmp.path(),
    );
    assert_eq!(o.code, 2, "{}", o.stderr);
    assert_eq!(
        bin(&["download", "--on-exists", "ask", "x"], tmp.path()).code,
        2
    );
    // 参数在 clap 之后才能校验的：同样是 2，并且 `--json` 输出错误文档
    let o = bin(&["--json", "task", "get", "not-an-id"], tmp.path());
    assert_eq!(o.code, 2, "{}", o.stderr);
    assert_eq!(o.error().code, bili23_domain::ErrorCode::ArgInvalid);
}

#[test]
fn json_documents_and_config() {
    let tmp = tempfile::tempdir().unwrap();
    let o = bin(&["--json", "version"], tmp.path());
    assert_eq!(o.code, 0);
    assert_eq!(o.result()["version"], env!("CARGO_PKG_VERSION"));
    // stdout 只有结果文档，日志与提示在 stderr
    assert_eq!(o.stdout.lines().count(), 1);

    let o = bin(
        &[
            "--json",
            "config",
            "set",
            "download.max_concurrent_tasks",
            "4",
        ],
        tmp.path(),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.result()["value"], 4);
    let o = bin(
        &["config", "get", "download.max_concurrent_tasks"],
        tmp.path(),
    );
    assert_eq!(o.stdout.trim(), "4");
    // 超出范围：CFG_INVALID，退出码 1
    let o = bin(
        &[
            "--json",
            "config",
            "set",
            "download.max_concurrent_tasks",
            "99",
        ],
        tmp.path(),
    );
    assert_eq!(o.code, 1);
    assert_eq!(o.error().code, bili23_domain::ErrorCode::CfgInvalid);
    // 导出不含凭据
    let o = bin(&["config", "export"], tmp.path());
    assert!(
        o.stdout.starts_with("# Bili23 Downloader 3.x 配置导出"),
        "{}",
        o.stdout
    );
    // 导出再导入：值还在；文件不存在时报错
    let file = tmp.path().join("exported.toml");
    let file = file.to_str().unwrap();
    assert_eq!(bin(&["config", "export", "-o", file], tmp.path()).code, 0);
    bin(&["config", "reset"], tmp.path());
    let o = bin(&["--json", "config", "import", file], tmp.path());
    assert_eq!(o.code, 0);
    assert!(o.result()["backup"].is_string());
    let o = bin(
        &["config", "get", "download.max_concurrent_tasks"],
        tmp.path(),
    );
    assert_eq!(o.stdout.trim(), "4");
    let o = bin(&["--json", "config", "import", "no-such.toml"], tmp.path());
    assert_eq!(o.error().code, bili23_domain::ErrorCode::IoNotFound);
    let o = bin(&["--json", "config", "path"], tmp.path());
    assert!(
        o.result()["paths"]["data"]
            .as_str()
            .unwrap()
            .ends_with("data")
    );

    // 空的任务库与媒体库
    let o = bin(&["--json", "task", "list"], tmp.path());
    assert_eq!(o.result()["items"], Value::Array(vec![]));
    let o = bin(&["--json", "library", "roots"], tmp.path());
    assert_eq!(o.result(), Value::Array(vec![]));
    let o = bin(&["--json", "library", "item", "bili:ugc:1:2"], tmp.path());
    // W21-a：LIB_NOT_FOUND 的退出码是 1，不是 9
    assert_eq!(
        (o.code, o.error().code),
        (1, bili23_domain::ErrorCode::LibNotFound)
    );
    // 明确写出来的作品 ID 不存在时要报错，不能当成没有东西可刷新
    let o = bin(
        &["--json", "library", "refresh", "--work", "g:1"],
        tmp.path(),
    );
    assert_eq!(
        (o.code, o.error().code),
        (1, bili23_domain::ErrorCode::LibNotFound)
    );
}

#[test]
fn doctor_offline_and_completions() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("diag.zip");
    let o = bin(
        &[
            "--json",
            "doctor",
            "--offline",
            "--bundle",
            zip.to_str().unwrap(),
        ],
        tmp.path(),
    );
    assert_eq!(o.code, 0);
    let files = o.result()["files"].clone();
    for f in ["README.txt", "doctor.json", "config.toml"] {
        assert!(files.as_array().unwrap().iter().any(|x| x == f), "{files}");
    }
    assert!(std::fs::read(&zip).unwrap().starts_with(b"PK"));
    let o = bin(&["--json", "doctor", "--offline"], tmp.path());
    let r = o.result();
    let ids: Vec<&str> = r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(
        ids.contains(&"ffmpeg") && ids.contains(&"engine_lock"),
        "{ids:?}"
    );
    // 有故障项时退出 1，否则 0
    let healthy = r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["status"] != "fail");
    assert_eq!(o.code, u8::from(!healthy));
    // 日志写在数据目录下的 logs/（按天滚动）
    let logs: Vec<_> = std::fs::read_dir(tmp.path().join("logs"))
        .unwrap()
        .collect();
    assert!(!logs.is_empty());

    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let o = bin(&["completions", shell], tmp.path());
        assert_eq!(o.code, 0, "{shell}");
        assert!(o.stdout.contains("bili23"), "{shell}");
    }
    // NO_COLOR：输出不含 ANSI 转义
    let o = bin(&["doctor", "--offline"], tmp.path());
    assert!(!o.stdout.contains('\u{1b}') && !o.stderr.contains('\u{1b}'));
}

/// 帮助文本是 CLI 契约的一部分（参数名、子命令名）。
#[test]
fn help_snapshot() {
    let mut cmd = bili23_cli::cli::Cli::command();
    let mut out = String::new();
    for sub in ["", "download", "task", "library", "config", "login"] {
        let c = if sub.is_empty() {
            &mut cmd
        } else {
            cmd.find_subcommand_mut(sub).unwrap()
        };
        out.push_str(&format!("===== {sub}\n{}\n", c.render_long_help()));
    }
    // dev 子命令只在开发版中出现
    let out: String = out
        .lines()
        .filter(|l| !l.trim_start().starts_with("dev "))
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(out);
}
