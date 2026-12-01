//! 元数据中的标签与分区（R6 §1.5；P3 清单 Q10）。api 取得、media 写入 NFO 与 JSON，两边共用这里的类型。

use serde::{Deserialize, Serialize};

use crate::content::code_enum;

code_enum! {
    /// 标签的种类（core 归一化后的枚举；接口原样字段放在 [`TagDetail::raw_type`]）。
    TagKind {
        /// 普通标签
        Normal => "normal",
        /// 话题
        Topic => "topic",
        /// 背景音乐
        Bgm => "bgm",
        /// 频道
        Channel => "channel",
        /// 未知（B 站新增的取值）
        Unknown => "unknown",
    }
}

impl TagKind {
    /// 由接口的 `tag_type` 归一化。缺失或为空时视为普通标签。
    pub fn from_raw(raw: Option<&str>) -> Self {
        match raw.map(str::trim).unwrap_or_default() {
            "" | "normal" | "tag" => Self::Normal,
            "topic" => Self::Topic,
            "bgm" => Self::Bgm,
            "old_channel" | "new_channel" | "channel" => Self::Channel,
            _ => Self::Unknown,
        }
    }
}

code_enum! {
    /// 标签的获取结果：区分"没有标签"与"获取失败"（R6 §1.4 第 1 条）。
    TagsStatus {
        /// 取到了，且至少有一个
        Ok => "ok",
        /// 取到了，但没有标签
        Empty => "empty",
        /// 获取失败（风控、网络），媒体库可以据此标记"可刷新"
        Unavailable => "unavailable",
    }
}

/// 一个标签的详情。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagDetail {
    /// 标签 ID（没有时为 0）
    pub id: u64,
    /// 名称
    pub name: String,
    /// 归一化后的种类
    pub kind: TagKind,
    /// 接口中的原始种类字段
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_type: Option<String>,
}

/// 一个条目的标签。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Tags {
    /// 获取结果
    pub status: TagsStatus,
    /// 标签（按接口顺序，名称去重）
    pub details: Vec<TagDetail>,
}

impl Tags {
    /// 获取失败。
    pub const fn unavailable() -> Self {
        Self {
            status: TagsStatus::Unavailable,
            details: Vec::new(),
        }
    }

    /// 由标签列表构造（空列表为 `empty`），名称相同的只保留第一个。
    pub fn from_details(details: Vec<TagDetail>) -> Self {
        let mut seen = std::collections::HashSet::new();
        let details: Vec<TagDetail> = details
            .into_iter()
            .filter(|d| !d.name.is_empty() && seen.insert(d.name.clone()))
            .collect();
        Self {
            status: if details.is_empty() {
                TagsStatus::Empty
            } else {
                TagsStatus::Ok
            },
            details,
        }
    }

    /// 扁平的名称列表（与 2.x、yt-dlp 的 `tags` 同形）。
    pub fn names(&self) -> Vec<String> {
        self.details.iter().map(|d| d.name.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_dedup() {
        assert_eq!(TagKind::from_raw(None), TagKind::Normal);
        assert_eq!(TagKind::from_raw(Some("old_channel")), TagKind::Channel);
        assert_eq!(TagKind::from_raw(Some("topic")), TagKind::Topic);
        assert_eq!(TagKind::from_raw(Some("bgm")), TagKind::Bgm);
        assert_eq!(TagKind::from_raw(Some("xyz")), TagKind::Unknown);
        let t = |n: &str| TagDetail {
            id: 1,
            name: n.into(),
            kind: TagKind::Normal,
            raw_type: None,
        };
        let tags = Tags::from_details(vec![t("a"), t("b"), t("a"), t("")]);
        assert_eq!(tags.status, TagsStatus::Ok);
        assert_eq!(tags.names(), ["a", "b"]);
        assert_eq!(Tags::from_details(vec![]).status, TagsStatus::Empty);
        assert_eq!(Tags::unavailable().status, TagsStatus::Unavailable);
        let v = serde_json::to_value(&tags.details[0]).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"id": 1, "name": "a", "kind": "normal"})
        );
    }
}
