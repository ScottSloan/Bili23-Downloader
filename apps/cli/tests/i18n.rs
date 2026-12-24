//! 界面语言：源码、帮助文本与译文文件一一对应，三种语言的帮助，语言来源的优先级。

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use bili23_cli::cli::Cli;
use bili23_cli::{help, i18n};
use bili23_domain::Lang;
use clap::{Command, CommandFactory};
use common::{bin, bin_lang};

const LANGS: [Lang; 3] = [Lang::ZhCn, Lang::ZhTw, Lang::EnUs];

fn han(c: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&c)
}

/// 需要翻译的文字：含汉字或中文标点。
fn chinese(s: &str) -> bool {
    s.chars()
        .any(|c| han(c) || matches!(c, '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ffef}'))
}

/// 源码中的字符串字面量（去掉注释，展开转义），到测试模块为止。
fn literals(src: &str) -> Vec<String> {
    let src = src.split("#[cfg(test)]\nmod tests").next().unwrap();
    let mut out = Vec::new();
    let mut it = src.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '/' if it.peek() == Some(&'/') => while it.next().is_some_and(|c| c != '\n') {},
            // 字符字面量；生命周期没有收尾的引号，跳过一个字符没有影响
            '\'' => {
                if it.next() == Some('\\') {
                    it.next();
                }
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match it.next().expect("字符串没有结束") {
                        '"' => break,
                        '\\' => match it.next().unwrap() {
                            'n' => s.push('\n'),
                            '\n' => while it.next_if(|c| c.is_whitespace()).is_some() {},
                            c => s.push(c),
                        },
                        c => s.push(c),
                    }
                }
                out.push(s);
            }
            _ => {}
        }
    }
    out
}

/// 命令层源码中的全部中文字面量。每一条都应当是译文的键：漏用 `t!` 的文案会因为译文中没有它而被发现。
fn source_keys() -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files
        .iter()
        .filter(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            // 开发命令不翻译；cli.rs 是帮助文本，由 help_keys 从命令定义中取；i18n.rs 里只有编译期断言的说明
            !matches!(name, "dev.rs" | "dev_download.rs" | "cli.rs" | "i18n.rs")
        })
        .flat_map(|p| literals(&std::fs::read_to_string(p).unwrap().replace('\r', "")))
        .filter(|s| chinese(s))
        .collect()
}

/// 命令定义中的全部中文帮助文本，按段。
fn help_keys(cmd: &Command, out: &mut BTreeSet<String>) {
    let mut texts: Vec<String> = [
        cmd.get_about(),
        cmd.get_long_about(),
        cmd.get_after_help(),
        cmd.get_after_long_help(),
    ]
    .into_iter()
    .flatten()
    .map(ToString::to_string)
    .collect();
    for a in cmd.get_arguments() {
        texts.extend(a.get_help().map(ToString::to_string));
        texts.extend(a.get_long_help().map(ToString::to_string));
        texts.extend(a.get_help_heading().map(ToOwned::to_owned));
        if !a.is_hide_possible_values_set() {
            for v in a.get_possible_values() {
                texts.extend(v.get_help().map(ToString::to_string));
            }
        }
    }
    out.extend(
        texts
            .iter()
            .flat_map(|t| t.split("\n\n"))
            .filter(|p| chinese(p))
            .map(ToOwned::to_owned),
    );
    for c in cmd.get_subcommands().filter(|c| c.get_name() != "dev") {
        help_keys(c, out);
    }
}

fn translations(l: Lang) -> BTreeMap<String, String> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("i18n/{}.json", l.tag()));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// `{0}`、`{eta}` 这样的占位符。
fn placeholders(s: &str) -> BTreeSet<&str> {
    s.split('{')
        .skip(1)
        .filter_map(|x| x.split_once('}'))
        .map(|(name, _)| name)
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect()
}

#[test]
fn translations_match_source() {
    let mut keys = source_keys();
    help_keys(&Cli::command(), &mut keys);
    assert!(keys.len() > 200, "只找到 {} 个键", keys.len());
    for l in [Lang::ZhTw, Lang::EnUs] {
        let map = translations(l);
        let have: BTreeSet<String> = map.keys().cloned().collect();
        let missing: Vec<_> = keys.difference(&have).collect();
        let unused: Vec<_> = have.difference(&keys).collect();
        assert!(
            missing.is_empty() && unused.is_empty(),
            "{}：缺译文 {missing:#?}\n源码中没有的键 {unused:#?}",
            l.tag()
        );
        for (k, v) in &map {
            assert!(!v.trim().is_empty(), "{}：译文为空：{k}", l.tag());
            assert_eq!(placeholders(k), placeholders(v), "{}：{k}", l.tag());
            if l == Lang::EnUs {
                assert!(!chinese(v), "英文译文中有中文：{v}");
            }
        }
    }
}

/// 全部命令的长帮助与短帮助。
fn render(cmd: &mut Command, out: &mut String) {
    out.push_str(&cmd.render_long_help().to_string());
    out.push_str(&cmd.render_help().to_string());
    for c in cmd.get_subcommands_mut().filter(|c| c.get_name() != "dev") {
        render(c, out);
    }
}

#[test]
fn help_in_every_language() {
    for l in LANGS {
        help::command(l).debug_assert();
        let mut text = String::new();
        render(&mut help::command(l), &mut text);
        let text: String = text
            .lines()
            // 开发版的 dev 子命令只有中文
            .filter(|x| !x.trim_start().starts_with("dev "))
            .collect::<Vec<_>>()
            .join("\n");
        match l {
            Lang::ZhCn => assert!(text.contains("全局选项:") && text.contains("库中已有时怎么做")),
            Lang::ZhTw => assert!(text.contains("全域選項:") && !text.contains("库中已有")),
            Lang::EnUs => {
                assert!(text.contains("Global options:"));
                let left: Vec<&str> = text.lines().filter(|x| chinese(x)).collect();
                assert!(left.is_empty(), "英文帮助中有中文：{left:#?}");
            }
        }
    }
    // 换了帮助文本之后，枚举参数仍按原来的取值与别名解析
    let m = help::command(Lang::EnUs)
        .try_get_matches_from(["bili23", "download", "x", "--on-exists", "overwrite"])
        .unwrap();
    let (_, m) = m.subcommand().unwrap();
    assert_eq!(
        m.get_one::<bili23_cli::cli::OnExists>("on_exists"),
        Some(&bili23_cli::cli::OnExists::Replace)
    );
}

#[test]
fn english_help_snapshot() {
    let mut cmd = help::command(Lang::EnUs);
    let root: String = cmd
        .render_long_help()
        .to_string()
        .lines()
        .filter(|l| !l.trim_start().starts_with("dev "))
        .collect::<Vec<_>>()
        .join("\n");
    let download = cmd.find_subcommand_mut("download").unwrap();
    insta::assert_snapshot!(format!(
        "{root}\n\n===== download\n{}",
        download.render_long_help()
    ));
}

#[test]
fn fill_and_arity() {
    assert_eq!(i18n::arity("共 {0} 项，{1}"), 2);
    assert_eq!(i18n::arity("剩余 {eta}"), 0);
    let (a, b) = ("{1}", 7);
    assert_eq!(i18n::fill("{1}-{0} {eta} {", &[&a, &b]), "7-{1} {eta} {");
    // 缺译文时为原文
    assert_eq!(i18n::tr(Lang::EnUs, "没有这一条"), "没有这一条");
    assert_eq!(i18n::tr(Lang::ZhCn, "未登录"), "未登录");
}

#[test]
fn language_precedence() {
    let detect = |args: &[&str], env: Option<&str>| {
        i18n::detect(args.iter().map(OsString::from), env, |dir| {
            // 数据目录要传给"配置 > 系统语言"这一级
            if dir.as_deref() == Some(Path::new("tw")) {
                Lang::ZhTw
            } else {
                Lang::ZhCn
            }
        })
    };
    // --lang 最优先，两种写法、任意位置、不区分大小写
    assert_eq!(detect(&["--lang", "en-US"], Some("zh-CN")), Lang::EnUs);
    assert_eq!(
        detect(&["task", "list", "--lang=ZH-tw"], Some("en-US")),
        Lang::ZhTw
    );
    // 其次环境变量，写法与系统语言相同
    assert_eq!(detect(&["--data-dir", "tw"], Some("en-US")), Lang::EnUs);
    assert_eq!(detect(&[], Some("zh_TW.UTF-8")), Lang::ZhTw);
    // 再次是配置与系统语言
    assert_eq!(detect(&["--data-dir", "tw"], None), Lang::ZhTw);
    assert_eq!(detect(&["--data-dir=tw"], Some("")), Lang::ZhTw);
    assert_eq!(detect(&["--data-dir=tw"], Some("auto")), Lang::ZhTw);
    assert_eq!(
        detect(&["--lang", "auto", "--data-dir=tw"], Some("en-US")),
        Lang::ZhTw
    );
    // `--` 之后不是选项；写错的值留给 clap 报错
    assert_eq!(detect(&["--", "--lang", "en-US"], None), Lang::ZhCn);
    assert_eq!(detect(&["--lang", "xx"], Some("en-US")), Lang::EnUs);
}

#[test]
fn command_line_language() {
    let tmp = tempfile::tempdir().unwrap();
    // 典型错误：--lang 覆盖 `bin` 设置的 BILI23_LANG=zh-CN
    let o = bin(&["--lang", "en-US", "task", "get", "nope"], tmp.path());
    assert_eq!(o.code, 2);
    assert_eq!(o.stderr.trim(), "Error: Invalid task ID: nope");
    let o = bin(&["task", "get", "nope"], tmp.path());
    assert_eq!(o.stderr.trim(), "错误：任务 ID 无效：nope");
    assert_eq!(bin(&["--lang", "fr", "version"], tmp.path()).code, 2);
    // 配置 `ui.language` 在 --data-dir 指向的目录里；环境变量优先于它
    let o = bin(&["config", "set", "ui.language", "zh-TW"], tmp.path());
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = bin_lang(&["task", "get", "nope"], tmp.path(), "auto");
    assert_eq!(o.stderr.trim(), "錯誤：任務 ID 無效：nope");
    let o = bin_lang(&["--help"], tmp.path(), "");
    assert!(o.stdout.contains("全域選項:"), "{}", o.stdout);
    let o = bin_lang(&["--help"], tmp.path(), "en-US");
    assert!(o.stdout.contains("Global options:"), "{}", o.stdout);
    // `--json` 的结构与语言无关
    let json = |lang| {
        bin(
            &["--lang", lang, "--json", "task", "get", "nope"],
            tmp.path(),
        )
        .stdout
    };
    assert_eq!(json("en-US"), json("zh-CN"));
}
