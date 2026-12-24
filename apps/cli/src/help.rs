//! 帮助文本按语言替换。clap 的帮助来自 `cli.rs` 的文档注释（编译期常量），这里在运行时逐项换成译文；
//! clap 自带的字样（Usage、Options、Commands……）保持英文。

use std::any::TypeId;
use std::ffi::OsStr;
use std::marker::PhantomData;

use bili23_domain::Lang;
use clap::builder::{EnumValueParser, PossibleValue, StyledStr, TypedValueParser};
use clap::{Arg, Command, CommandFactory, ValueEnum};

use crate::cli::{Cli, OnExists, RemoveFilesArg, StreamsArg};
use crate::i18n;

/// 带有某种语言帮助文本的命令定义。
pub fn command(l: Lang) -> Command {
    let cmd = Cli::command();
    if l == Lang::ZhCn {
        cmd
    } else {
        localize(cmd, l)
    }
}

/// 按段（空行分隔）查译文：示例等段落在短帮助与长帮助中共用一份。全部没有译文时为 `None`，保留原文。
fn text(l: Lang, s: Option<&StyledStr>) -> Option<String> {
    let s = s?.to_string();
    let mut found = false;
    let out: Vec<&str> = s
        .split("\n\n")
        .map(|p| {
            i18n::lookup(l, p).map_or(p, |t| {
                found = true;
                t
            })
        })
        .collect();
    found.then(|| out.join("\n\n"))
}

fn localize(mut cmd: Command, l: Lang) -> Command {
    if let Some(s) = text(l, cmd.get_about()) {
        cmd = cmd.about(s);
    }
    if let Some(s) = text(l, cmd.get_long_about()) {
        cmd = cmd.long_about(s);
    }
    if let Some(s) = text(l, cmd.get_after_help()) {
        cmd = cmd.after_help(s);
    }
    if let Some(s) = text(l, cmd.get_after_long_help()) {
        cmd = cmd.after_long_help(s);
    }
    cmd.mut_args(|a| localize_arg(a, l))
        .mut_subcommands(|c| localize(c, l))
}

fn localize_arg(mut a: Arg, l: Lang) -> Arg {
    if let Some(s) = text(l, a.get_help()) {
        a = a.help(s);
    }
    if let Some(s) = text(l, a.get_long_help()) {
        a = a.long_help(s);
    }
    if let Some(s) = a.get_help_heading().and_then(|h| i18n::lookup(l, h)) {
        a = a.help_heading(s);
    }
    let ty = a.get_value_parser().type_id();
    if ty == TypeId::of::<OnExists>() {
        a = a.value_parser(LocalizedEnum::<OnExists>::new(l));
    } else if ty == TypeId::of::<StreamsArg>() {
        a = a.value_parser(LocalizedEnum::<StreamsArg>::new(l));
    } else if ty == TypeId::of::<RemoveFilesArg>() {
        a = a.value_parser(LocalizedEnum::<RemoveFilesArg>::new(l));
    }
    a
}

/// 与 clap 的枚举解析器相同，只把各取值的说明换成译文（说明只能由解析器给出，没有别的地方可以替换）。
#[derive(Clone)]
struct LocalizedEnum<E> {
    l: Lang,
    ty: PhantomData<E>,
}

impl<E> LocalizedEnum<E> {
    fn new(l: Lang) -> Self {
        Self { l, ty: PhantomData }
    }
}

impl<E: ValueEnum + Clone + Send + Sync + 'static> TypedValueParser for LocalizedEnum<E> {
    type Value = E;

    fn parse_ref(&self, cmd: &Command, arg: Option<&Arg>, value: &OsStr) -> Result<E, clap::Error> {
        EnumValueParser::<E>::new().parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            E::value_variants()
                .iter()
                .filter_map(ValueEnum::to_possible_value)
                .map(|v| match text(self.l, v.get_help()) {
                    Some(s) => v.help(s),
                    None => v,
                }),
        ))
    }
}
