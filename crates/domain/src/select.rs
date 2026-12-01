//! 选流（P3 清单 Q4）：按偏好从 [`StreamInfo`] 中选出要下载的视频流与音频流。纯函数，不发请求。
//!
//! 语义与 2.x 下载阶段一致（必须等价，黄金样例 `stream_select/`）：
//! - 视频（`download/parse/video_info.py:131-200`）：
//!   1. 可选画质：投稿以 `support_formats` 的声明为准，其余以实际给出的流为准，从高到低（即 [`StreamInfo::video_qualities`]）；
//!   2. "自动"时取画质优先级中第一个可选的，都不在时取最高档；指定的画质不可选时取**最高档**（不是相邻的一档）；
//!   3. 该档的编码：已给出的流的编码（按出现顺序），没有流时用声明的编码；
//!   4. "自动"或指定的编码不在其中时，取编码优先级中第一个可选的，都不在时取第一个；
//!   5. 选中的流不在响应中时（少数老稿件一次取不全，见 2.x `parse/quality.py:9-15`）返回 `present = false`，
//!      由调用方按该画质补取一次（[`merge_video_streams`]），再用 [`pick_after_supplement`] 定下最终的流。
//! - 音频（`download/parse/audio_info.py:89-104`）："自动"时取音质优先级中第一个存在的；指定的音质不存在时**没有音频**
//!   （2.x 不回退）；优先级中一个都不存在时也没有音频。

use serde::{Deserialize, Serialize};

use crate::quality::{AudioQuality, VideoCodec, VideoQuality};
use crate::stream::{StreamInfo, VideoStream};

/// 选流偏好。`None` 表示"自动"（2.x 的 200 / 20 / 30300）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StreamPreference {
    /// 画质 `qn`
    pub video_quality: Option<u32>,
    /// 编码 `codecid`
    pub video_codec: Option<u32>,
    /// 音质 `id`
    pub audio_quality: Option<u32>,
    /// 画质优先级（`qn`）
    pub video_quality_priority: Vec<u32>,
    /// 编码优先级（`codecid`）
    pub video_codec_priority: Vec<u32>,
    /// 音质优先级（`id`）
    pub audio_quality_priority: Vec<u32>,
}

impl Default for StreamPreference {
    /// 全部"自动"，优先级取 2.x 的默认值（`util/common/config.py:75-102`）。
    fn default() -> Self {
        Self {
            video_quality: None,
            video_codec: None,
            audio_quality: None,
            video_quality_priority: VideoQuality::ALL.iter().map(|q| q.qn()).collect(),
            video_codec_priority: VideoCodec::ALL.iter().map(|c| c.codecid()).collect(),
            audio_quality_priority: AudioQuality::ALL.iter().map(|q| q.id()).collect(),
        }
    }
}

/// 选中的视频流。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoChoice {
    /// 画质 `qn`
    pub qn: u32,
    /// 编码 `codecid`
    pub codecid: u32,
    /// 这条流是否在响应中；为 `false` 时要按 `qn` 补取一次
    pub present: bool,
}

/// 某一档画质可选的编码（2.x `get_available_codec_list`）。
fn codecs_of(info: &StreamInfo, qn: u32) -> Vec<u32> {
    let got: Vec<u32> = info
        .video
        .iter()
        .filter(|v| v.qn == qn)
        .map(|v| v.codecid)
        .collect();
    if !got.is_empty() {
        return got;
    }
    info.declared
        .iter()
        .find(|d| d.qn == qn)
        .map(|d| d.codecids.clone())
        .unwrap_or_default()
}

/// 选视频流。没有可选画质（音频、只有音频的响应）或该档没有编码时为 `None`。
pub fn select_video(info: &StreamInfo, pref: &StreamPreference) -> Option<VideoChoice> {
    let available: Vec<u32> = info.video_qualities.iter().map(|q| q.qn).collect();
    let first = *available.first()?;
    let qn = match pref.video_quality {
        None => pref
            .video_quality_priority
            .iter()
            .copied()
            .find(|q| available.contains(q))
            .unwrap_or(first),
        Some(q) if available.contains(&q) => q,
        Some(_) => first,
    };
    let codecs = codecs_of(info, qn);
    let first_codec = *codecs.first()?;
    let codecid = match pref.video_codec {
        Some(c) if codecs.contains(&c) => c,
        _ => pref
            .video_codec_priority
            .iter()
            .copied()
            .find(|c| codecs.contains(c))
            .unwrap_or(first_codec),
    };
    let present = info
        .video
        .iter()
        .any(|v| v.qn == qn && v.codecid == codecid);
    Some(VideoChoice {
        qn,
        codecid,
        present,
    })
}

/// 把按画质补取到的视频流并入（2.x `parse/quality.py:80-99`）：已有的同画质同编码不覆盖，新流排在同档已有流之后。
/// 返回是否有新增。
pub fn merge_video_streams(info: &mut StreamInfo, extra: &[VideoStream]) -> bool {
    let mut updated = false;
    for s in extra {
        if !info
            .video
            .iter()
            .any(|v| v.qn == s.qn && v.codecid == s.codecid)
        {
            info.video.push(s.clone());
            updated = true;
        }
    }
    // 画质从高到低；稳定排序，同一画质内保持出现顺序
    info.video.sort_by_key(|v| std::cmp::Reverse(v.qn));
    updated
}

/// 补取之后定下最终的视频流（2.x `supplement_video_info`）：选定的编码有流就用它，否则取这一档出现的第一条流；
/// 这一档仍然没有任何流时为 `None`（不下载视频）。
pub fn pick_after_supplement(info: &StreamInfo, qn: u32, codecid: u32) -> Option<VideoChoice> {
    let hit = |c: u32| VideoChoice {
        qn,
        codecid: c,
        present: true,
    };
    if info
        .video
        .iter()
        .any(|v| v.qn == qn && v.codecid == codecid)
    {
        return Some(hit(codecid));
    }
    info.video
        .iter()
        .find(|v| v.qn == qn)
        .map(|v| hit(v.codecid))
}

/// 选音频流，返回音质 `id`。
pub fn select_audio(info: &StreamInfo, pref: &StreamPreference) -> Option<u32> {
    let has = |id: u32| info.audio.iter().any(|a| a.id == id);
    match pref.audio_quality {
        Some(id) => has(id).then_some(id),
        None => pref
            .audio_quality_priority
            .iter()
            .copied()
            .find(|id| has(*id)),
    }
}

/// 预计下载大小（字节）：选中的视频流与音频流之和。每条流给出 `size` 时用它，否则按码率（bit/s）× 时长估算；
/// 任何一条无法估算时为 `None`，两条都没有时也为 `None`。
pub fn estimate_bytes(
    info: &StreamInfo,
    video: Option<VideoChoice>,
    audio: Option<u32>,
) -> Option<u64> {
    let by_rate = |bandwidth: u64| {
        (bandwidth > 0 && info.timelength_ms > 0)
            .then(|| bandwidth.saturating_mul(info.timelength_ms) / 8000)
    };
    let mut total = None::<u64>;
    if let Some(c) = video {
        let s = info
            .video
            .iter()
            .find(|v| v.qn == c.qn && v.codecid == c.codecid)?;
        total = Some(s.size.or_else(|| by_rate(s.bandwidth))?);
    }
    if let Some(id) = audio {
        let a = info.audio.iter().find(|a| a.id == id)?;
        let n = a.size.or_else(|| by_rate(a.bandwidth))?;
        total = Some(total.unwrap_or(0).saturating_add(n));
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::{
        AudioQualityOption, AudioStream, DeclaredQuality, MediaForm, StreamTarget,
        VideoQualityOption,
    };

    fn vs(qn: u32, codecid: u32) -> VideoStream {
        VideoStream {
            qn,
            quality: VideoQuality::from_qn(qn),
            codecid,
            codec: VideoCodec::from_codecid(codecid),
            codecs: String::new(),
            bandwidth: 0,
            width: 0,
            height: 0,
            frame_rate: String::new(),
            mime_type: String::new(),
            hdr: false,
            dolby_vision: false,
            size: None,
        }
    }

    fn audio(id: u32) -> AudioStream {
        AudioStream {
            id,
            quality: AudioQuality::from_id(id),
            codecs: String::new(),
            codec: None,
            bandwidth: 0,
            mime_type: String::new(),
            dolby: false,
            lossless: false,
            size: None,
        }
    }

    fn info() -> StreamInfo {
        StreamInfo {
            target: StreamTarget::Audio { sid: 1 },
            form: MediaForm::Dash,
            video_qualities: [116, 80, 64]
                .into_iter()
                .map(|qn| VideoQualityOption {
                    qn,
                    quality: VideoQuality::from_qn(qn),
                })
                .collect(),
            audio_qualities: vec![AudioQualityOption {
                id: 30280,
                quality: None,
            }],
            declared: vec![
                DeclaredQuality {
                    qn: 116,
                    codecids: vec![12, 7],
                },
                DeclaredQuality {
                    qn: 80,
                    codecids: vec![7, 12],
                },
            ],
            video: vec![vs(80, 7), vs(80, 12), vs(64, 7)],
            audio: vec![audio(30280), audio(30216)],
            timelength_ms: 0,
            preview_only: false,
        }
    }

    #[test]
    fn auto_uses_priorities() {
        let i = info();
        let c = select_video(&i, &StreamPreference::default()).unwrap();
        // 116 是声明的最高可选档，但响应中没有它的流：需要补取
        assert_eq!(
            c,
            VideoChoice {
                qn: 116,
                codecid: 7,
                present: false
            }
        );
        let low = StreamPreference {
            video_quality_priority: vec![16, 64, 80],
            video_codec_priority: vec![13, 12],
            ..StreamPreference::default()
        };
        assert_eq!(
            select_video(&i, &low).unwrap(),
            VideoChoice {
                qn: 64,
                codecid: 7,
                present: true
            }
        );
        let none = StreamPreference {
            video_quality_priority: vec![1],
            video_codec_priority: vec![],
            ..StreamPreference::default()
        };
        // 优先级都不命中：最高档 + 第一个编码
        assert_eq!(select_video(&i, &none).unwrap().qn, 116);
        assert_eq!(select_video(&i, &none).unwrap().codecid, 12);
    }

    #[test]
    fn specific_falls_back_to_highest() {
        let i = info();
        let p = StreamPreference {
            video_quality: Some(32),
            video_codec: Some(12),
            ..StreamPreference::default()
        };
        assert_eq!(select_video(&i, &p).unwrap().qn, 116);
        let p = StreamPreference {
            video_quality: Some(80),
            video_codec: Some(12),
            ..StreamPreference::default()
        };
        assert_eq!(
            select_video(&i, &p).unwrap(),
            VideoChoice {
                qn: 80,
                codecid: 12,
                present: true
            }
        );
        let p = StreamPreference {
            video_quality: Some(80),
            video_codec: Some(13),
            ..StreamPreference::default()
        };
        assert_eq!(select_video(&i, &p).unwrap().codecid, 7);
    }

    #[test]
    fn supplement_and_merge() {
        let mut i = info();
        assert_eq!(pick_after_supplement(&i, 116, 7), None);
        assert!(merge_video_streams(&mut i, &[vs(116, 12), vs(80, 7)]));
        assert!(!merge_video_streams(&mut i, &[vs(80, 7)]));
        assert_eq!(i.video[0].qn, 116);
        assert_eq!(pick_after_supplement(&i, 116, 7).unwrap().codecid, 12);
        assert_eq!(pick_after_supplement(&i, 80, 12).unwrap().codecid, 12);
    }

    #[test]
    fn audio_rules() {
        let i = info();
        assert_eq!(select_audio(&i, &StreamPreference::default()), Some(30280));
        let p = StreamPreference {
            audio_quality: Some(30251),
            ..StreamPreference::default()
        };
        assert_eq!(select_audio(&i, &p), None);
        let p = StreamPreference {
            audio_quality_priority: vec![30216, 30280],
            ..StreamPreference::default()
        };
        assert_eq!(select_audio(&i, &p), Some(30216));
        let p = StreamPreference {
            audio_quality_priority: vec![1],
            ..StreamPreference::default()
        };
        assert_eq!(select_audio(&i, &p), None);
        let empty = StreamInfo {
            video_qualities: vec![],
            ..info()
        };
        assert_eq!(select_video(&empty, &StreamPreference::default()), None);
    }

    #[test]
    fn estimate() {
        let mut i = info();
        i.timelength_ms = 10_000;
        i.video[0].bandwidth = 800_000;
        i.audio[0].size = Some(5);
        let v = VideoChoice {
            qn: 80,
            codecid: 7,
            present: true,
        };
        assert_eq!(estimate_bytes(&i, Some(v), Some(30280)), Some(1_000_005));
        assert_eq!(estimate_bytes(&i, None, Some(30280)), Some(5));
        // 码率为 0 且没有 size：无法估算
        assert_eq!(
            estimate_bytes(&i, Some(VideoChoice { codecid: 12, ..v }), None),
            None
        );
        assert_eq!(estimate_bytes(&i, None, None), None);
        assert_eq!(estimate_bytes(&i, None, Some(1)), None);
    }
}
