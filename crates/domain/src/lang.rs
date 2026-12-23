//! 界面语言：GUI 与 CLI 都提供简体中文、繁体中文、英文（与 2.x 相同）。

/// 界面语言。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// 简体中文（文案的源语言）
    ZhCn,
    /// 繁体中文
    ZhTw,
    /// English
    EnUs,
}

impl Lang {
    /// BCP 47 标签。
    pub fn tag(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::EnUs => "en-US",
        }
    }

    /// 由系统语言或用户填写的标签选界面语言：台湾、香港、澳门与 `Hant` 用繁体，其余中文用简体，别的语言用英文。
    pub fn from_locale(tag: &str) -> Self {
        // POSIX 写法 `zh_TW.UTF-8` 只看编码之前的部分
        let tag = tag.trim().split(['.', '@']).next().unwrap_or_default();
        let mut sub = tag.split(['-', '_']).map(str::to_ascii_lowercase);
        if sub.next().as_deref() != Some("zh") {
            return Self::EnUs;
        }
        let sub: Vec<String> = sub.collect();
        let has = |s: &str| sub.iter().any(|x| x == s);
        // 写明了文字时以文字为准（`zh-Hans-HK` 是简体）
        if !has("hans") && ["hant", "tw", "hk", "mo"].into_iter().any(has) {
            Self::ZhTw
        } else {
            Self::ZhCn
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lang;

    #[test]
    fn locale_tags_map_to_supported_languages() {
        for (tag, want) in [
            ("zh-CN", Lang::ZhCn),
            ("zh", Lang::ZhCn),
            ("zh_CN.UTF-8", Lang::ZhCn),
            ("zh-Hans-HK", Lang::ZhCn),
            ("zh-Hant", Lang::ZhTw),
            ("zh_TW.UTF-8", Lang::ZhTw),
            ("ZH-hk", Lang::ZhTw),
            ("en-GB", Lang::EnUs),
            ("ja-JP", Lang::EnUs),
            ("C", Lang::EnUs),
            ("", Lang::EnUs),
        ] {
            assert_eq!(Lang::from_locale(tag), want, "{tag}");
        }
    }
}
