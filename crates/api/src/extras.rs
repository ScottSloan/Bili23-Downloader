//! 附加内容的获取（P3 清单第 8 项、Q10；ledger 第 6、11、14 行；2.x `parse/additional/*.py`）。
//!
//! 一个条目的附加内容按计划逐项获取：简介（合集条目按当前 bvid 重查，#498）、标签（D05）、弹幕分段（D01）、
//! 播放器信息（D02，字幕列表与章节共用一次请求）、字幕正文（D03）、封面（D04）。
//!
//! **只降级**（#488、`61d244d5`）：任何一项失败都只记一条警告（`CoreError`，`context.extra` 为项目名），
//! 其他项照常获取，主产物不受影响；风控错误由 [`ApiClient`] 按 ADR-003 处理（`RISK_*` 不重试）。
//! 例外：`INTERNAL`（代码自身的问题、请求构造失败）不吞掉，直接返回 `Err`；panic 也不捕获。
//!
//! 这里只取数据，不写文件：弹幕分段的解码、各格式的转换在 `bili23-media` 中，由流水线组合（api 不依赖 media，D5）。
//! 同类警告的提示节流见 [`WarningThrottle`]（2.x `worker.py` 的 60 秒节流）。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, ParsedItem, SubtitleOption, TagDetail, TagKind, Tags,
};
use serde_json::Value;

use crate::endpoints;
use crate::net::{ApiClient, ApiRequest, Payload};
use crate::parse::build::{arr, s, u};
use crate::risk::fingerprint::DM_PLAYER;

/// 弹幕每一包覆盖的时长（秒，2.x `danmaku.py:98`）。
pub const DANMAKU_SEGMENT_SECS: u64 = 360;

/// 取附加内容的对象。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtrasTarget {
    /// 内容类型
    pub content: ContentKind,
    /// aid
    pub aid: u64,
    /// bvid
    pub bvid: String,
    /// cid
    pub cid: u64,
    /// 时长（秒）
    pub duration: u64,
    /// 封面地址
    pub cover: String,
    /// 属于合集（合集条目的快照简介是入口稿件的，必须按当前 bvid 重查，#498）
    pub in_collection: bool,
    /// 快照中已经有简介
    pub has_description: bool,
}

impl ExtrasTarget {
    /// 由条目与它引用的元数据快照构造。
    pub fn from_item(item: &ParsedItem, meta: &Value) -> Self {
        Self {
            content: item.content,
            aid: item.aid,
            bvid: item.bvid.clone(),
            cid: item.cid,
            duration: item.duration,
            cover: item.cover.clone(),
            in_collection: item.in_collection,
            has_description: meta
                .get("description")
                .and_then(Value::as_str)
                .is_some_and(|d| !d.is_empty()),
        }
    }
}

/// 要获取哪些附加内容。
#[allow(clippy::struct_excessive_bools)] // 每一项附加内容一个独立开关
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtrasPlan {
    /// 弹幕
    pub danmaku: bool,
    /// 字幕
    pub subtitles: bool,
    /// 只要这些语言（`lan`，不区分大小写）；`None` 表示全部
    pub subtitle_languages: Option<Vec<String>>,
    /// 章节
    pub chapters: bool,
    /// 封面，值为扩展名（例如 `jpg`）；`None` 表示不要
    pub cover: Option<String>,
    /// 元数据（简介与标签）
    pub metadata: bool,
}

/// 一条字幕轨。
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleData {
    /// 语言（`lan`，例如 `zh-CN`、`ai-zh`）
    pub lan: String,
    /// 可读名称（`lan_doc`），缺失时与 `lan` 相同
    pub lan_doc: String,
    /// AI 生成的字幕（`lan` 以 `ai-` 开头）
    pub ai: bool,
    /// 字幕 JSON（`body` 等，交给 `bili23-media::subtitle` 转换）
    pub data: Value,
}

/// 获取结果。没有计划的项为 `None` / 空。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Extras {
    /// 弹幕分段（protobuf 原始字节，由 `bili23-media::danmaku::decode_segments` 解码）
    pub danmaku_segments: Option<Vec<Vec<u8>>>,
    /// 字幕
    pub subtitles: Vec<SubtitleData>,
    /// 有字幕因为不在 [`ExtrasPlan::subtitle_languages`] 中而没有取
    pub subtitles_filtered: bool,
    /// 章节（`view_points`；没有章节时为空数组）
    pub view_points: Option<Vec<Value>>,
    /// 封面字节
    pub cover: Option<Vec<u8>>,
    /// 标签（只有投稿有）
    pub tags: Option<Tags>,
    /// 按当前 bvid 重查到的简介：`Some("")` 表示合集条目查不到，宁缺也不用别的稿件的简介（#498）
    pub description: Option<String>,
    /// 降级的项目（每项一条）
    pub warnings: Vec<CoreError>,
}

/// 记一条警告；`INTERNAL` 不吞掉。
fn degrade(warnings: &mut Vec<CoreError>, extra: &str, e: CoreError) -> Result<(), CoreError> {
    if e.code == ErrorCode::Internal {
        return Err(e.with("extra", extra));
    }
    warnings.push(e.with("extra", extra));
    Ok(())
}

fn schema(endpoint: &str, why: &str) -> CoreError {
    CoreError::new(ErrorCode::ParseSchemaChanged, why.to_owned()).with("endpoint", endpoint)
}

async fn description(api: &ApiClient, bvid: &str) -> Result<String, CoreError> {
    let v = api
        .json(&ApiRequest::new(&endpoints::VIEW).param("bvid", bvid))
        .await?;
    let data = v.get("data").unwrap_or(&Value::Null);
    match (data.get("bvid").and_then(Value::as_str), data.get("desc")) {
        (Some(b), Some(Value::String(d))) if b == bvid => Ok(d.clone()),
        _ => Err(schema("P01", "invalid video description response")),
    }
}

/// 稿件的标签（D05）。
///
/// # Errors
///
/// 网络、风控与接口错误。
pub async fn tags(api: &ApiClient, bvid: &str) -> Result<Tags, CoreError> {
    let v = api
        .json(&ApiRequest::new(&endpoints::VIDEO_TAGS).param("bvid", bvid))
        .await?;
    let list = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| schema("D05", "invalid video tag response"))?;
    Ok(Tags::from_details(
        list.iter()
            .filter(|t| t.is_object())
            .map(|t| {
                let raw = t.get("tag_type").and_then(Value::as_str).map(str::to_owned);
                TagDetail {
                    id: u(t, "tag_id"),
                    name: s(t, "tag_name"),
                    kind: TagKind::from_raw(raw.as_deref()),
                    raw_type: raw.filter(|r| !r.is_empty()),
                }
            })
            .collect(),
    ))
}

/// 弹幕分段的请求（2.x `danmaku.py:107-115`）。
pub fn danmaku_request(cid: u64, index: u64) -> ApiRequest {
    ApiRequest::new(&endpoints::DANMAKU_SEG)
        .param("type", 1)
        .param("oid", cid.to_string())
        .param("segment_index", index.to_string())
}

async fn danmaku(api: &ApiClient, cid: u64, duration: u64) -> Result<Vec<Vec<u8>>, CoreError> {
    let mut out = Vec::new();
    for index in 1..=duration.div_ceil(DANMAKU_SEGMENT_SECS) {
        match api.send(&danmaku_request(cid, index)).await?.payload {
            Payload::Bytes(b) => out.push(b),
            _ => return Err(schema("D01", "expected protobuf bytes")),
        }
    }
    Ok(out)
}

/// 播放器信息的请求（2.x `player.py:12-26`）：没有 bvid 的条目（课程等）用 aid。
pub fn player_request(target: &ExtrasTarget) -> ApiRequest {
    let req = DM_PLAYER
        .apply(ApiRequest::new(&endpoints::PLAYER_V2).param("cid", target.cid.to_string()));
    if target.bvid.is_empty() {
        req.param("aid", target.aid.to_string())
    } else {
        req.param("bvid", target.bvid.as_str())
    }
}

/// 播放器信息（`data`）中的字幕轨，附带接口的原始条目。
fn subtitle_tracks(data: &Value) -> Vec<(SubtitleOption, &Value)> {
    data.get("subtitle")
        .map(|x| arr(x, "subtitles"))
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            let language = s(entry, "lan");
            let name = s(entry, "lan_doc");
            let track = SubtitleOption {
                ai: language.to_ascii_lowercase().starts_with("ai-"),
                name: if name.is_empty() {
                    language.clone()
                } else {
                    name
                },
                language,
            };
            (track, entry)
        })
        .collect()
}

/// 条目有哪些字幕（只查列表，不下载）。没有 `cid` 的条目（音频）没有字幕。
///
/// # Errors
///
/// 网络、风控与接口错误。
pub async fn subtitle_options(
    api: &ApiClient,
    target: &ExtrasTarget,
) -> Result<Vec<SubtitleOption>, CoreError> {
    if target.cid == 0 {
        return Ok(Vec::new());
    }
    let v = api.json(&player_request(target)).await?;
    let data = v.get("data").unwrap_or(&Value::Null);
    Ok(subtitle_tracks(data).into_iter().map(|(t, _)| t).collect())
}

async fn subtitle(api: &ApiClient, url: &str) -> Result<Value, CoreError> {
    let full = if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_owned()
    };
    let req = ApiRequest::with_url(&endpoints::SUBTITLE_FILE, &full)
        .map_err(|e| schema("D03", &e))?
        .no_code_check()
        .without_cookies();
    api.json(&req).await
}

/// 按指定格式取一次封面（图片服务器的 `@.<ext>` 转换）。另存与嵌入要不同格式时，由调用方再取一次。
///
/// # Errors
///
/// 网络错误；地址不是图片服务器的地址或返回为空（`PARSE_SCHEMA_CHANGED`）。
pub async fn fetch_cover(api: &ApiClient, url: &str, ext: &str) -> Result<Vec<u8>, CoreError> {
    cover(api, url, ext).await
}

async fn cover(api: &ApiClient, url: &str, ext: &str) -> Result<Vec<u8>, CoreError> {
    let base = if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.replacen("http://", "https://", 1)
    };
    let req = ApiRequest::with_url(&endpoints::IMAGE, &format!("{base}@.{ext}"))
        .map_err(|e| schema("D04", &e))?
        .without_cookies();
    match api.send(&req).await?.payload {
        Payload::Bytes(b) if !b.is_empty() => Ok(b),
        _ => Err(schema("D04", "empty image")),
    }
}

/// 按计划获取附加内容。各项依次获取（与 2.x 相同的顺序：元数据、弹幕、播放器信息、字幕、封面），失败的项只降级。
///
/// # Errors
///
/// 只有 `INTERNAL`（代码自身的问题）才返回 `Err`；其余失败都在 [`Extras::warnings`] 中。
pub async fn fetch(
    api: &ApiClient,
    target: &ExtrasTarget,
    plan: &ExtrasPlan,
) -> Result<Extras, CoreError> {
    let mut out = Extras::default();
    let ugc = target.content == ContentKind::Ugc && !target.bvid.is_empty();

    if plan.metadata && ugc {
        if target.in_collection || !target.has_description {
            match description(api, &target.bvid).await {
                Ok(d) => out.description = Some(d),
                Err(e) => {
                    // 合集条目查不到就留空：快照里是入口稿件的简介，不能写进去（#498）
                    if target.in_collection {
                        out.description = Some(String::new());
                    }
                    degrade(&mut out.warnings, "description", e)?;
                }
            }
        }
        match tags(api, &target.bvid).await {
            Ok(t) => out.tags = Some(t),
            Err(e) => {
                out.tags = Some(Tags::unavailable());
                degrade(&mut out.warnings, "tags", e)?;
            }
        }
    }

    if plan.danmaku && target.cid != 0 && target.duration > 0 {
        match danmaku(api, target.cid, target.duration).await {
            Ok(segs) => out.danmaku_segments = Some(segs),
            Err(e) => degrade(&mut out.warnings, "danmaku", e)?,
        }
    }

    if (plan.subtitles || plan.chapters) && target.cid != 0 {
        match api.json(&player_request(target)).await {
            Ok(v) => {
                let data = v.get("data").unwrap_or(&Value::Null);
                if plan.chapters {
                    out.view_points = Some(arr(data, "view_points").to_vec());
                }
                if plan.subtitles {
                    for (track, entry) in subtitle_tracks(data) {
                        if plan.subtitle_languages.as_ref().is_some_and(|only| {
                            !only.iter().any(|l| l.eq_ignore_ascii_case(&track.language))
                        }) {
                            out.subtitles_filtered = true;
                            continue;
                        }
                        match subtitle(api, &s(entry, "subtitle_url")).await {
                            Ok(data) => {
                                out.subtitles.push(SubtitleData {
                                    ai: track.ai,
                                    lan_doc: track.name,
                                    lan: track.language,
                                    data,
                                });
                            }
                            Err(e) => degrade(
                                &mut out.warnings,
                                "subtitle",
                                e.with("lan", track.language),
                            )?,
                        }
                    }
                }
            }
            // 字幕与章节都跳过（2.x `worker.py:get_player_data`，#488）
            Err(e) => degrade(&mut out.warnings, "player_info", e)?,
        }
    }

    if let Some(ext) = plan.cover.as_deref()
        && !target.cover.is_empty()
    {
        match cover(api, &target.cover, ext).await {
            Ok(b) => out.cover = Some(b),
            Err(e) => degrade(&mut out.warnings, "cover", e)?,
        }
    }
    Ok(out)
}

/// 同类警告的提示节流：同一个键在 `interval` 内只提示一次（2.x `worker.py` 对播放器信息的提示是 60 秒）。
/// 节流只影响提示，警告本身照常记录在任务上。
#[derive(Debug)]
pub struct WarningThrottle {
    interval: Duration,
    last: Mutex<HashMap<String, Instant>>,
}

impl Default for WarningThrottle {
    fn default() -> Self {
        Self::new(Duration::from_secs(60))
    }
}

impl WarningThrottle {
    /// 新建。
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: Mutex::new(HashMap::new()),
        }
    }

    /// 节流键：附加内容的项目名加错误码，例如 `player_info:RISK_412`。
    pub fn key(warning: &CoreError) -> String {
        let extra = warning
            .context
            .get("extra")
            .and_then(Value::as_str)
            .unwrap_or("extra");
        format!("{extra}:{}", warning.code)
    }

    /// `now` 时刻是否应当提示这个键（应当提示时记下时间）。
    pub fn allow(&self, key: &str, now: Instant) -> bool {
        let mut last = self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match last.get(key) {
            Some(t) if now.saturating_duration_since(*t) < self.interval => false,
            _ => {
                last.insert(key.to_owned(), now);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::net::client::tests::{FakeHooks, Scripted};
    use crate::net::error::{TransportError, TransportErrorKind};
    use crate::net::{CookieStore, ProxyMode, WireResponse};

    #[allow(clippy::unnecessary_wraps)] // 脚本化传输层的回复类型
    fn ok(v: Value) -> Result<WireResponse, TransportError> {
        Ok(WireResponse::ok(Payload::Json(v)))
    }

    #[allow(clippy::unnecessary_wraps)] // 脚本化传输层的回复类型
    fn bytes(b: &[u8]) -> Result<WireResponse, TransportError> {
        Ok(WireResponse::ok(Payload::Bytes(b.to_vec())))
    }

    #[allow(clippy::unnecessary_wraps)] // 脚本化传输层的回复类型
    fn status(code: u16) -> Result<WireResponse, TransportError> {
        Ok(WireResponse {
            status: code,
            headers: vec![],
            payload: Payload::Text("blocked".into()),
        })
    }

    fn client(replies: Vec<Result<WireResponse, TransportError>>) -> (ApiClient, Arc<Scripted>) {
        let t = Scripted::new(replies);
        let api = ApiClient::new(t.clone(), Arc::new(CookieStore::new()), ProxyMode::Disabled);
        api.set_hooks(Arc::new(FakeHooks::default()));
        (api, t)
    }

    fn target() -> ExtrasTarget {
        ExtrasTarget {
            content: ContentKind::Ugc,
            aid: 1,
            bvid: "BV1xx411c7mD".into(),
            cid: 2,
            duration: 400,
            cover: "http://i0.hdslb.com/bfs/archive/a.jpg".into(),
            in_collection: true,
            has_description: true,
        }
    }

    fn full() -> ExtrasPlan {
        ExtrasPlan {
            danmaku: true,
            subtitles: true,
            subtitle_languages: None,
            chapters: true,
            cover: Some("jpg".into()),
            metadata: true,
        }
    }

    #[tokio::test]
    async fn everything_ok() {
        let (api, t) = client(vec![
            ok(json!({"code": 0, "data": {"bvid": "BV1xx411c7mD", "desc": "当前稿件"}})),
            ok(json!({"code": 0, "data": [
                {"tag_id": 3, "tag_name": "音乐", "tag_type": "old_channel"},
                {"tag_id": 4, "tag_name": "话题", "tag_type": "topic"},
                {"tag_name": "音乐"}, "坏数据"
            ]})),
            bytes(b"seg1"),
            bytes(b"seg2"),
            ok(
                json!({"code": 0, "data": {"view_points": [{"from": 0, "to": 5, "content": "开头"}],
                "subtitle": {"subtitles": [
                    {"lan": "zh-CN", "lan_doc": "中文", "subtitle_url": "//aisubtitle.hdslb.com/bfs/subtitle/a.json"},
                    {"lan": "ai-en", "subtitle_url": "//aisubtitle.hdslb.com/bfs/ai_subtitle/b"},
                    {"lan": "ja", "lan_doc": "日本語", "subtitle_url": "//aisubtitle.hdslb.com/bfs/subtitle/c.json"}
                ]}}}),
            ),
            ok(json!({"body": [{"from": 0, "to": 1, "content": "你好"}]})),
            ok(json!({"body": []})),
            bytes(b"jpeg"),
        ]);
        let plan = ExtrasPlan {
            subtitle_languages: Some(vec!["zh-cn".into(), "ai-en".into()]),
            ..full()
        };
        let x = fetch(&api, &target(), &plan).await.unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        assert_eq!(x.description.as_deref(), Some("当前稿件"));
        let tags = x.tags.unwrap();
        assert_eq!(tags.names(), ["音乐", "话题"]);
        assert_eq!(tags.details[0].kind, TagKind::Channel);
        assert_eq!(
            x.danmaku_segments.unwrap(),
            [b"seg1".to_vec(), b"seg2".to_vec()]
        );
        assert_eq!(x.view_points.unwrap().len(), 1);
        assert_eq!(x.subtitles.len(), 2);
        assert_eq!(
            (
                x.subtitles[1].lan.as_str(),
                x.subtitles[1].lan_doc.as_str(),
                x.subtitles[1].ai
            ),
            ("ai-en", "ai-en", true)
        );
        assert_eq!(x.cover.unwrap(), b"jpeg");
        let seen = t.seen.lock().unwrap();
        assert_eq!(seen.len(), 8);
        let q = |i: usize, k: &str| {
            seen[i]
                .query
                .iter()
                .find(|(a, _)| a == k)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(q(2, "oid").as_deref(), Some("2"));
        assert_eq!(q(3, "segment_index").as_deref(), Some("2"));
        assert_eq!(q(4, "bvid").as_deref(), Some("BV1xx411c7mD"));
        assert!(q(4, "dm_img_inter").is_some());
        assert_eq!(
            seen[5].url,
            "https://aisubtitle.hdslb.com/bfs/subtitle/a.json"
        );
        assert!(seen[5].header("cookie").is_none());
        assert_eq!(seen[7].url, "https://i0.hdslb.com/bfs/archive/a.jpg@.jpg");
    }

    /// #488 / #498 / `61d244d5`：每一项失败都只降级，其余照常；合集条目的简介查不到时留空。
    #[tokio::test(start_paused = true)]
    async fn failures_only_degrade() {
        let (api, t) = client(vec![
            ok(json!({"code": 0, "data": {"bvid": "别的稿件", "desc": "错的简介"}})),
            status(412),
            status(412),
            status(412),
            bytes(b"jpeg"),
        ]);
        let x = fetch(&api, &target(), &full()).await.unwrap();
        assert_eq!(x.description.as_deref(), Some(""));
        assert_eq!(x.tags.unwrap(), Tags::unavailable());
        assert!(x.danmaku_segments.is_none() && x.view_points.is_none() && x.subtitles.is_empty());
        assert_eq!(x.cover.unwrap(), b"jpeg");
        let kinds: Vec<(String, ErrorCode)> = x
            .warnings
            .iter()
            .map(|w| (w.context["extra"].as_str().unwrap().to_owned(), w.code))
            .collect();
        assert_eq!(
            kinds,
            [
                ("description".to_owned(), ErrorCode::ParseSchemaChanged),
                ("tags".to_owned(), ErrorCode::Risk412),
                ("danmaku".to_owned(), ErrorCode::Risk412),
                ("player_info".to_owned(), ErrorCode::Risk412),
            ]
        );
        // RISK_412 不重试：一共 5 个请求
        assert_eq!(t.seen.lock().unwrap().len(), 5);
    }

    #[tokio::test(start_paused = true)]
    async fn plan_and_target_gate_requests() {
        // 非合集、快照已有简介：不重查简介；番剧没有标签；没有时长不取弹幕；不要封面
        let (api, t) = client(vec![ok(json!({"code": 0, "data": {"view_points": null}}))]);
        let mut tg = target();
        tg.content = ContentKind::Pgc;
        tg.duration = 0;
        let plan = ExtrasPlan {
            cover: None,
            subtitles: false,
            ..full()
        };
        let x = fetch(&api, &tg, &plan).await.unwrap();
        assert_eq!(x.view_points, Some(vec![]));
        assert!(x.tags.is_none() && x.description.is_none());
        assert_eq!(t.seen.lock().unwrap().len(), 1);
        // 非合集、缺简介：补查，失败时保持 None（不是空串）
        let (api, _) = client(vec![
            status(500),
            status(500),
            status(500),
            ok(json!({"code": 0, "data": []})),
        ]);
        let tg = ExtrasTarget {
            in_collection: false,
            has_description: false,
            ..target()
        };
        let plan = ExtrasPlan {
            metadata: true,
            ..ExtrasPlan::default()
        };
        let x = fetch(&api, &tg, &plan).await.unwrap();
        assert_eq!(x.description, None);
        assert_eq!(x.tags.unwrap().status, bili23_domain::TagsStatus::Empty);
        assert_eq!(x.warnings.len(), 1);
        // 课程等没有 bvid 的条目用 aid 请求播放器信息
        let req = player_request(&ExtrasTarget {
            bvid: String::new(),
            ..target()
        });
        assert!(req.params.iter().any(|(k, _)| k == "aid"));
    }

    /// 代码自身的问题（INTERNAL）不吞掉。
    #[tokio::test]
    async fn internal_errors_propagate() {
        let (api, _) = client(vec![Err(TransportError::new(
            TransportErrorKind::Other,
            false,
            "bug",
        ))]);
        let plan = ExtrasPlan {
            danmaku: true,
            ..ExtrasPlan::default()
        };
        let e = fetch(&api, &target(), &plan).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::Internal);
        assert_eq!(e.context["extra"], "danmaku");
    }

    #[test]
    fn throttle() {
        let th = WarningThrottle::default();
        let t0 = Instant::now();
        let w = CoreError::new(ErrorCode::Risk412, "x").with("extra", "player_info");
        let k = WarningThrottle::key(&w);
        assert_eq!(k, "player_info:RISK_412");
        assert!(th.allow(&k, t0));
        assert!(!th.allow(&k, t0 + Duration::from_secs(59)));
        assert!(th.allow("other", t0 + Duration::from_secs(1)));
        assert!(th.allow(&k, t0 + Duration::from_secs(61)));
        assert_eq!(
            WarningThrottle::key(&CoreError::new(ErrorCode::NetTimeout, "y")),
            "extra:NET_TIMEOUT"
        );
    }

    #[test]
    fn target_from_item() {
        let item = ParsedItem {
            bvid: "BV1".into(),
            in_collection: true,
            ..ParsedItem::default()
        };
        let t = ExtrasTarget::from_item(&item, &json!({"description": "d"}));
        assert!(t.in_collection && t.has_description);
        assert!(!ExtrasTarget::from_item(&item, &Value::Null).has_description);
    }
}
