//! ID 的生成（ADR-006 §3；P1 清单 Q6：domain 只定义类型，生成在 app 中完成）。
//!
//! - 会话、来源、长操作、登录尝试、任务、通知：UUIDv7（按时间有序）；
//! - 节点：稳定哈希（草案 01 §3.3），同一条目在刷新、翻页、展开后 ID 不变。

use bili23_domain::{LoginId, NodeId, NoticeId, OperationId, SessionId, SourceId, TaskId};
use sha2::Digest as _;
use uuid::Uuid;

/// 新的会话 ID。
pub fn session() -> SessionId {
    SessionId::from_uuid(Uuid::now_v7())
}

/// 新的来源 ID。
pub fn source() -> SourceId {
    SourceId::from_uuid(Uuid::now_v7())
}

/// 新的长操作 ID。
pub fn operation() -> OperationId {
    OperationId::from_uuid(Uuid::now_v7())
}

/// 新的登录尝试 ID。
pub fn login() -> LoginId {
    LoginId::from_uuid(Uuid::now_v7())
}

/// 新的通知 ID。
pub fn notice() -> NoticeId {
    NoticeId::from_uuid(Uuid::now_v7())
}

/// 新的任务 ID。
pub fn task() -> TaskId {
    TaskId::from_uuid(Uuid::now_v7())
}

/// 对若干段文本做稳定哈希（SHA-256 的前 128 位）。段之间用 0 字节分隔，避免拼接歧义。
fn hash(parts: &[&str]) -> u128 {
    let mut h = sha2::Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    let d = h.finalize();
    let mut b = [0u8; 16];
    b.copy_from_slice(&d[..16]);
    u128::from_be_bytes(b)
}

/// 条目节点：`hash(session_id, source_id, 条目键)`。
pub fn item_node(session: SessionId, source: SourceId, item_key: &str) -> NodeId {
    NodeId::from_u128(hash(&[
        "item",
        &session.to_string(),
        &source.to_string(),
        item_key,
    ]))
}

/// 分组节点：`hash(source_id, 分组种类, 标题路径)`。
pub fn group_node(source: SourceId, kind: &str, path: &[String]) -> NodeId {
    let joined = path.join("\u{1f}");
    NodeId::from_u128(hash(&["group", &source.to_string(), kind, &joined]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_typed_and_stable() {
        assert!(session().to_string().starts_with("ses_"));
        assert!(source().to_string().starts_with(SourceId::PREFIX));
        assert!(operation().to_string().starts_with(OperationId::PREFIX));
        assert!(login().to_string().starts_with(LoginId::PREFIX));
        assert_ne!(session(), session());
        let (ses, src) = (session(), source());
        assert_eq!(
            item_node(ses, src, "bili:ugc:1:2"),
            item_node(ses, src, "bili:ugc:1:2")
        );
        assert_ne!(
            item_node(ses, src, "bili:ugc:1:2"),
            item_node(ses, src, "bili:ugc:1:3")
        );
        assert_ne!(item_node(ses, src, "x"), item_node(session(), src, "x"));
        let p = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(
            group_node(src, "section", &p),
            group_node(src, "section", &p)
        );
        assert_ne!(
            group_node(src, "section", &p),
            group_node(src, "collection", &p)
        );
        assert_ne!(
            group_node(src, "s", &["ab".into()]),
            group_node(src, "s", &["a".into(), "b".into()])
        );
    }
}
