//! SourceKey：条目的业务身份（草案 01 §3.3、草案 03、R1 C1）。
//!
//! 与 2.x 的 `hash_id`（对 JSON 做 md5）不同，`SourceKey` 是显式、有类型、可读的字符串，
//! 解析树、任务、媒体库共用同一套定义。规范字符串一经发布就不能改变（媒体库会持久化它）。

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::content::ContentKind;

/// 条目的业务身份。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceKey {
    /// 投稿的一P：`bili:ugc:{aid}:{cid}`。互动视频节点同样用这个键（按 cid 去重）。
    UgcPart {
        /// 稿件 aid
        aid: u64,
        /// 分P cid
        cid: u64,
    },
    /// 尚未展开的投稿（稿件级）：`bili:ugc:{aid}`。
    UgcArchive {
        /// 稿件 aid
        aid: u64,
    },
    /// 尚未展开、只有 BV 号且无法在本地换算成 aid 的投稿：`bili:ugc:bv:{bvid}`（P2 清单第 3 节；
    /// 正常的 BV 号一律换算成 aid 后用 [`SourceKey::UgcArchive`]，这一形式只为不合法的 BV 号兜底）。
    UgcBvid {
        /// BV 号（字母和数字）
        bvid: String,
    },
    /// 番剧的一集：`bili:pgc:ep:{ep_id}`。
    PgcEpisode {
        /// 剧集 `ep_id`
        ep_id: u64,
    },
    /// 课堂的一节：`bili:cheese:ep:{ep_id}`。
    CheeseEpisode {
        /// 课时 `ep_id`
        ep_id: u64,
    },
    /// 会员购课程的一个小节：`bili:lesson:{course_id}:{section_id}`（R1 C1：`course_id`、`item_id`
    /// 都是课程级 ID，必须带上 `section_id`；是否加入 `lesson_id` 在 P2 确认）。
    LessonSection {
        /// 课程 ID
        course_id: u64,
        /// 小节 ID
        section_id: u64,
    },
    /// 音频：`bili:audio:{sid}`。
    Audio {
        /// 音频 sid
        sid: u64,
    },
}

/// 解析 [`SourceKey`] 失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("无法识别的 SourceKey：`{0}`")]
pub struct SourceKeyParseError(pub String);

impl SourceKey {
    /// 对应的内容类型。
    pub const fn content_kind(&self) -> ContentKind {
        match self {
            Self::UgcPart { .. } | Self::UgcArchive { .. } | Self::UgcBvid { .. } => {
                ContentKind::Ugc
            }
            Self::PgcEpisode { .. } => ContentKind::Pgc,
            Self::CheeseEpisode { .. } => ContentKind::Cheese,
            Self::LessonSection { .. } => ContentKind::Lesson,
            Self::Audio { .. } => ContentKind::Audio,
        }
    }

    /// 是否是已展开、可以直接下载的条目键（稿件级的 `UgcArchive` 不是）。
    pub const fn is_item(&self) -> bool {
        !matches!(self, Self::UgcArchive { .. } | Self::UgcBvid { .. })
    }
}

impl fmt::Display for SourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UgcPart { aid, cid } => write!(f, "bili:ugc:{aid}:{cid}"),
            Self::UgcArchive { aid } => write!(f, "bili:ugc:{aid}"),
            Self::UgcBvid { bvid } => write!(f, "bili:ugc:bv:{bvid}"),
            Self::PgcEpisode { ep_id } => write!(f, "bili:pgc:ep:{ep_id}"),
            Self::CheeseEpisode { ep_id } => write!(f, "bili:cheese:ep:{ep_id}"),
            Self::LessonSection {
                course_id,
                section_id,
            } => write!(f, "bili:lesson:{course_id}:{section_id}"),
            Self::Audio { sid } => write!(f, "bili:audio:{sid}"),
        }
    }
}

/// 只接受规范形式的十进制数：没有符号、没有前导零（`0` 本身除外）。
fn number(s: &str) -> Option<u64> {
    let canonical =
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'));
    if canonical { s.parse().ok() } else { None }
}

impl FromStr for SourceKey {
    type Err = SourceKeyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || SourceKeyParseError(s.to_owned());
        let rest = s.strip_prefix("bili:").ok_or_else(err)?;
        let parts: Vec<&str> = rest.split(':').collect();
        let key = match parts.as_slice() {
            ["ugc", "bv", bvid]
                if !bvid.is_empty() && bvid.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                Self::UgcBvid {
                    bvid: (*bvid).to_owned(),
                }
            }
            ["ugc", aid] => Self::UgcArchive {
                aid: number(aid).ok_or_else(err)?,
            },
            ["ugc", aid, cid] => Self::UgcPart {
                aid: number(aid).ok_or_else(err)?,
                cid: number(cid).ok_or_else(err)?,
            },
            ["pgc", "ep", ep] => Self::PgcEpisode {
                ep_id: number(ep).ok_or_else(err)?,
            },
            ["cheese", "ep", ep] => Self::CheeseEpisode {
                ep_id: number(ep).ok_or_else(err)?,
            },
            ["lesson", course, section] => Self::LessonSection {
                course_id: number(course).ok_or_else(err)?,
                section_id: number(section).ok_or_else(err)?,
            },
            ["audio", sid] => Self::Audio {
                sid: number(sid).ok_or_else(err)?,
            },
            _ => return Err(err()),
        };
        Ok(key)
    }
}

impl Serialize for SourceKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

crate::string_schema!(
    SourceKey,
    "SourceKey",
    "来源键，例如 `bili:ugc:170001:279786`、`bili:pgc:ep:12345`（草案 01 §3.3）",
    "^bili:"
);

impl<'de> Deserialize<'de> for SourceKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn canonical_strings() {
        let cases = [
            (
                SourceKey::UgcPart {
                    aid: 170_001,
                    cid: 279_786,
                },
                "bili:ugc:170001:279786",
                ContentKind::Ugc,
            ),
            (
                SourceKey::UgcArchive { aid: 170_001 },
                "bili:ugc:170001",
                ContentKind::Ugc,
            ),
            (
                SourceKey::PgcEpisode { ep_id: 289_986 },
                "bili:pgc:ep:289986",
                ContentKind::Pgc,
            ),
            (
                SourceKey::CheeseEpisode { ep_id: 1 },
                "bili:cheese:ep:1",
                ContentKind::Cheese,
            ),
            (
                SourceKey::LessonSection {
                    course_id: 1_000_625_147,
                    section_id: 9,
                },
                "bili:lesson:1000625147:9",
                ContentKind::Lesson,
            ),
            (
                SourceKey::Audio { sid: 265_804 },
                "bili:audio:265804",
                ContentKind::Audio,
            ),
        ];
        for (key, text, kind) in cases {
            assert_eq!(key.to_string(), text);
            assert_eq!(text.parse::<SourceKey>().unwrap(), key);
            assert_eq!(key.content_kind(), kind);
            let json = serde_json::to_string(&key).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<SourceKey>(&json).unwrap(), key);
        }
        assert!(!SourceKey::UgcArchive { aid: 1 }.is_item());
        let bv = SourceKey::UgcBvid {
            bvid: "BV1x".into(),
        };
        assert_eq!(bv.to_string(), "bili:ugc:bv:BV1x");
        assert_eq!("bili:ugc:bv:BV1x".parse::<SourceKey>().unwrap(), bv);
        assert!(!bv.is_item());
        assert_eq!(bv.content_kind(), ContentKind::Ugc);
        assert!("bili:ugc:bv:".parse::<SourceKey>().is_err());
        assert!("bili:ugc:bv:a-b".parse::<SourceKey>().is_err());
        assert!(SourceKey::Audio { sid: 1 }.is_item());
    }

    #[test]
    fn rejects_non_canonical() {
        for bad in [
            "",
            "ugc:1:2",
            "bili:ugc:",
            "bili:ugc:01:2",
            "bili:ugc:+1",
            "bili:ugc:1:2:3",
            "bili:pgc:1",
            "bili:pgc:ss:1",
            "bili:cheese:ep:x",
            "bili:lesson:1",
            "bili:audio:-1",
            "bili:audio:18446744073709551616",
            "bili:tv:1",
            "BILI:ugc:1",
        ] {
            assert!(bad.parse::<SourceKey>().is_err(), "{bad}");
        }
        assert_eq!(
            "bili:ugc:0".parse::<SourceKey>().unwrap(),
            SourceKey::UgcArchive { aid: 0 }
        );
        assert!(serde_json::from_str::<SourceKey>("\"bili:x\"").is_err());
        let e = "nope".parse::<SourceKey>().unwrap_err();
        assert!(e.to_string().contains("nope"));
    }

    fn any_key() -> impl Strategy<Value = SourceKey> {
        prop_oneof![
            (any::<u64>(), any::<u64>()).prop_map(|(aid, cid)| SourceKey::UgcPart { aid, cid }),
            any::<u64>().prop_map(|aid| SourceKey::UgcArchive { aid }),
            any::<u64>().prop_map(|ep_id| SourceKey::PgcEpisode { ep_id }),
            any::<u64>().prop_map(|ep_id| SourceKey::CheeseEpisode { ep_id }),
            (any::<u64>(), any::<u64>()).prop_map(|(course_id, section_id)| {
                SourceKey::LessonSection {
                    course_id,
                    section_id,
                }
            }),
            any::<u64>().prop_map(|sid| SourceKey::Audio { sid }),
            "[A-Za-z0-9]{1,16}".prop_map(|bvid| SourceKey::UgcBvid { bvid }),
        ]
    }

    proptest! {
        #[test]
        fn roundtrip(key in any_key()) {
            prop_assert_eq!(key.to_string().parse::<SourceKey>().unwrap(), key.clone());
        }
    }
}
