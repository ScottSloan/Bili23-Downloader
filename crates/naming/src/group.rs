//! 产物组与最终基名（草案 02 §6）。一个条目的所有产物（主文件、弹幕、字幕、封面、NFO、元数据）共用一个"最终基名"，
//! 冲突时整组一起改名为 `stem (1)`、`stem (2)`……，主文件和附加文件始终对得上。
//!
//! 限定词是配置中的固定字符串（W4）：首次运行时按界面语言生成默认值，之后切换界面语言也不会改变。
//! "文件是否存在、是否属于同一个 SourceKey"由调用方（媒体库）以回调给出，命名引擎不碰文件系统。

use serde::{Deserialize, Serialize};

/// 附加文件的限定词（W4）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qualifiers {
    /// 弹幕限定词；留空即为 `stem.ass`（#505）
    pub danmaku: String,
    /// 字幕的额外限定词；默认不加，只用语言代码
    pub subtitle: String,
    /// JSON 元数据限定词
    pub metadata: String,
}

impl Qualifiers {
    /// 按界面语言生成默认值（W4）：中文界面 `弹幕` / `info`，其他语言 `danmaku` / `info`；字幕默认不加限定词。
    /// 语言未知时（例如 CLI 读不到系统语言）传空串，按英文处理。
    pub fn defaults_for_locale(locale: &str) -> Self {
        let zh = locale
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("zh"));
        Self {
            danmaku: if zh { "弹幕" } else { "danmaku" }.to_owned(),
            subtitle: String::new(),
            metadata: "info".to_owned(),
        }
    }
}

/// 产物的角色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Artifact {
    /// 主文件（扩展名不含点，例如 `mp4`）
    Main {
        /// 扩展名
        ext: String,
    },
    /// 弹幕（`ass` / `xml` / `json`）
    Danmaku {
        /// 扩展名
        ext: String,
    },
    /// 字幕
    Subtitle {
        /// 稳定的语言代码，例如 `zh-CN`
        lang: String,
        /// 扩展名
        ext: String,
    },
    /// 封面
    Cover {
        /// 扩展名
        ext: String,
    },
    /// NFO
    Nfo,
    /// JSON 元数据
    Metadata,
    /// 合并后保留的原始流（`keep_original_streams`），扩展名由调用方给出，例如 `m4s`、`m4a`
    Original {
        /// 扩展名
        ext: String,
    },
}

/// 组级文件：番剧 / 课程的 `tvshow.nfo`。不随条目的基名改名，放在条目所在目录，已存在时不覆盖（草案 03 §2）。
pub const TVSHOW_NFO: &str = "tvshow.nfo";
/// 组级文件：海报。
pub const POSTER: &str = "poster.jpg";

/// 限定词按文件名规则清洗（ledger 第 20 行 #505；2.x `danmaku.py:resolve_qualifier`）：Windows 文件名中的
/// 非法字符与控制字符替换为 `_`，去掉首尾的空格与点，连续的点合并为一个。清洗后为空则不加限定词。
pub fn clean_qualifier(q: &str) -> String {
    let replaced: String = q
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                || (c as u32) < 0x20
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_matches(|c| c == ' ' || c == '.');
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if !(c == '.' && out.ends_with('.')) {
            out.push(c);
        }
    }
    out
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(".")
}

/// 某个产物在给定基名下的文件名。
pub fn file_name(stem: &str, artifact: &Artifact, q: &Qualifiers) -> String {
    match artifact {
        Artifact::Main { ext } | Artifact::Cover { ext } | Artifact::Original { ext } => {
            join(&[stem, ext])
        }
        Artifact::Danmaku { ext } => join(&[stem, &clean_qualifier(&q.danmaku), ext]),
        Artifact::Subtitle { lang, ext } => join(&[stem, &clean_qualifier(&q.subtitle), lang, ext]),
        Artifact::Nfo => join(&[stem, "nfo"]),
        Artifact::Metadata => join(&[stem, &clean_qualifier(&q.metadata), "json"]),
    }
}

/// 本组产物中最长的后缀（含开头的点），供 [`crate::limits::LimitOptions::reserved_suffix`] 使用。
/// 同时为冲突改名预留 ` (99)` 的长度。
pub fn longest_suffix(artifacts: &[Artifact], q: &Qualifiers) -> String {
    let longest = artifacts
        .iter()
        .map(|a| file_name("", a, q))
        .map(|s| {
            if s.starts_with('.') {
                s
            } else {
                format!(".{s}")
            }
        })
        .max_by_key(|s| (s.encode_utf16().count(), s.len()))
        .unwrap_or_default();
    format!(" (99){longest}")
}

/// 整组产物在给定基名下的文件名（与 `artifacts` 顺序相同）。
pub fn file_names(stem: &str, artifacts: &[Artifact], q: &Qualifiers) -> Vec<String> {
    artifacts.iter().map(|a| file_name(stem, a, q)).collect()
}

/// 冲突处理（整组改名）。`taken(file_name)` 返回该文件名是否已被**别的 SourceKey** 占用；
/// 同一个 SourceKey 的重复下载属于去重范畴，由媒体库处理，不走这里。返回最终基名。
pub fn resolve_stem<F>(stem: &str, artifacts: &[Artifact], q: &Qualifiers, mut taken: F) -> String
where
    F: FnMut(&str) -> bool,
{
    let mut n = 0_u32;
    loop {
        let candidate = if n == 0 {
            stem.to_owned()
        } else {
            format!("{stem} ({n})")
        };
        if !artifacts
            .iter()
            .any(|a| taken(&file_name(&candidate, a, q)))
        {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> Vec<Artifact> {
        vec![
            Artifact::Main { ext: "mp4".into() },
            Artifact::Danmaku { ext: "ass".into() },
            Artifact::Subtitle {
                lang: "zh-CN".into(),
                ext: "srt".into(),
            },
            Artifact::Cover { ext: "jpg".into() },
            Artifact::Nfo,
            Artifact::Metadata,
        ]
    }

    #[test]
    fn names() {
        let q = Qualifiers::defaults_for_locale("zh-CN");
        let names: Vec<String> = group().iter().map(|a| file_name("t", a, &q)).collect();
        assert_eq!(
            names,
            [
                "t.mp4",
                "t.弹幕.ass",
                "t.zh-CN.srt",
                "t.jpg",
                "t.nfo",
                "t.info.json"
            ]
        );
        let en = Qualifiers::defaults_for_locale("en-US");
        assert_eq!(
            file_name("t", &Artifact::Danmaku { ext: "xml".into() }, &en),
            "t.danmaku.xml"
        );
        assert_eq!(Qualifiers::defaults_for_locale(""), en);
        let empty = Qualifiers {
            danmaku: String::new(),
            subtitle: "字幕".into(),
            metadata: "meta".into(),
        };
        assert_eq!(
            file_name("t", &Artifact::Danmaku { ext: "ass".into() }, &empty),
            "t.ass",
            "#505"
        );
        assert_eq!(file_name("t", &group()[2], &empty), "t.字幕.zh-CN.srt");
    }

    #[test]
    fn qualifiers_do_not_follow_ui_language() {
        // 限定词是配置值：写入配置之后，界面语言变化不影响新任务的文件名（草案 02 §11 第 5 条）
        let saved = Qualifiers::defaults_for_locale("zh-CN");
        let after_switch = saved.clone();
        assert_eq!(
            file_name("t", &Artifact::Danmaku { ext: "ass".into() }, &after_switch),
            "t.弹幕.ass"
        );
    }

    #[test]
    fn whole_group_renames_on_conflict() {
        let q = Qualifiers::defaults_for_locale("zh-CN");
        // 别人的同名弹幕已存在：主文件、字幕等一起改名（2.x 只改主文件，附加文件会覆盖别人的文件）
        let existing = ["t.弹幕.ass", "t (1).mp4"];
        let stem = resolve_stem("t", &group(), &q, |n| existing.contains(&n));
        assert_eq!(stem, "t (2)");
        assert_eq!(resolve_stem("t", &group(), &q, |_| false), "t");
    }

    #[test]
    fn custom_qualifiers_are_cleaned() {
        assert_eq!(clean_qualifier(" .a<b>:c..d. "), "a_b__c.d");
        assert_eq!(clean_qualifier("..."), "");
        assert_eq!(clean_qualifier("弹幕"), "弹幕");
        let q = Qualifiers {
            danmaku: "x/y".into(),
            subtitle: String::new(),
            metadata: " . ".into(),
        };
        assert_eq!(
            file_name("t", &Artifact::Danmaku { ext: "xml".into() }, &q),
            "t.x_y.xml"
        );
        assert_eq!(file_name("t", &Artifact::Metadata, &q), "t.json");
        assert_eq!(
            file_names(
                "t",
                &[Artifact::Original { ext: "m4a".into() }, Artifact::Nfo],
                &q
            ),
            ["t.m4a", "t.nfo"]
        );
        assert_eq!((TVSHOW_NFO, POSTER), ("tvshow.nfo", "poster.jpg"));
    }

    #[test]
    fn suffix_budget() {
        let q = Qualifiers::defaults_for_locale("zh-CN");
        let s = longest_suffix(&group(), &q);
        assert!(s.starts_with(" (99)."));
        assert!(
            s.ends_with(".zh-CN.srt") || s.ends_with(".info.json") || s.ends_with(".弹幕.ass"),
            "{s}"
        );
        assert_eq!(longest_suffix(&[], &q), " (99)");
    }
}
