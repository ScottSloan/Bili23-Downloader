//! 取流响应中的下载地址（P3 清单第 5 项）。
//!
//! [`StreamInfo`](bili23_domain::StreamInfo) 按设计不含任何 URL（ADR-000 R3）；下载阶段在同一份取流响应上调用
//! [`extract`]，按选定的流拿到原始地址，再交给 [`crate::cdn::candidates`] 排出候选。
//!
//! 收集规则与 2.x 一致（必须等价，黄金样例 `cdn/`）：
//! - 每条流依次取 `baseUrl`、`base_url`、`backupUrl`、`backup_url`、`url` 五个键，值是字符串或字符串数组，
//!   按出现顺序拼接，不去重（2.x `download/parse/query_worker.py:30-42`）；
//! - DASH 视频：同一画质、编码后出现的覆盖先出现的（`video_info.py:32-34`）；
//! - DASH 音频：Hi-Res（`dash.flac.audio`，记为 30251）、杜比（`dash.dolby.audio[0]`，记为 30250）、普通音频
//!   （`dash.audio`，同一 `id` 只取第一条）（`audio_info.py:19-52`）；
//! - MP4 / FLV：`durl` 的每一段各一组地址；2.x 给每一档画质都挂同一份 `durl`（`video_info.py:48-60`）；
//! - 音频区 m4a：`data.cdns`（`audio_info.py:54-62`）；
//! - 会员购课程：小节的 `videoUrl`（`parser/lesson.py:28-51`）。

use bili23_domain::{CoreError, ErrorCode, MediaForm, StreamTarget};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{DOLBY_ID, HI_RES_ID, M4A_ID, is_drm, media_form};
use crate::parse::build::{arr, s, schema, u};

/// 一条视频流的地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoUrls {
    /// 画质 `qn`
    pub qn: u32,
    /// 编码 `codecid`
    pub codecid: u32,
    /// 原始地址（未过滤、未去重）
    pub urls: Vec<String>,
}

/// 一条音频流的地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioUrls {
    /// 音质 `id`（杜比统一为 30250，Hi-Res 为 30251）
    pub id: u32,
    /// 原始地址
    pub urls: Vec<String>,
}

/// 一个取流响应中的全部下载地址。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StreamUrls {
    /// DASH 视频流
    pub video: Vec<VideoUrls>,
    /// 音频流（DASH 或 m4a）
    pub audio: Vec<AudioUrls>,
    /// MP4 / FLV 的分段，每段一组地址（与画质无关）
    pub durl: Vec<Vec<String>>,
}

impl StreamUrls {
    /// 某条视频流的地址。
    pub fn video(&self, qn: u32, codecid: u32) -> Option<&[String]> {
        self.video
            .iter()
            .find(|v| v.qn == qn && v.codecid == codecid)
            .map(|v| v.urls.as_slice())
    }

    /// 某条音频流的地址。
    pub fn audio(&self, id: u32) -> Option<&[String]> {
        self.audio
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.urls.as_slice())
    }
}

/// 一条流的原始地址（2.x `QueryWorker.get_download_urls`）。
pub fn collect(entry: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["baseUrl", "base_url", "backupUrl", "backup_url", "url"] {
        match entry.get(key) {
            Some(Value::String(x)) => out.push(x.clone()),
            Some(Value::Array(xs)) => {
                out.extend(xs.iter().filter_map(Value::as_str).map(str::to_owned));
            }
            _ => {}
        }
    }
    out
}

fn u32_of(v: &Value, k: &str) -> u32 {
    u32::try_from(u(v, k)).unwrap_or(0)
}

/// 从取流响应中取出全部下载地址。
///
/// # Errors
///
/// 受 DRM 保护（`RES_DRM_PROTECTED`）；会员购课程没有播放地址（`RES_NOT_FOUND`）；结构不符（`PARSE_SCHEMA_CHANGED`）。
pub fn extract(target: &StreamTarget, v: &Value) -> Result<StreamUrls, CoreError> {
    let api_id = target.endpoint_id();
    if let StreamTarget::Lesson { .. } = target {
        let url = v.get("data").map(|d| s(d, "videoUrl")).unwrap_or_default();
        if url.is_empty() {
            return Err(CoreError::new(
                ErrorCode::ResNotFound,
                "the lesson section has no play address",
            )
            .with("endpoint", "S05"));
        }
        return Ok(StreamUrls {
            durl: vec![vec![url]],
            ..StreamUrls::default()
        });
    }
    let data = match target {
        StreamTarget::Pgc { .. } => v.get("result"),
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
    let mut out = StreamUrls::default();
    match form {
        MediaForm::Dash => {
            let dash = data.get("dash").unwrap_or(&Value::Null);
            for e in arr(dash, "video") {
                let (qn, codecid) = (u32_of(e, "id"), u32_of(e, "codecid"));
                let urls = collect(e);
                match out
                    .video
                    .iter_mut()
                    .find(|x| x.qn == qn && x.codecid == codecid)
                {
                    Some(slot) => slot.urls = urls,
                    None => out.video.push(VideoUrls { qn, codecid, urls }),
                }
            }
            if let Some(flac) = dash
                .get("flac")
                .and_then(|f| f.get("audio"))
                .filter(|a| a.is_object())
            {
                out.audio.push(AudioUrls {
                    id: HI_RES_ID,
                    urls: collect(flac),
                });
            }
            if let Some(dolby) = dash
                .get("dolby")
                .and_then(|d| d.get("audio"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
            {
                out.audio.push(AudioUrls {
                    id: DOLBY_ID,
                    urls: collect(dolby),
                });
            }
            for e in arr(dash, "audio") {
                let id = u32_of(e, "id");
                if !out.audio.iter().any(|a| a.id == id) {
                    out.audio.push(AudioUrls {
                        id,
                        urls: collect(e),
                    });
                }
            }
        }
        MediaForm::Mp4 | MediaForm::Flv => {
            out.durl = arr(data, "durl").iter().map(collect).collect();
        }
        MediaForm::M4a => {
            let urls = arr(data, "cdns")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            out.audio.push(AudioUrls { id: M4A_ID, urls });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dash_override_and_audio_order() {
        let v = json!({"data": {"dash": {
            "video": [
                {"id": 80, "codecid": 7, "baseUrl": "a1", "backupUrl": ["a2", 3]},
                {"id": 80, "codecid": 7, "base_url": "b1", "backup_url": ["b2"], "url": "b3"},
                {"id": 64, "codecid": 12, "baseUrl": "c1"}
            ],
            "audio": [{"id": 30280, "baseUrl": "x"}, {"id": 30280, "baseUrl": "y"}],
            "flac": {"audio": {"id": 30251, "baseUrl": "f"}},
            "dolby": {"audio": [{"id": 30255, "baseUrl": "d"}]}
        }}});
        let t = StreamTarget::Ugc {
            bvid: "BV1".into(),
            cid: 1,
        };
        let got = extract(&t, &v).unwrap();
        assert_eq!(
            got.video(80, 7),
            Some(&["b1".to_owned(), "b2".into(), "b3".into()][..])
        );
        assert_eq!(got.video[1].qn, 64);
        let ids: Vec<u32> = got.audio.iter().map(|a| a.id).collect();
        assert_eq!(ids, [30251, 30250, 30280]);
        assert_eq!(got.audio(30280), Some(&["x".to_owned()][..]));
        assert!(got.video(1, 1).is_none());
    }

    #[test]
    fn durl_m4a_lesson_drm() {
        let t = StreamTarget::Ugc {
            bvid: "BV1".into(),
            cid: 1,
        };
        let flv = json!({"data": {"format": "flv720", "durl": [{"url": "p1", "backup_url": ["p1b"]}, {"url": "p2"}]}});
        assert_eq!(
            extract(&t, &flv).unwrap().durl,
            // 键的顺序固定：backup_url 在 url 之前
            vec![vec!["p1b".to_owned(), "p1".into()], vec!["p2".to_owned()]]
        );
        let audio = StreamTarget::Audio { sid: 1 };
        let m4a = json!({"data": {"cdns": ["u1", "u2"]}});
        assert_eq!(
            extract(&audio, &m4a).unwrap().audio(30280).unwrap().len(),
            2
        );
        let lesson = StreamTarget::Lesson {
            ids: bili23_domain::LessonIds {
                course_id: 1,
                lesson_id: 2,
                item_id: 3,
                section_id: 4,
            },
        };
        assert_eq!(
            extract(&lesson, &json!({"data": {"videoUrl": "m"}}))
                .unwrap()
                .durl,
            vec![vec!["m".to_owned()]]
        );
        assert_eq!(
            extract(&lesson, &json!({"data": {}})).unwrap_err().code,
            ErrorCode::ResNotFound
        );
        let drm = json!({"data": {"is_drm": true, "dash": {}}});
        assert_eq!(
            extract(&t, &drm).unwrap_err().code,
            ErrorCode::ResDrmProtected
        );
        let pgc = StreamTarget::Pgc {
            bvid: "BV1".into(),
            cid: 1,
        };
        assert_eq!(
            extract(&pgc, &json!({"data": {}})).unwrap_err().code,
            ErrorCode::ParseSchemaChanged
        );
    }
}
