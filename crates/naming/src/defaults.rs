//! 3.x 的默认规则（草案 02 §9 的表格，按 2.x `config.py:167-252` 转写），以及"以单视频下载"内置规则（§4.3）。

use bili23_domain::NamingContext;

use crate::ast::{NamingRule, RULE_SCHEMA_VERSION, RuleOptions};
use crate::catalog::CATALOG_VERSION;
use crate::text;

/// 各命名上下文的默认规则文本。
pub const fn default_text(ctx: NamingContext) -> &'static str {
    match ctx {
        NamingContext::Normal => "{leaf_title}",
        NamingContext::Part => "{parent_title}/P{p|pad:2}-{leaf_title}",
        // 单P稿件不再多出一层同名目录【已定】。草案 02 v0.2 写的是 `{parent_title ?? leaf_title}/`，
        // 但单P时它会取到 leaf_title，反而多出一层同名目录；改用可选目录层（P1 修正，草案 02 v0.3）
        NamingContext::Collection => {
            "{collection_title}/<{section_title}/><{parent_title}/><P{p|pad:2}->{leaf_title}"
        }
        NamingContext::Interactive => "{parent_title}/{leaf_title}",
        NamingContext::Bangumi => "{season_title}/{episode_title}",
        NamingContext::Course => "{series_title}/{episode_title}",
        NamingContext::Favorite => {
            "{favorites_owner_id}_{favorites_owner}/{favorites_name}/{parent_title}/<P{p|pad:2}->{leaf_title}"
        }
        NamingContext::Space => {
            "{space_owner_id}_{space_owner}/{parent_title}/<P{p|pad:2}->{leaf_title}"
        }
        NamingContext::History | NamingContext::WatchLater => {
            "{source_title}/{parent_title}/<P{p|pad:2}->{leaf_title}"
        }
        NamingContext::Weekly => "{source_title}/{leaf_title}",
        NamingContext::Audio => "{source_title}/{uploader} - {leaf_title}",
    }
}

fn rule(id: String, text: &str) -> NamingRule {
    NamingRule {
        name: id.clone(),
        id,
        schema_version: RULE_SCHEMA_VERSION,
        catalog_version: CATALOG_VERSION,
        template: text::parse(text).expect("内置规则必须合法"),
        options: RuleOptions::default(),
    }
}

/// 某个命名上下文的默认规则。规则 ID 形如 `builtin.collection`。
pub fn default_rule(ctx: NamingContext) -> NamingRule {
    rule(format!("builtin.{ctx}"), default_text(ctx))
}

/// "以单视频下载"内置规则（2.x 的 `DOWNLOAD_AS_SINGLE_VIDEO`，在下载选项中显式选用）。
pub fn single_video_rule() -> NamingRule {
    rule("builtin.single_video".to_owned(), "{leaf_title}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::validate::{has_errors, validate};

    #[test]
    fn all_defaults_are_valid_and_roundtrip() {
        let c = Catalog::builtin();
        for ctx in NamingContext::ALL {
            let r = default_rule(*ctx);
            assert_eq!(r.id, format!("builtin.{ctx}"));
            let d = validate(&r.template, &c, Some(*ctx));
            assert!(!has_errors(&d), "{ctx}: {d:?}");
            assert_eq!(text::format(&r.template), default_text(*ctx));
        }
        assert_eq!(text::format(&single_video_rule().template), "{leaf_title}");
    }
}
