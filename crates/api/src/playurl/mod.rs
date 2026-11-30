//! 取流（P2 清单第 7 项；R5 第 2 组 S01～S05）：请求取流接口，把响应整理成"可选流"（[`StreamInfo`]）。
//!
//! 请求参数与 2.22 一致（ADR-001）：
//!
//! | 接口 | 参数 | 2.x 出处 |
//! |---|---|---|
//! | S01 投稿 | `bvid cid qn fnver=0 fnval=4048 fourk=1`（wbi 签名由网络层完成） | `parser/base.py:143-155` |
//! | S02 番剧 | `bvid cid qn fnver=0 fnval=143312 fourk=1` | `preview/previewer.py:171-183` |
//! | S03 课堂 | `avid cid qn fnver=0 fnval=16 fourk=1 ep_id` | `preview/previewer.py:185-198` |
//! | S04 音频 | `sid privilege=2 quality=2` | `preview/previewer.py:210-219` |
//! | S05 会员购课程 | POST `{courseId, lessonId, itemId, sectionId}` | `parser/lesson.py:21-27` |
//!
//! 整理规则见 [`organize`]。结果中不含任何 URL（ADR-000 R3）。

use bili23_domain::{
    AudioCodec, AudioQuality, AudioQualityOption, AudioStream, CoreError, DeclaredQuality,
    ErrorCode, MediaForm, StreamInfo, StreamTarget, VideoCodec, VideoQuality, VideoQualityOption,
    VideoStream,
};
use serde_json::{Value, json};

use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};
use crate::parse::build::{arr, b, s, schema, u};

pub mod urls;

/// 投稿取流的 `fnval`（2.x `parser/base.py:151`）。
pub const UGC_FNVAL: i64 = 4048;
/// 番剧取流的 `fnval`（2.x `preview/previewer.py:177`；是否需要调整见 R5 §6.2 第 3 项，待核实）。
pub const PGC_FNVAL: i64 = 143_312;
/// 课堂取流的 `fnval`（2.x `preview/previewer.py:191`）。
pub const PUGV_FNVAL: i64 = 16;

/// 投稿"自动"画质时请求的 `qn`：最高档，才能拿到账号实际可用的最高画质（2.x `previewer.py:167`、`parse_worker.py:174`）。
pub const UGC_AUTO_QN: u32 = 127;
/// 番剧"自动"画质时请求的 `qn`（2.x 预览固定为 80，`previewer.py:175`）。
pub const PGC_AUTO_QN: u32 = 80;
/// 课堂"自动"画质时请求的 `qn`（2.x 预览固定为 0，`previewer.py:189`）。
pub const PUGV_AUTO_QN: u32 = 0;

/// 会员购课程没有清晰度信息，只有一条 mp4，取一个标称画质（2.x `parser/lesson.py:19`）。
pub const LESSON_QN: u32 = 80;

/// 2.x 音质的排列顺序（`util/common/data/media_info.py:30-37` 的 `audio_reorder_map`）。
const AUDIO_ORDER: [u32; 6] = [30255, 30251, 30250, 30280, 30232, 30216];

/// Hi-Res 无损的统一 `id`（2.x `preview/audio_info.py:35-36`）。
const HI_RES_ID: u32 = 30251;
/// 杜比全景声的统一 `id`（30250 / 30255 都记为 30250，2.x `preview/audio_info.py:44-49`）。
const DOLBY_ID: u32 = 30250;
/// m4a 音频的音质与码率（2.x `preview/audio_info.py:67-76`：音频区只有 192K）。
const M4A_ID: u32 = 30280;
const M4A_BANDWIDTH: u64 = 192_000;
const M4A_CODECS: &str = "mp4a.40.2";

/// 构造取流请求（预览，即 `media.stream_options`）。`qn` 为 `None` 表示"自动"，按 2.x 预览器各接口的规则取值
/// （见模块文档与 `*_AUTO_QN`）；音频与会员购课程没有画质参数。
pub fn request(target: &StreamTarget, qn: Option<VideoQuality>) -> ApiRequest {
    let auto = match target {
        StreamTarget::Pgc { .. } => PGC_AUTO_QN,
        StreamTarget::Pugv { .. } => PUGV_AUTO_QN,
        _ => UGC_AUTO_QN,
    };
    build(target, qn.map_or(auto, VideoQuality::qn))
}

/// 2.x 界面上"自动"画质的取值（`VIDEO_QUALITY` 的 auto 项）。下载阶段的番剧、课堂请求会把它原样作为 `qn` 发出。
pub const AUTO_QN: u32 = 200;

/// 下载阶段的取流请求（2.x `download/downloader/parse_worker.py:166-250`）。`qn` 为任务固化的画质，`None` 表示"自动"。
///
/// 与预览请求的区别（必须等价，照搬 2.x）：投稿"自动"时请求 127，指定时请求该画质；番剧、课堂直接把任务的画质
/// 作为 `qn`，"自动"时就是 200。
pub fn download_request(target: &StreamTarget, qn: Option<u32>) -> ApiRequest {
    let qn = match target {
        StreamTarget::Ugc { .. } => qn.unwrap_or(UGC_AUTO_QN),
        _ => qn.unwrap_or(AUTO_QN),
    };
    build(target, qn)
}

fn build(target: &StreamTarget, qn: u32) -> ApiRequest {
    let qn = i64::from(qn);
    match target {
        StreamTarget::Ugc { bvid, cid } => ApiRequest::new(&endpoints::PLAYURL_UGC)
            .param("bvid", bvid.as_str())
            .param("cid", cid.to_string())
            .param("qn", qn)
            .param("fnver", 0)
            .param("fnval", UGC_FNVAL)
            .param("fourk", 1),
        StreamTarget::Pgc { bvid, cid } => ApiRequest::new(&endpoints::PLAYURL_PGC)
            .param("bvid", bvid.as_str())
            .param("cid", cid.to_string())
            .param("qn", qn)
            .param("fnver", 0)
            .param("fnval", PGC_FNVAL)
            .param("fourk", 1),
        StreamTarget::Pugv { aid, cid, ep_id } => ApiRequest::new(&endpoints::PLAYURL_PUGV)
            .param("avid", aid.to_string())
            .param("cid", cid.to_string())
            .param("qn", qn)
            .param("fnver", 0)
            .param("fnval", PUGV_FNVAL)
            .param("fourk", 1)
            .param("ep_id", ep_id.to_string()),
        StreamTarget::Audio { sid } => ApiRequest::new(&endpoints::PLAYURL_AUDIO)
            .param("sid", sid.to_string())
            .param("privilege", 2)
            .param("quality", 2),
        StreamTarget::Lesson { ids } => ApiRequest::new(&endpoints::PLAYURL_LESSON).json(json!({
            "courseId": ids.course_id,
            "lessonId": ids.lesson_id,
            "itemId": ids.item_id,
            "sectionId": ids.section_id,
        })),
    }
}

/// 取一个条目的可选流。
///
/// # Errors
///
/// 网络与接口错误；受 DRM 保护（`RES_DRM_PROTECTED`）；会员购课程未返回播放地址（`RES_NOT_FOUND`）；
/// 响应结构不符（`PARSE_SCHEMA_CHANGED`）。
pub async fn fetch(
    api: &ApiClient,
    target: &StreamTarget,
    qn: Option<VideoQuality>,
) -> Result<StreamInfo, CoreError> {
    let v = api.json(&request(target, qn)).await?;
    organize(target, &v)
}

/// 把取流接口的响应整理成可选流（2.x `Previewer.post_process` 与 `VideoInfoParser`、`AudioInfoParser`）。
///
/// 1. 取出数据：番剧在 `result` 下，其余在 `data` 下（`previewer.py:256-257`）；会员购课程的单条 mp4
///    先包装成 playurl 的 mp4 形式（`parser/lesson.py:29-51`）。
/// 2. 受 DRM 保护时拒绝（`previewer.py:107-109`，ADR-000 R3）。
/// 3. 判断媒体形式：有 `dash` 为 DASH，否则看 `format` 的前缀；音频区固定为 m4a（`previewer.py:111-124,248-249`）。
/// 4. 整理画质、编码、音质（`video_info.py:32-97`、`audio_info.py:29-103`、`parse/quality.py:207-249`）。
///
/// # Errors
///
/// 见 [`fetch`]。
pub fn organize(target: &StreamTarget, v: &Value) -> Result<StreamInfo, CoreError> {
    let api_id = target.endpoint_id();
    let lesson;
    let data = match target {
        StreamTarget::Pgc { .. } => v.get("result"),
        StreamTarget::Lesson { .. } => {
            lesson = lesson_media(v.get("data"))?;
            Some(&lesson)
        }
        _ => v.get("data"),
    }
    .filter(|d| d.is_object())
    .ok_or_else(|| schema(api_id, "missing data"))?;

    if is_drm(data) {
        return Err(CoreError::new(
            ErrorCode::ResDrmProtected,
            "DRM-protected media is not supported",
        )
        .with("endpoint", api_id));
    }

    let form = media_form(target, data).ok_or_else(|| schema(api_id, "unknown media form"))?;
    let (video, video_qualities, declared) = match form {
        MediaForm::Dash => dash_video(target, data),
        MediaForm::Mp4 | MediaForm::Flv => durl_video(data),
        MediaForm::M4a => (Vec::new(), Vec::new(), Vec::new()),
    };
    let audio = match form {
        MediaForm::Dash => dash_audio(data.get("dash").unwrap_or(&Value::Null)),
        MediaForm::M4a => vec![AudioStream {
            id: M4A_ID,
            quality: AudioQuality::from_id(M4A_ID),
            codecs: M4A_CODECS.to_owned(),
            codec: AudioCodec::from_rfc6381(M4A_CODECS),
            bandwidth: M4A_BANDWIDTH,
            mime_type: String::new(),
            dolby: false,
            lossless: false,
            size: data.get("size").and_then(Value::as_u64),
        }],
        MediaForm::Mp4 | MediaForm::Flv => Vec::new(),
    };
    let audio_qualities = audio
        .iter()
        .map(|a| AudioQualityOption {
            id: a.id,
            quality: AudioQuality::from_id(a.id),
        })
        .collect();
    Ok(StreamInfo {
        target: target.clone(),
        form,
        video_qualities,
        audio_qualities,
        declared,
        video,
        audio,
        timelength_ms: u(data, "timelength"),
        preview_only: b(data, "is_preview"),
    })
}

/// 会员购课程的小节信息 → playurl 的 mp4 形式（2.x `parser/lesson.py:29-51` 的 `build_lesson_media_info`，不保留地址）。
fn lesson_media(data: Option<&Value>) -> Result<Value, CoreError> {
    let data = data.unwrap_or(&Value::Null);
    if s(data, "videoUrl").is_empty() {
        return Err(CoreError::new(
            ErrorCode::ResNotFound,
            "the lesson section has no play address",
        )
        .with("endpoint", "S05"));
    }
    Ok(json!({
        "format": "mp4",
        "quality": LESSON_QN,
        "accept_quality": [LESSON_QN],
        // 2.x 把时长写在 durl[0].length 中，timelength 记为 0；这里直接给出时长
        "timelength": u(data, "videoTime") * 1000,
    }))
}

/// 是否受 DRM 保护。2.x 只看 `is_drm`（`previewer.py:108`）；3.x 另外检查 `drm_type` 与流上的 DRM 标识，
/// 任一存在即拒绝（ADR-000 R3，宁严勿宽）。
fn is_drm(data: &Value) -> bool {
    if b(data, "is_drm") || !s(data, "drm_type").is_empty() {
        return true;
    }
    let dash = data.get("dash").unwrap_or(&Value::Null);
    arr(dash, "video")
        .iter()
        .chain(arr(dash, "audio"))
        .any(|e| !s(e, "bilidrm_uri").is_empty() || !s(e, "widevine_pssh").is_empty())
}

fn media_form(target: &StreamTarget, data: &Value) -> Option<MediaForm> {
    if matches!(target, StreamTarget::Audio { .. }) {
        // 音频区的响应没有 format，2.x 补上 m4a（`previewer.py:248-249`）
        return Some(MediaForm::M4a);
    }
    if data.get("dash").is_some_and(Value::is_object) {
        return Some(MediaForm::Dash);
    }
    let format = s(data, "format");
    // 前缀判断与 2.x 一致：hdflv2 这类不以 flv 开头的取值在 2.x 中归为 UNKNOWN，这里报结构不符
    [
        ("mp4", MediaForm::Mp4),
        ("flv", MediaForm::Flv),
        ("m4a", MediaForm::M4a),
    ]
    .into_iter()
    .find(|(p, _)| format.starts_with(p))
    .map(|(_, f)| f)
}

fn u32_of(v: &Value, k: &str) -> u32 {
    u32::try_from(u(v, k)).unwrap_or(0)
}

fn video_option(qn: u32) -> VideoQualityOption {
    VideoQualityOption {
        qn,
        quality: VideoQuality::from_qn(qn),
    }
}

/// DASH 视频（2.x `video_info.py:32-46`）：同一画质、编码后出现的覆盖先出现的；画质列表在投稿接口中以
/// `support_formats` 的声明为准，其余接口以实际给出的流为准。
fn dash_video(
    target: &StreamTarget,
    data: &Value,
) -> (
    Vec<VideoStream>,
    Vec<VideoQualityOption>,
    Vec<DeclaredQuality>,
) {
    let dash = data.get("dash").unwrap_or(&Value::Null);
    let mut video: Vec<VideoStream> = Vec::new();
    for e in arr(dash, "video") {
        let qn = u32_of(e, "id");
        let codecid = u32_of(e, "codecid");
        let stream = VideoStream {
            qn,
            quality: VideoQuality::from_qn(qn),
            codecid,
            codec: VideoCodec::from_codecid(codecid),
            codecs: s(e, "codecs"),
            bandwidth: u(e, "bandwidth"),
            width: u32_of(e, "width"),
            height: u32_of(e, "height"),
            frame_rate: s(e, "frame_rate"),
            mime_type: s(e, "mime_type"),
            hdr: qn == VideoQuality::Hdr.qn(),
            dolby_vision: qn == VideoQuality::DolbyVision.qn(),
            size: e.get("size").and_then(Value::as_u64),
        };
        match video
            .iter_mut()
            .find(|x| x.qn == qn && x.codecid == codecid)
        {
            Some(slot) => *slot = stream,
            None => video.push(stream),
        }
    }
    // 按画质从高到低；同一画质内保持响应中的顺序
    video.sort_by_key(|v| std::cmp::Reverse(v.qn));

    // 只对投稿取 support_formats 的声明：番剧、课堂的流走各自的接口，缺档时无法按投稿接口补取（`video_info.py:36-41`）
    let declared = if matches!(target, StreamTarget::Ugc { .. }) {
        declared_qualities(data)
    } else {
        Vec::new()
    };
    let qualities = if declared.is_empty() {
        let mut qns: Vec<u32> = video.iter().map(|v| v.qn).collect();
        qns.dedup();
        qns.into_iter().map(video_option).collect()
    } else {
        declared.iter().map(|d| video_option(d.qn)).collect()
    };
    (video, qualities, declared)
}

/// `support_formats` 声明的「画质 → 编码」（2.x `parse/quality.py:207-249`）。高于实际给出的最高画质的声明不列入
/// （当前账号取不到）；没有声明或没有视频流时为空。
fn declared_qualities(data: &Value) -> Vec<DeclaredQuality> {
    let formats = arr(data, "support_formats");
    let video = arr(data.get("dash").unwrap_or(&Value::Null), "video");
    let Some(highest) = video
        .iter()
        .filter_map(|e| e.get("id").and_then(Value::as_u64))
        .max()
    else {
        return Vec::new();
    };
    let mut out: Vec<DeclaredQuality> = Vec::new();
    for f in formats {
        let Some(qn) = f.get("quality").and_then(Value::as_u64) else {
            continue;
        };
        if qn > highest {
            continue;
        }
        let mut codecids: Vec<u32> = Vec::new();
        for c in arr(f, "codecs") {
            let id = c
                .as_str()
                .and_then(VideoCodec::from_rfc6381)
                .map(VideoCodec::codecid);
            if let Some(id) = id.filter(|id| !codecids.contains(id)) {
                codecids.push(id);
            }
        }
        let qn = u32::try_from(qn).unwrap_or(0);
        // 同一画质声明两次时后者覆盖前者（2.x 用字典收集）
        match out.iter_mut().find(|d| d.qn == qn) {
            Some(slot) => slot.codecids = codecids,
            None => out.push(DeclaredQuality { qn, codecids }),
        }
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.qn));
    out
}

/// MP4 / FLV（2.x `video_info.py:48-60`）：画质取 `accept_quality`，每档只有一条 H.264 流，参数未知。
fn durl_video(
    data: &Value,
) -> (
    Vec<VideoStream>,
    Vec<VideoQualityOption>,
    Vec<DeclaredQuality>,
) {
    let qns: Vec<u32> = arr(data, "accept_quality")
        .iter()
        .filter_map(|q| q.as_u64().and_then(|q| u32::try_from(q).ok()))
        .collect();
    let avc = VideoCodec::Avc.codecid();
    let video = qns
        .iter()
        .map(|&qn| VideoStream {
            qn,
            quality: VideoQuality::from_qn(qn),
            codecid: avc,
            codec: Some(VideoCodec::Avc),
            codecs: String::new(),
            bandwidth: 0,
            width: 0,
            height: 0,
            frame_rate: String::new(),
            mime_type: String::new(),
            hdr: qn == VideoQuality::Hdr.qn(),
            dolby_vision: qn == VideoQuality::DolbyVision.qn(),
            size: None,
        })
        .collect();
    let qualities = qns.into_iter().map(video_option).collect();
    (video, qualities, Vec::new())
}

fn audio_stream(e: &Value, id: u32, dolby: bool, lossless: bool) -> AudioStream {
    let codecs = s(e, "codecs");
    AudioStream {
        id,
        quality: AudioQuality::from_id(id),
        codec: AudioCodec::from_rfc6381(&codecs),
        codecs,
        bandwidth: u(e, "bandwidth"),
        mime_type: s(e, "mime_type"),
        dolby,
        lossless,
        size: e.get("size").and_then(Value::as_u64),
    }
}

/// DASH 音频（2.x `preview/audio_info.py:29-65`）：Hi-Res（`dash.flac.audio`）、杜比（`dash.dolby.audio[0]`）、
/// 普通音频（`dash.audio`，同一 `id` 只取第一条），再按 2.x 的音质顺序排列。
fn dash_audio(dash: &Value) -> Vec<AudioStream> {
    let mut out: Vec<AudioStream> = Vec::new();
    if let Some(flac) = dash
        .get("flac")
        .and_then(|f| f.get("audio"))
        .filter(|a| a.is_object())
    {
        out.push(audio_stream(flac, HI_RES_ID, false, true));
    }
    if let Some(dolby) = dash
        .get("dolby")
        .and_then(|d| d.get("audio"))
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        out.push(audio_stream(dolby, DOLBY_ID, true, false));
    }
    for e in arr(dash, "audio") {
        let id = u32_of(e, "id");
        if !out.iter().any(|a| a.id == id) {
            out.push(audio_stream(e, id, false, false));
        }
    }
    // 2.x 的排序表中没有的 id 会让排序抛异常（`audio_info.py:65`）；3.x 排在最后，保持出现顺序
    out.sort_by_key(|a| {
        AUDIO_ORDER
            .iter()
            .position(|&x| x == a.id)
            .unwrap_or(AUDIO_ORDER.len())
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Body;
    use crate::wbi::Param;
    use bili23_domain::LessonIds;

    fn params(req: &ApiRequest) -> Vec<(String, String)> {
        req.params
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    Param::Text(t) => t.clone(),
                    Param::Int(n) => n.to_string(),
                };
                (k.clone(), v)
            })
            .collect()
    }

    fn kv(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn request_params_match_v2() {
        let ugc = StreamTarget::Ugc {
            bvid: "BV1".into(),
            cid: 2,
        };
        assert_eq!(
            params(&request(&ugc, None)),
            kv(&[
                ("bvid", "BV1"),
                ("cid", "2"),
                ("qn", "127"),
                ("fnver", "0"),
                ("fnval", "4048"),
                ("fourk", "1")
            ])
        );
        assert_eq!(
            params(&request(&ugc, Some(VideoQuality::Q720P)))[2],
            ("qn".to_owned(), "64".to_owned())
        );
        let pgc = StreamTarget::Pgc {
            bvid: "BV1".into(),
            cid: 2,
        };
        let p = params(&request(&pgc, None));
        assert_eq!(p[2].1, "80");
        assert_eq!(p[4].1, "143312");
        let pugv = StreamTarget::Pugv {
            aid: 1,
            cid: 2,
            ep_id: 3,
        };
        assert_eq!(
            params(&request(&pugv, None)),
            kv(&[
                ("avid", "1"),
                ("cid", "2"),
                ("qn", "0"),
                ("fnver", "0"),
                ("fnval", "16"),
                ("fourk", "1"),
                ("ep_id", "3")
            ])
        );
        assert_eq!(
            params(&request(&StreamTarget::Audio { sid: 9 }, None)),
            kv(&[("sid", "9"), ("privilege", "2"), ("quality", "2")])
        );
        let lesson = StreamTarget::Lesson {
            ids: LessonIds {
                course_id: 1,
                lesson_id: 2,
                item_id: 3,
                section_id: 4,
            },
        };
        let req = request(&lesson, None);
        assert_eq!(req.endpoint.id, "S05");
        assert_eq!(
            req.body,
            Some(Body::Json(
                json!({"courseId": 1, "lessonId": 2, "itemId": 3, "sectionId": 4})
            ))
        );
    }

    fn ugc() -> StreamTarget {
        StreamTarget::Ugc {
            bvid: "BV1".into(),
            cid: 2,
        }
    }

    /// 下载阶段的 `qn`（2.x `parse_worker.py:166-215`）：投稿"自动"请求 127；番剧、课堂"自动"原样发 200。
    #[test]
    fn download_request_qn_matches_v2() {
        let qn = |r: &ApiRequest| {
            params(r)
                .into_iter()
                .find(|(k, _)| k == "qn")
                .map(|(_, v)| v)
        };
        assert_eq!(qn(&download_request(&ugc(), None)).as_deref(), Some("127"));
        assert_eq!(
            qn(&download_request(&ugc(), Some(64))).as_deref(),
            Some("64")
        );
        let pgc = StreamTarget::Pgc {
            bvid: "BV1".into(),
            cid: 2,
        };
        assert_eq!(qn(&download_request(&pgc, None)).as_deref(), Some("200"));
        assert_eq!(qn(&download_request(&pgc, Some(80))).as_deref(), Some("80"));
        let pugv = StreamTarget::Pugv {
            aid: 1,
            cid: 2,
            ep_id: 3,
        };
        assert_eq!(qn(&download_request(&pugv, None)).as_deref(), Some("200"));
        assert_eq!(
            params(&download_request(&StreamTarget::Audio { sid: 9 }, None)),
            params(&request(&StreamTarget::Audio { sid: 9 }, None))
        );
    }

    #[test]
    fn dash_video_and_declared() {
        let v = json!({"data": {
            "timelength": 1000,
            "dash": {"video": [
                {"id": 80, "codecid": 7, "codecs": "avc1.1", "bandwidth": 1, "width": 1920, "height": 1080, "frame_rate": "25", "mime_type": "video/mp4"},
                {"id": 125, "codecid": 12, "codecs": "hev1.1", "bandwidth": 2},
                {"id": 80, "codecid": 7, "codecs": "avc1.2", "bandwidth": 3},
            ], "audio": []},
            "support_formats": [
                {"quality": 126, "codecs": ["dvh1.08"]},
                {"quality": 125, "codecs": ["hev1.1", "hvc1.1"]},
                {"quality": 80, "codecs": ["avc1.1", "vp09", "av01.0"]},
                {"quality": "x"},
                "bad",
            ],
        }});
        let info = organize(&ugc(), &v).unwrap();
        assert_eq!(info.form, MediaForm::Dash);
        assert_eq!(info.timelength_ms, 1000);
        assert_eq!(info.video.len(), 2);
        assert_eq!(info.video[0].qn, 125);
        assert!(info.video[0].hdr && !info.video[0].dolby_vision);
        assert_eq!(info.video[1].codecs, "avc1.2");
        assert_eq!(
            info.declared,
            vec![
                DeclaredQuality {
                    qn: 125,
                    codecids: vec![12]
                },
                DeclaredQuality {
                    qn: 80,
                    codecids: vec![7, 13]
                },
            ]
        );
        assert_eq!(
            info.video_qualities
                .iter()
                .map(|q| q.qn)
                .collect::<Vec<_>>(),
            [125, 80]
        );
        // 番剧不看声明，画质列表以实际的流为准
        let pgc = StreamTarget::Pgc {
            bvid: "BV1".into(),
            cid: 2,
        };
        let r = json!({"result": v["data"].clone()});
        let info = organize(&pgc, &r).unwrap();
        assert!(info.declared.is_empty());
        assert_eq!(info.video_qualities.len(), 2);
    }

    #[test]
    fn dash_audio_order_and_unify() {
        let dash = json!({
            "flac": {"audio": {"id": 30251, "codecs": "fLaC", "bandwidth": 9}},
            "dolby": {"audio": [{"id": 30255, "codecs": "ec-3", "bandwidth": 8}]},
            "audio": [
                {"id": 30216, "codecs": "mp4a.40.5"},
                {"id": 99999, "codecs": "mp4a.40.2"},
                {"id": 30280, "codecs": "mp4a.40.2", "mime_type": "audio/mp4"},
                {"id": 30280, "codecs": "dup"},
            ],
        });
        let a = dash_audio(&dash);
        assert_eq!(
            a.iter().map(|x| x.id).collect::<Vec<_>>(),
            [30251, 30250, 30280, 30216, 99999]
        );
        assert!(a[0].lossless && a[1].dolby);
        assert_eq!(a[1].codec, Some(AudioCodec::Eac3));
        assert_eq!(a[2].codecs, "mp4a.40.2");
        assert!(
            dash_audio(&json!({"flac": null, "dolby": {"audio": []}, "audio": null})).is_empty()
        );
    }

    #[test]
    fn drm_is_rejected() {
        for data in [
            json!({"is_drm": true, "dash": {}}),
            json!({"drm_type": "bili_drm", "dash": {}}),
            json!({"dash": {"video": [{"id": 80, "bilidrm_uri": "uri:x"}]}}),
            json!({"dash": {"audio": [{"id": 1, "widevine_pssh": "p"}]}}),
        ] {
            let e = organize(&ugc(), &json!({ "data": data })).unwrap_err();
            assert_eq!(e.code, ErrorCode::ResDrmProtected);
        }
    }

    #[test]
    fn durl_audio_lesson_and_errors() {
        let info = organize(
            &ugc(),
            &json!({"data": {"format": "flv720", "accept_quality": [64, 32], "is_preview": 1}}),
        )
        .unwrap();
        assert_eq!(info.form, MediaForm::Flv);
        assert!(info.preview_only);
        assert_eq!(info.video.len(), 2);
        assert_eq!(info.video[0].codec, Some(VideoCodec::Avc));
        assert!(info.audio.is_empty());
        let mp4 = organize(
            &ugc(),
            &json!({"data": {"format": "mp4", "accept_quality": [16]}}),
        );
        assert_eq!(mp4.unwrap().form, MediaForm::Mp4);
        let m4a_fmt = organize(&ugc(), &json!({"data": {"format": "m4a"}})).unwrap();
        assert_eq!(m4a_fmt.form, MediaForm::M4a);

        let au = organize(
            &StreamTarget::Audio { sid: 1 },
            &json!({"data": {"size": 5, "cdns": ["x"]}}),
        )
        .unwrap();
        assert_eq!(au.form, MediaForm::M4a);
        assert_eq!(au.audio[0].id, 30280);
        assert_eq!(au.audio[0].size, Some(5));
        assert_eq!(au.audio_qualities[0].quality, Some(AudioQuality::K192));
        assert!(au.video_qualities.is_empty());

        let lesson = StreamTarget::Lesson {
            ids: LessonIds {
                course_id: 1,
                lesson_id: 2,
                item_id: 3,
                section_id: 4,
            },
        };
        let l = organize(&lesson, &json!({"data": {"videoUrl": "u", "videoTime": 3}})).unwrap();
        assert_eq!(l.form, MediaForm::Mp4);
        assert_eq!(l.timelength_ms, 3000);
        assert_eq!(l.video_qualities[0].qn, LESSON_QN);
        assert_eq!(
            organize(&lesson, &json!({"data": {}})).unwrap_err().code,
            ErrorCode::ResNotFound
        );

        let schema_err = |v: Value| organize(&ugc(), &v).unwrap_err().code;
        assert_eq!(schema_err(json!({})), ErrorCode::ParseSchemaChanged);
        assert_eq!(
            schema_err(json!({"data": {"format": "hdflv2"}})),
            ErrorCode::ParseSchemaChanged
        );
        assert!(declared_qualities(&json!({"support_formats": [{"quality": 80}]})).is_empty());
    }
}
