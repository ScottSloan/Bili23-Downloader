//! 封面与缩略图（草案 01 §7；R5 D04、P10、P14）。
//!
//! 缩略图用 BFS 图床的服务端缩放后缀（Web 端同样的用法，P2 清单 Q13），本地不解码、不缩放图片。
//! 收藏夹封面先查出真实地址，未设置封面时取收藏夹中第一个视频的封面（2.22 `d98f76a5`，
//! 2.x `download/cover/query_worker.py:190-260`）。

use bili23_domain::CoreError;
use serde_json::Value;

use crate::endpoints;
use crate::net::{ApiClient, ApiRequest, Payload};
use crate::parse::build::{arr, s, schema};

pub use bili23_domain::SizeClass;

/// 档位的短名（用于缓存文件名）。
pub const fn size_short(size: SizeClass) -> &'static str {
    match size {
        SizeClass::Small => "s",
        SizeClass::Medium => "m",
        SizeClass::Large => "l",
        SizeClass::Original => "o",
    }
}

/// BFS 的缩放后缀（宽 × 高，裁剪，webp）；原图没有后缀。
pub const fn size_suffix(size: SizeClass) -> &'static str {
    match size {
        SizeClass::Small => "@160w_100h_1c.webp",
        SizeClass::Medium => "@320w_200h_1c.webp",
        SizeClass::Large => "@640w_400h_1c.webp",
        SizeClass::Original => "",
    }
}

/// 加上缩放后缀的地址。只处理 BFS 图床（`*.hdslb.com/bfs/`）且尚未带后缀的地址；`http://` 改为 `https://`。
pub fn sized_url(url: &str, size: SizeClass) -> String {
    let url = url
        .strip_prefix("//")
        .map_or_else(|| url.to_owned(), |rest| format!("https://{rest}"));
    let url = url
        .strip_prefix("http://")
        .map_or(url.clone(), |rest| format!("https://{rest}"));
    match url::Url::parse(&url) {
        Ok(u) if endpoints::IMAGE.matches_url(&u) && !u.path().contains('@') => {
            format!("{url}{}", size_suffix(size))
        }
        _ => url,
    }
}

/// 下载图片（不带 Cookie）。
///
/// # Errors
///
/// 地址不属于图床（`ARG_INVALID_URL`）、网络错误。
pub async fn fetch(api: &ApiClient, url: &str) -> Result<Vec<u8>, CoreError> {
    let req = ApiRequest::with_url(&endpoints::IMAGE, url)
        .map_err(|e| crate::parse::build::invalid_link(url, &e))?
        .without_cookies();
    match api.send(&req).await?.payload {
        Payload::Bytes(b) => Ok(b),
        _ => Err(schema("D04", "expected bytes")),
    }
}

/// 收藏夹封面的真实地址；确实没有封面时为 `None`。
///
/// # Errors
///
/// 接口出错（`data` 缺失或为 null，多为风控或参数错误）时返回错误，允许稍后重试（与 2.x 一致）。
pub async fn favorite_cover(api: &ApiClient, media_id: u64) -> Result<Option<String>, CoreError> {
    let info = api
        .json(&ApiRequest::new(&endpoints::FAV_FOLDER_INFO).param("media_id", media_id.to_string()))
        .await?;
    let data = info
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P14", "missing data"))?;
    let cover = s(data, "cover");
    if !cover.is_empty() {
        return Ok(Some(cover));
    }
    // 没设封面的收藏夹：取第一页第一条的封面（按收藏时间倒序，与收藏夹页面的默认顺序一致）；
    // 第一条没有封面就算没有，不往后找
    let req = ApiRequest::new(&endpoints::FAV_RESOURCES)
        .param("media_id", media_id.to_string())
        .param("pn", 1)
        .param("ps", 1)
        .param("order", "mtime")
        .param("platform", "web");
    let list = api.json(&req).await?;
    let data = list
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| schema("P10", "missing data"))?;
    Ok(arr(data, "medias")
        .first()
        .map(|m: &Value| s(m, "cover"))
        .filter(|c| !c.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::client::tests::Scripted;
    use crate::net::{CookieStore, ProxyMode, WireResponse};
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn sized_urls() {
        let u = "http://i0.hdslb.com/bfs/archive/a.jpg";
        assert_eq!(
            sized_url(u, SizeClass::Small),
            "https://i0.hdslb.com/bfs/archive/a.jpg@160w_100h_1c.webp"
        );
        assert_eq!(
            sized_url("//i1.hdslb.com/bfs/x.png", SizeClass::Large),
            "https://i1.hdslb.com/bfs/x.png@640w_400h_1c.webp"
        );
        assert_eq!(
            sized_url(
                "https://i0.hdslb.com/bfs/a.jpg@100w.webp",
                SizeClass::Medium
            ),
            "https://i0.hdslb.com/bfs/a.jpg@100w.webp"
        );
        assert_eq!(
            sized_url("https://example.com/a.jpg", SizeClass::Medium),
            "https://example.com/a.jpg"
        );
        assert_eq!(
            sized_url(u, SizeClass::Original),
            "https://i0.hdslb.com/bfs/archive/a.jpg"
        );
        assert_eq!(size_short(SizeClass::Medium), "m");
    }

    fn api(t: Arc<Scripted>) -> ApiClient {
        ApiClient::new(t, Arc::new(CookieStore::new()), ProxyMode::Disabled)
    }

    #[tokio::test]
    async fn favorite_cover_fallbacks() {
        let ok = |v| Ok(WireResponse::ok(Payload::Json(v)));
        let t = Scripted::new(vec![ok(
            json!({"code": 0, "data": {"cover": "https://i0.hdslb.com/bfs/c.jpg"}}),
        )]);
        assert_eq!(
            favorite_cover(&api(t), 1).await.unwrap().as_deref(),
            Some("https://i0.hdslb.com/bfs/c.jpg")
        );
        // 未设置封面：取第一个视频的封面
        let t = Scripted::new(vec![
            ok(json!({"code": 0, "data": {"cover": ""}})),
            ok(
                json!({"code": 0, "data": {"medias": [{"cover": "https://i0.hdslb.com/bfs/first.jpg"}]}}),
            ),
        ]);
        assert_eq!(
            favorite_cover(&api(t.clone()), 7).await.unwrap().as_deref(),
            Some("https://i0.hdslb.com/bfs/first.jpg")
        );
        let q = t.seen.lock().unwrap()[1].query.clone();
        assert!(
            q.contains(&("ps".to_owned(), "1".to_owned()))
                && q.contains(&("order".to_owned(), "mtime".to_owned()))
        );
        // 空收藏夹：也会查询，结果为没有封面
        let t = Scripted::new(vec![
            ok(json!({"code": 0, "data": {"cover": ""}})),
            ok(json!({"code": 0, "data": {"medias": null}})),
        ]);
        assert_eq!(favorite_cover(&api(t.clone()), 7).await.unwrap(), None);
        assert_eq!(t.count(), 2);
        // 接口出错：报错，允许重试
        let t = Scripted::new(vec![ok(json!({"code": 0, "data": null}))]);
        assert!(favorite_cover(&api(t), 7).await.is_err());
        let t = Scripted::new(vec![Ok(WireResponse::ok(Payload::Bytes(vec![1, 2])))]);
        assert_eq!(
            fetch(&api(t), "https://i0.hdslb.com/bfs/a.jpg")
                .await
                .unwrap(),
            [1, 2]
        );
        let t = Scripted::new(vec![]);
        assert!(fetch(&api(t), "https://example.com/a.jpg").await.is_err());
    }
}
