//! 对外的 ID 类型（ADR-006 §3）。
//!
//! 每种 ID 都是"类型前缀 + 下划线 + 32 位小写十六进制"的字符串，例如 `tsk_0190f5…`，内部是一个
//! 128 位的 [`Uuid`]。domain **只定义类型，不生成 ID**（P1 执行清单 Q6）：
//! `UUIDv7` 的生成在 `bili23-app` 中完成（P2）；`NodeId` 按草案 01 §3.3 由稳定哈希得到，同样由调用方传入。

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

/// 解析 ID 字符串失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdParseError {
    /// 前缀与期望的类型不符
    #[error("ID 前缀应为 `{expected}_`，实际为 `{actual}`")]
    WrongPrefix {
        /// 期望的前缀
        expected: &'static str,
        /// 实际的字符串
        actual: String,
    },
    /// 前缀之后不是 32 位小写十六进制
    #[error("ID `{0}` 的主体不是 32 位小写十六进制")]
    BadBody(String),
}

macro_rules! typed_id {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Uuid);

        impl $name {
            /// 类型前缀（不含下划线）。
            pub const PREFIX: &'static str = $prefix;

            /// 从已有的 UUID 构造。
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// 从 128 位整数构造（例如稳定哈希的结果）。
            pub const fn from_u128(value: u128) -> Self {
                Self(Uuid::from_u128(value))
            }

            /// 内部的 UUID。
            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}_{}", Self::PREFIX, self.0.simple())
            }
        }

        impl FromStr for $name {
            type Err = IdParseError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                parse_body(s, Self::PREFIX).map(Self)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        crate::string_schema!(
            $name,
            stringify!($name),
            "带类型前缀的 ID：`<前缀>_<32 位小写十六进制>`（ADR-006 §3）",
            format!("^{}_[0-9a-f]{{32}}$", $prefix)
        );

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = String::deserialize(deserializer)?;
                s.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}

fn parse_body(s: &str, prefix: &'static str) -> Result<Uuid, IdParseError> {
    let body = s
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .ok_or_else(|| IdParseError::WrongPrefix {
            expected: prefix,
            actual: s.to_owned(),
        })?;
    let well_formed = body.len() == 32
        && body
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !well_formed {
        return Err(IdParseError::BadBody(s.to_owned()));
    }
    Uuid::try_parse(body).map_err(|_| IdParseError::BadBody(s.to_owned()))
}

typed_id!(
    /// 解析会话（一个标签页）。
    SessionId,
    "ses"
);
typed_id!(
    /// 会话中的一条输入（来源）。
    SourceId,
    "src"
);
typed_id!(
    /// 解析树节点；同一会话内稳定（草案 01 §3.3）。
    NodeId,
    "nod"
);
typed_id!(
    /// 下载任务。
    TaskId,
    "tsk"
);
typed_id!(
    /// 长操作（ADR-006 §5）。
    OperationId,
    "opr"
);
typed_id!(
    /// 媒体库条目（草案 03）。
    MediaItemId,
    "med"
);
typed_id!(
    /// 一次登录尝试（ADR-006 §4）。
    LoginId,
    "lgn"
);

typed_id!(
    /// 通知（ADR-006 §4）。
    NoticeId,
    "ntc"
);

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn display_and_parse() {
        let id = TaskId::from_u128(0x0190_f5a0_0000_7000_8000_0000_0000_0001);
        let s = id.to_string();
        assert_eq!(s, "tsk_0190f5a0000070008000000000000001");
        assert_eq!(s.parse::<TaskId>().unwrap(), id);
        assert_eq!(
            id.as_uuid().as_u128(),
            0x0190_f5a0_0000_7000_8000_0000_0000_0001
        );
        assert_eq!(TaskId::from_uuid(*id.as_uuid()), id);
    }

    #[test]
    fn rejects_wrong_prefix_and_body() {
        let s = SessionId::from_u128(1).to_string();
        assert!(matches!(
            s.parse::<TaskId>(),
            Err(IdParseError::WrongPrefix { .. })
        ));
        assert!(matches!(
            "ses".parse::<SessionId>(),
            Err(IdParseError::WrongPrefix { .. })
        ));
        for bad in [
            "ses_123",
            "ses_0190F5A0000070008000000000000001",
            "ses_0190f5a0-0000-7000-8000-000000000001",
            "ses_0190f5a000007000800000000000000g",
        ] {
            assert!(
                matches!(bad.parse::<SessionId>(), Err(IdParseError::BadBody(_))),
                "{bad}"
            );
        }
        let e = "x_1".parse::<NodeId>().unwrap_err();
        assert!(e.to_string().contains("nod_"));
    }

    #[test]
    fn serde_as_string() {
        let id = OperationId::from_u128(42);
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"opr_0000000000000000000000000000002a\"");
        assert_eq!(serde_json::from_str::<OperationId>(&json).unwrap(), id);
        assert!(
            serde_json::from_str::<OperationId>("\"tsk_0000000000000000000000000000002a\"")
                .is_err()
        );
        assert!(serde_json::from_str::<OperationId>("1").is_err());
    }

    #[test]
    fn prefixes_are_distinct() {
        let mut p = [
            SessionId::PREFIX,
            SourceId::PREFIX,
            NodeId::PREFIX,
            TaskId::PREFIX,
            OperationId::PREFIX,
            MediaItemId::PREFIX,
            LoginId::PREFIX,
            NoticeId::PREFIX,
        ];
        p.sort_unstable();
        let before = p.len();
        let mut v = p.to_vec();
        v.dedup();
        assert_eq!(v.len(), before);
    }

    proptest! {
        #[test]
        fn roundtrip(v in any::<u128>()) {
            let id = MediaItemId::from_u128(v);
            prop_assert_eq!(id.to_string().parse::<MediaItemId>().unwrap(), id);
            let l = LoginId::from_u128(v);
            prop_assert_eq!(l.to_string().parse::<LoginId>().unwrap(), l);
        }
    }
}
