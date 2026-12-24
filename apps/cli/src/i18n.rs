//! 界面语言与译文：简体中文是源语言，以中文原文为键查 `i18n/<语言>.json`，缺译文时显示中文原文。
//!
//! - 占位符写成 `{0}`、`{1}`；文案一律经过 [`t!`](crate::t)，`tests/i18n.rs` 核对源码中的键与译文文件一一对应；
//! - 语言在进程启动时由 [`detect`] 定下，随 [`crate::Env`] 传给各命令，不用全局变量：测试在同一进程中并行跑多个 `Env`。

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Display;
use std::path::PathBuf;
use std::sync::OnceLock;

use bili23_domain::Lang;
use clap::ValueEnum;

use crate::cli::LangArg;

/// 覆盖界面语言的环境变量。
pub const LANG_ENV: &str = "BILI23_LANG";

type Table = HashMap<String, String>;

/// 一种语言的译文；源语言没有译文表。
fn table(l: Lang) -> Option<&'static Table> {
    static ZH_TW: OnceLock<Table> = OnceLock::new();
    static EN_US: OnceLock<Table> = OnceLock::new();
    let (cell, json) = match l {
        Lang::ZhCn => return None,
        Lang::ZhTw => (&ZH_TW, include_str!("../i18n/zh-TW.json")),
        Lang::EnUs => (&EN_US, include_str!("../i18n/en-US.json")),
    };
    // 译文文件随程序编译，格式由测试保证；万一解析不了就全部显示中文
    Some(cell.get_or_init(|| serde_json::from_str(json).unwrap_or_default()))
}

/// 查一条译文；源语言或缺译文时为 `None`。
pub fn lookup(l: Lang, key: &str) -> Option<&'static str> {
    table(l)?.get(key).map(String::as_str)
}

/// 译文，缺译文时为中文原文。一般经 [`t!`](crate::t) 调用。
pub fn tr(l: Lang, key: &'static str) -> &'static str {
    lookup(l, key).unwrap_or(key)
}

/// 把 `{0}`、`{1}`……换成参数；其他花括号原样保留。
pub fn fill(text: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16 * args.len());
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let arg = rest.find('}').and_then(|end| {
            let n = rest[1..end].parse::<usize>().ok()?;
            Some((args.get(n)?, end))
        });
        if let Some((a, end)) = arg {
            out.push_str(&a.to_string());
            rest = &rest[end + 1..];
        } else {
            out.push('{');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// 原文要几个参数（最大的占位符编号加一；编号只有一位）。[`t!`](crate::t) 在编译期用它核对参数个数。
pub const fn arity(key: &str) -> usize {
    let b = key.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i + 2 < b.len() {
        if b[i] == b'{' && b[i + 1].is_ascii_digit() && b[i + 2] == b'}' {
            let k = (b[i + 1] - b'0') as usize + 1;
            if k > n {
                n = k;
            }
        }
        i += 1;
    }
    n
}

/// 按语言取文案：`t!(lang, "未登录")` 得到 `&'static str`，`t!(lang, "共 {0} 项", n)` 得到 `String`。
#[macro_export]
macro_rules! t {
    ($l:expr, $key:literal) => {{
        const _: () = assert!($crate::i18n::arity($key) == 0, "文案缺少参数");
        $crate::i18n::tr($l, $key)
    }};
    ($l:expr, $key:literal, $($arg:expr),+ $(,)?) => {{
        const _: () = assert!(
            $crate::i18n::arity($key) == [$(stringify!($arg)),+].len(),
            "文案的占位符与参数个数不一致"
        );
        $crate::i18n::fill($crate::i18n::tr($l, $key), &[$(&$arg as &dyn ::std::fmt::Display),+])
    }};
}

/// 定下界面语言：`--lang` > 环境变量 `BILI23_LANG` > 配置 `ui.language` > 系统语言。
///
/// 帮助文本与参数错误在 clap 解析之前就要知道语言，所以从原始参数里先找出 `--lang` 与 `--data-dir`；值写错时不管，
/// 随后由 clap 报错。`configured` 按数据根目录给出后两级（[`bili23_app::startup_language`]）；前两级写 `auto` 时直接用它。
pub fn detect(
    args: impl IntoIterator<Item = OsString>,
    env: Option<&str>,
    configured: impl FnOnce(Option<PathBuf>) -> Lang,
) -> Lang {
    let args: Vec<OsString> = args.into_iter().take_while(|a| a != "--").collect();
    let flag = value_of(&args, "--lang")
        .and_then(|v| LangArg::from_str(&v.to_string_lossy(), true).ok())
        .map(LangArg::chosen);
    let chosen = match flag {
        Some(c) => c,
        None => env
            .map(str::trim)
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("auto"))
            .map(Lang::from_locale),
    };
    chosen.unwrap_or_else(|| configured(value_of(&args, "--data-dir").map(PathBuf::from)))
}

/// 原始参数中 `--name 值` 或 `--name=值` 的值。
fn value_of(args: &[OsString], name: &str) -> Option<OsString> {
    args.iter().enumerate().find_map(|(i, a)| {
        if a == name {
            return args.get(i + 1).cloned();
        }
        // 写成 `=` 的值若不是合法的 Unicode 就不认：只影响启动前看不看得到那份配置里的语言
        Some(a.to_str()?.strip_prefix(name)?.strip_prefix('=')?.into())
    })
}
