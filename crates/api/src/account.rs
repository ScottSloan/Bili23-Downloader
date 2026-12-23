//! 登录账号自己的收藏夹与订阅（P11、P12；2.x `parse/parser/favorite.py`）。
//!
//! 只查询本人的 uid（ADR-000 R6：不批量采集他人的非公开数据）。每一项给出可以直接解析的链接：
//! 收藏夹为 `space.bilibili.com/{mid}/favlist?fid={id}`，合集为 `space.bilibili.com/{mid}/lists/{id}?type=season`。

use bili23_domain::{CoreError, FolderEntry, FolderKind};
use serde_json::Value;

use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};
use crate::parse::build::{arr, s, schema, u};

/// 订阅列表一次取的条数（2.x `favorite.py:55` 的 `ps=50`）。
const COLLECTED_PAGE_SIZE: i64 = 50;

/// `data.list[].type`：合集（其余按收藏夹处理）。
const TYPE_SEASON: u64 = 21;

/// 本人创建的收藏夹（P11）。
///
/// # Errors
///
/// 未登录（`AUTH_REQUIRED`）、接口错误、结构不符。
pub async fn created_folders(api: &ApiClient, uid: u64) -> Result<Vec<FolderEntry>, CoreError> {
    let req = ApiRequest::new(&endpoints::FAV_CREATED)
        .param("up_mid", uid.to_string())
        .param("web_location", "333.1387");
    let v = api.json(&req).await?;
    let data = v.get("data").ok_or_else(|| schema("P11", "missing data"))?;
    Ok(build_created(data, uid))
}

/// 本人订阅的收藏夹与合集（P12，取第一页）。
///
/// # Errors
///
/// 未登录（`AUTH_REQUIRED`）、接口错误、结构不符。
pub async fn collected(api: &ApiClient, uid: u64) -> Result<Vec<FolderEntry>, CoreError> {
    let req = ApiRequest::new(&endpoints::FAV_COLLECTED)
        .param("pn", 1)
        .param("ps", COLLECTED_PAGE_SIZE)
        .param("up_mid", uid.to_string())
        .param("platform", "web")
        .param("web_location", "333.1387");
    let v = api.json(&req).await?;
    let data = v.get("data").ok_or_else(|| schema("P12", "missing data"))?;
    Ok(build_collected(data))
}

fn non_empty(v: String) -> Option<String> {
    Some(v).filter(|x| !x.is_empty())
}

fn favlist_url(mid: u64, id: u64) -> String {
    format!("{}{mid}/favlist?fid={id}", endpoints::SPACE_PAGE)
}

/// 由 P11 的 `data` 得到列表（没有收藏夹时 `data` 为 `null`）。
pub fn build_created(data: &Value, uid: u64) -> Vec<FolderEntry> {
    arr(data, "list")
        .iter()
        .map(|f| FolderEntry {
            kind: FolderKind::Favorites,
            id: u(f, "id"),
            title: s(f, "title"),
            media_count: u(f, "media_count"),
            cover: non_empty(s(f, "cover")),
            owner: None,
            url: favlist_url(uid, u(f, "id")),
        })
        .collect()
}

/// 由 P12 的 `data` 得到列表（没有订阅时 `list` 为 `null`）。已失效的合集（接口给出的创建者 mid 为 0，
/// 标题是"该合集已失效"）没有可以解析的链接，略去。
pub fn build_collected(data: &Value) -> Vec<FolderEntry> {
    arr(data, "list")
        .iter()
        .filter_map(|f| {
            let id = u(f, "id");
            let upper = f.get("upper").unwrap_or(&Value::Null);
            let mid = match u(upper, "mid") {
                0 => u(f, "mid"),
                m => m,
            };
            if mid == 0 {
                return None;
            }
            let season = u(f, "type") == TYPE_SEASON;
            Some(FolderEntry {
                kind: if season {
                    FolderKind::Season
                } else {
                    FolderKind::CollectedFavorites
                },
                id,
                title: s(f, "title"),
                media_count: u(f, "media_count"),
                cover: non_empty(s(f, "cover")),
                owner: non_empty(s(upper, "name")),
                url: if season {
                    format!("{}{mid}/lists/{id}?type=season", endpoints::SPACE_PAGE)
                } else {
                    favlist_url(mid, id)
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url::recognize;
    use bili23_domain::LinkTarget;
    use serde_json::json;

    #[test]
    fn created_and_collected() {
        let created = build_created(
            &json!({"count": 1, "list": [{"id": 7, "title": "默认收藏夹", "media_count": 3}]}),
            42,
        );
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].kind, FolderKind::Favorites);
        assert_eq!(
            created[0].url,
            "https://space.bilibili.com/42/favlist?fid=7"
        );
        assert!(build_created(&Value::Null, 42).is_empty());

        let collected = build_collected(&json!({"list": [
            {"id": 5, "type": 21, "title": "合集", "media_count": 9, "cover": "c", "mid": 1, "upper": {"mid": 8, "name": "UP"}},
            {"id": 6, "type": 11, "title": "别人的收藏夹", "media_count": 2, "cover": "", "upper": {"mid": 9, "name": "U2"}},
            {"id": 3, "type": 21, "title": "该合集已失效", "media_count": 0, "mid": 0, "upper": {"mid": 0, "name": ""}},
        ]}));
        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].kind, FolderKind::Season);
        assert_eq!(
            collected[0].url,
            "https://space.bilibili.com/8/lists/5?type=season"
        );
        assert_eq!(collected[0].owner.as_deref(), Some("UP"));
        assert_eq!(collected[1].kind, FolderKind::CollectedFavorites);
        assert_eq!(collected[1].cover, None);
        assert!(build_collected(&json!({"list": null})).is_empty());

        // 给出的链接都能被解析入口识别
        let targets: Vec<LinkTarget> = created
            .iter()
            .chain(&collected)
            .map(|f| recognize(&f.url).unwrap().target)
            .collect();
        assert!(matches!(
            targets[0],
            LinkTarget::Favlist {
                media_id: Some(7),
                owner_mid: Some(42)
            }
        ));
        assert!(matches!(targets[1], LinkTarget::List { mid: Some(8), .. }));
        assert!(matches!(
            targets[2],
            LinkTarget::Favlist {
                media_id: Some(6),
                ..
            }
        ));
    }
}
