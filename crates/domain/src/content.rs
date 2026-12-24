//! 内容类型、形态、来源类型、可用性与标记（草案 01 §3、R1 §2.2）。
//!
//! 2.x 用 19 个属性位组合表达这些维度（`tree.py:65-92`），3.x 把它们拆成**各自独立的显式字段**：
//! 内容类型、条目形态、来源类型都是枚举，只有真正可以叠加的标记才用位标记。

use bitflags::bitflags;
use serde::{Deserialize, Serialize};

/// 为"只有若干单元变体、序列化为稳定代码"的枚举生成 `as_str`、`ALL`、`Display`。
macro_rules! code_enum {
    (
        $(#[$doc:meta])*
        $name:ident { $( $(#[$vdoc:meta])* $variant:ident => $code:literal ),+ $(,)? }
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ::serde::Serialize, ::serde::Deserialize, ::schemars::JsonSchema)]
        pub enum $name {
            $( $(#[$vdoc])* #[serde(rename = $code)] $variant, )+
        }

        impl $name {
            /// 全部取值，按声明顺序。
            pub const ALL: &'static [Self] = &[ $( Self::$variant, )+ ];

            /// 稳定代码（序列化、变量值、配置中使用的形式）。
            pub const fn as_str(self) -> &'static str {
                match self { $( Self::$variant => $code, )+ }
            }

            /// 由稳定代码解析。
            pub fn from_code(code: &str) -> Option<Self> {
                match code { $( $code => Some(Self::$variant), )+ _ => None }
            }

            /// 由调用方手写的代码解析，不区分大小写（CLI 参数、MCP 工具参数）。
            pub fn from_code_ignore_case(code: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.as_str().eq_ignore_ascii_case(code))
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

pub(crate) use code_enum;

code_enum! {
    /// 内容类型（替代 2.x 的 VIDEO / BANGUMI / CHEESE / LESSON / AUDIO 位）。
    /// 同时是命名变量 `content_kind` 的取值（草案 02 §4.2）。
    ContentKind {
        /// 投稿（UGC）
        Ugc => "ugc",
        /// 番剧 / 影视（PGC）
        Pgc => "pgc",
        /// 课堂
        Cheese => "cheese",
        /// 会员购课程
        Lesson => "lesson",
        /// 音频
        Audio => "audio",
    }
}

code_enum! {
    /// 条目形态（替代 NORMAL / PART / INTERACTIVE 位）。分P序号放在条目的 `part_number` 字段中。
    Shape {
        /// 单P
        Single => "single",
        /// 多P稿件中的一P
        Part => "part",
        /// 互动视频的一个节点
        InteractiveNode => "interactive_node",
    }
}

code_enum! {
    /// 来源类型，记录在 Source 上，不放在节点上（替代 `SPACE` / `FAVLIST` / `WATCH_LATER` / `HISTORY` / `WEEKLY` /
    /// `COLLECTION_LIST` 位，草案 01 §3.2）。
    SourceKind {
        /// 直接指向某个内容的链接（投稿、番剧、课堂、课程、音频）
        Direct => "direct",
        /// 个人空间
        Space => "space",
        /// 收藏夹
        Favlist => "favlist",
        /// 稍后再看
        WatchLater => "watch_later",
        /// 历史记录
        History => "history",
        /// 每周必看
        Popular => "popular",
        /// 合集 / 系列列表
        CollectionList => "collection_list",
        /// 歌单
        AudioMenu => "audio_menu",
    }
}

code_enum! {
    /// 节点种类（草案 01 §3.1，替代 `TREE_NODE` 位）。
    NodeKind {
        /// 来源的根节点
        Root => "root",
        /// UGC 合集
        Collection => "collection",
        /// 合集或番剧中的章节
        Section => "section",
        /// 多P稿件
        MultiPart => "multi_part",
        /// 互动视频的剧情图
        InteractiveGraph => "interactive_graph",
        /// 条目（可以下载的最小单元）
        Item => "item",
    }
}

code_enum! {
    /// 条目的可用性（草案 01 §3.2）。2.x 的 `badge` 原文只用于展示，不再承担语义（R1 §4 第 3 条）。
    Availability {
        /// 可以下载
        Available => "available",
        /// 已失效
        Expired => "expired",
        /// 需要登录
        NeedsLogin => "needs_login",
        /// 付费内容
        PaidOnly => "paid_only",
        /// 大会员专享
        VipOnly => "vip_only",
        /// 充电专属
        ChargeOnly => "charge_only",
        /// 地区限制
        RegionLocked => "region_locked",
        /// 未知
        Unknown => "unknown",
    }
}

code_enum! {
    /// 当前登录的账号能不能下载这个条目（由 [`Availability`] 与账号状态换算）。
    ItemAccess {
        /// 可以下载
        Allowed => "allowed",
        /// 可能没有权限：仍然可以选择，能不能下载由服务器在取流时判定（ADR-000，不绕过限制）
        Restricted => "restricted",
        /// 已失效，不能下载
        Invalid => "invalid",
    }
}

code_enum! {
    /// 条目的展开状态（草案 01 §3.4，替代 `NEED_PARSE` 位）。
    Resolution {
        /// 已展开（有 cid）
        Resolved => "resolved",
        /// 未展开，需要二次解析
        Unresolved => "unresolved",
    }
}

code_enum! {
    /// 命名上下文：沿用 2.x 的 11 类，加上音频共 12 个（草案 02 §4.3）。
    NamingContext {
        /// 普通（单P投稿）
        Normal => "normal",
        /// 分P
        Part => "part",
        /// 合集
        Collection => "collection",
        /// 互动视频
        Interactive => "interactive",
        /// 番剧
        Bangumi => "bangumi",
        /// 课程（课堂与会员购课程）
        Course => "course",
        /// 收藏夹
        Favorite => "favorite",
        /// 个人空间
        Space => "space",
        /// 历史记录
        History => "history",
        /// 稍后再看
        WatchLater => "watch_later",
        /// 每周必看
        Weekly => "weekly",
        /// 音频
        Audio => "audio",
    }
}

bitflags! {
    /// 可以叠加的条目标记（草案 01 §3.2）。在 JSON 中按名字序列化，例如 `"PREVIEW | TRIAL"`。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
    #[serde(transparent)]
    pub struct ItemFlags: u32 {
        /// 预告（不参与集号编排，2.x `bangumi.py:103-111`）
        const PREVIEW = 1 << 0;
        /// 试看
        const TRIAL = 1 << 1;
        /// 合作稿件（空间投稿列表的 `is_union_video`）
        const COOPERATION = 1 << 2;
        /// 充电专属稿件（UP 主设置）
        const CHARGING = 1 << 3;
        /// 联合投稿（目前没有接口字段能与"合作"区分，不会设置）
        const UNION = 1 << 4;
    }
}

crate::string_schema!(
    ItemFlags,
    "ItemFlags",
    "条目标记，按名字以 ` | ` 连接，例如 `PREVIEW | TRIAL`；没有标记时为空串"
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt;

    fn roundtrip<T>(all: &[T])
    where
        T: Copy + PartialEq + fmt::Debug + fmt::Display + Serialize + for<'de> Deserialize<'de>,
    {
        for v in all {
            let json = serde_json::to_string(v).unwrap();
            assert_eq!(json, format!("\"{v}\""));
            assert_eq!(serde_json::from_str::<T>(&json).unwrap(), *v);
        }
    }

    #[test]
    fn codes_roundtrip() {
        roundtrip(ContentKind::ALL);
        roundtrip(Shape::ALL);
        roundtrip(SourceKind::ALL);
        roundtrip(NodeKind::ALL);
        roundtrip(Availability::ALL);
        roundtrip(Resolution::ALL);
        roundtrip(NamingContext::ALL);
        assert_eq!(NamingContext::ALL.len(), 12);
        for k in ContentKind::ALL {
            assert_eq!(ContentKind::from_code(k.as_str()), Some(*k));
        }
        assert_eq!(ContentKind::from_code("tv"), None);
        assert_eq!(
            NamingContext::from_code("watch_later"),
            Some(NamingContext::WatchLater)
        );
        assert_eq!(SourceKind::from_code("x"), None);
        assert_eq!(Shape::from_code("part"), Some(Shape::Part));
        assert_eq!(NodeKind::from_code("item"), Some(NodeKind::Item));
        assert_eq!(
            Availability::from_code("expired"),
            Some(Availability::Expired)
        );
        assert_eq!(
            Resolution::from_code("resolved"),
            Some(Resolution::Resolved)
        );
    }

    #[test]
    fn flags_serialize_as_names() {
        // bitflags 在可读格式（JSON、TOML）中按名字序列化，比数字更稳定、更易读
        let f = ItemFlags::PREVIEW | ItemFlags::COOPERATION;
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(json, "\"PREVIEW | COOPERATION\"");
        assert_eq!(serde_json::from_str::<ItemFlags>(&json).unwrap(), f);
        assert!(ItemFlags::default().is_empty());
    }
}
