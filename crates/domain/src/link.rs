//! 链接识别的结果类型。识别逻辑在 `bili23-api::url`（P1 执行清单 Q1），domain 只定义数据。

use serde::{Deserialize, Serialize};

use crate::content::code_enum;

code_enum! {
    /// 13 类链接。代码与 2.x 的解析类型标识一致（`util/common/data/url_pattern.py:4-24`）。
    LinkKind {
        /// 投稿视频
        Video => "video",
        /// 番剧 / 影视
        Bangumi => "bangumi",
        /// 课堂
        Cheese => "cheese",
        /// 会员购课程
        Lesson => "lesson",
        /// 合集 / 系列列表
        List => "list",
        /// 收藏夹
        Favlist => "favlist",
        /// 个人空间
        Space => "space",
        /// 每周必看
        Popular => "popular",
        /// 稍后再看（程序内部伪链接 `bili23://watch_later`）
        WatchLater => "watch_later",
        /// 历史记录（程序内部伪链接 `bili23://history`）
        History => "history",
        /// 活动页
        Festival => "festival",
        /// 短链（`b23.tv`、`bili2233.cn`），展开要发请求，在 P2 处理
        B23 => "b23",
        /// 音频
        Audio => "audio",
    }
}

/// 投稿的标识。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum VideoRef {
    /// BV 号（原样保留大小写）
    Bvid(String),
    /// av 号
    Aid(u64),
}

/// 番剧链接指向的对象。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum BangumiRef {
    /// `ep{id}`
    Episode(u64),
    /// `ss{id}`
    Season(u64),
    /// `md{id}`（需要请求一次才能换成 season）
    Media(u64),
}

/// 课堂链接指向的对象。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum CheeseRef {
    /// `ep{id}`
    Episode(u64),
    /// `ss{id}`
    Season(u64),
}

/// 合集 / 系列列表链接的形式。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ListRef {
    /// `space.bilibili.com/{mid}/lists/{id}?type=season`
    Season {
        /// 合集 ID
        id: u64,
    },
    /// `space.bilibili.com/{mid}/lists/{id}?type=series`
    Series {
        /// 系列 ID
        id: u64,
    },
    /// 播放页 `www.bilibili.com/list/{mid}?sid=…&oid=…&bvid=…`：sid 可能是合集也可能是系列，
    /// 要结合视频判断（2.x `list.py:81-100`），在 P2 处理
    PlayPage {
        /// `sid` 参数
        sid: Option<u64>,
        /// `oid` 参数（即 aid）
        oid: Option<u64>,
        /// `bvid` 参数
        bvid: Option<String>,
    },
    /// 只有列表页地址，没有给出具体列表
    Unspecified,
}

/// 音频链接指向的对象。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AudioRef {
    /// 单曲 `au{id}`
    Song(u64),
    /// 歌单 `am{id}`
    Menu(u64),
}

/// 从链接本身（不发请求）能得到的目标信息。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinkTarget {
    /// 投稿
    Video {
        /// BV 号或 av 号
        video: VideoRef,
        /// 链接中的 `p=` 分P页码
        page: Option<u32>,
    },
    /// 番剧
    Bangumi {
        /// 指向的对象
        target: BangumiRef,
    },
    /// 课堂
    Cheese {
        /// 指向的对象
        target: CheeseRef,
    },
    /// 会员购课程；三个 ID 齐全才能解析（2.x `lesson.py:74-88`）
    Lesson {
        /// `courseId`
        course_id: Option<u64>,
        /// `lessonId`
        lesson_id: Option<u64>,
        /// `itemId`
        item_id: Option<u64>,
    },
    /// 合集 / 系列列表
    List {
        /// 路径中的 UP 主 mid
        mid: Option<u64>,
        /// 列表形式
        list: ListRef,
    },
    /// 收藏夹
    Favlist {
        /// 收藏夹 `media_id`（`ml{id}` 或 `fid=`）
        media_id: Option<u64>,
        /// 路径中的 UP 主 mid（`space.bilibili.com/{mid}/favlist`）
        owner_mid: Option<u64>,
    },
    /// 个人空间
    Space {
        /// UP 主 mid
        mid: u64,
    },
    /// 每周必看
    Popular {
        /// 期数（`num=`）；不给时由 P2 取最新一期
        weekly_number: Option<u32>,
    },
    /// 稍后再看
    WatchLater,
    /// 历史记录
    History,
    /// 活动页（要请求页面才能知道实际内容）
    Festival,
    /// 短链（要请求一次才能展开）
    ShortLink,
    /// 音频
    Audio {
        /// 指向的对象
        target: AudioRef,
    },
}

impl LinkTarget {
    /// 对应的链接类型。
    pub const fn kind(&self) -> LinkKind {
        match self {
            Self::Video { .. } => LinkKind::Video,
            Self::Bangumi { .. } => LinkKind::Bangumi,
            Self::Cheese { .. } => LinkKind::Cheese,
            Self::Lesson { .. } => LinkKind::Lesson,
            Self::List { .. } => LinkKind::List,
            Self::Favlist { .. } => LinkKind::Favlist,
            Self::Space { .. } => LinkKind::Space,
            Self::Popular { .. } => LinkKind::Popular,
            Self::WatchLater => LinkKind::WatchLater,
            Self::History => LinkKind::History,
            Self::Festival => LinkKind::Festival,
            Self::ShortLink => LinkKind::B23,
            Self::Audio { .. } => LinkKind::Audio,
        }
    }
}

/// 一条识别出来的链接。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RecognizedLink {
    /// 用户输入的原文（去掉首尾空白）
    pub input: String,
    /// 目标信息
    pub target: LinkTarget,
}

impl RecognizedLink {
    /// 链接类型。
    pub const fn kind(&self) -> LinkKind {
        self.target.kind()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_codes_match_parse_fixtures() {
        bili23_testkit::require_fixtures!("golden/parse");
        assert_eq!(LinkKind::ALL.len(), 13);
        let mut seen = std::collections::BTreeSet::new();
        for case in bili23_testkit::load("parse") {
            let ty = case.input_field("type").as_str().unwrap().to_owned();
            assert!(
                LinkKind::from_code(&ty).is_some(),
                "parse 样例 {} 的类型 {ty} 不在 LinkKind 中",
                case.case
            );
            seen.insert(ty);
        }
        let all: std::collections::BTreeSet<String> = LinkKind::ALL
            .iter()
            .map(|k| k.as_str().to_owned())
            .collect();
        assert_eq!(seen, all, "parse 样例应覆盖全部 13 类链接");
    }

    #[test]
    fn target_kind_and_serde() {
        let targets = [
            LinkTarget::Video {
                video: VideoRef::Bvid("BV1GJ411x7h7".into()),
                page: Some(2),
            },
            LinkTarget::Bangumi {
                target: BangumiRef::Media(1),
            },
            LinkTarget::Cheese {
                target: CheeseRef::Season(1),
            },
            LinkTarget::Lesson {
                course_id: Some(1),
                lesson_id: None,
                item_id: None,
            },
            LinkTarget::List {
                mid: Some(1),
                list: ListRef::PlayPage {
                    sid: Some(2),
                    oid: None,
                    bvid: None,
                },
            },
            LinkTarget::Favlist {
                media_id: Some(1),
                owner_mid: None,
            },
            LinkTarget::Space { mid: 1 },
            LinkTarget::Popular {
                weekly_number: None,
            },
            LinkTarget::WatchLater,
            LinkTarget::History,
            LinkTarget::Festival,
            LinkTarget::ShortLink,
            LinkTarget::Audio {
                target: AudioRef::Menu(1),
            },
        ];
        let kinds: Vec<LinkKind> = targets.iter().map(LinkTarget::kind).collect();
        assert_eq!(kinds, LinkKind::ALL);
        for t in targets {
            let link = RecognizedLink {
                input: "x".into(),
                target: t,
            };
            let json = serde_json::to_string(&link).unwrap();
            assert_eq!(serde_json::from_str::<RecognizedLink>(&json).unwrap(), link);
            assert_eq!(link.kind(), link.target.kind());
        }
        let v = serde_json::to_value(LinkTarget::Video {
            video: VideoRef::Aid(170_001),
            page: None,
        })
        .unwrap();
        assert_eq!(v["kind"], "video");
        assert_eq!(v["video"]["type"], "aid");
    }
}
