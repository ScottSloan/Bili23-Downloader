//! 可选流（取流结果，P2 清单第 7 项）：某个条目在当前账号下能选的画质、编码、音质，以及每条流的参数。
//!
//! 对应 2.x 预览器整理出的 `PreviewerInfo`（`util/parse/preview/previewer.py`、`video_info.py`、`audio_info.py`）。
//! 这里**不含任何 URL**：CDN 地址与鉴权参数由服务端下发，下载阶段再按需取，不进入这份结果（ADR-000 R3）。
//! 受 DRM 保护的内容在取流时直接拒绝（`RES_DRM_PROTECTED`），不会出现在这里。
//!
//! 2.x 选择列表中的"自动"（画质 200、编码 20、音质 30300）是界面上的选项，不是可选流，这里不列出。

use serde::{Deserialize, Serialize};

use crate::content::{ContentKind, SourceKind, code_enum};
use crate::parse::{LessonIds, ParsedItem};
use crate::quality::{AudioCodec, AudioQuality, VideoCodec, VideoQuality};

code_enum! {
    /// 媒体形式（2.x `MediaType`，`previewer.py:111-124`）。
    MediaForm {
        /// DASH：音视频分离
        Dash => "dash",
        /// FLV 分段
        Flv => "flv",
        /// MP4（会员购课程的单条直链也包装成这一种）
        Mp4 => "mp4",
        /// 音频区的 m4a
        M4a => "m4a",
    }
}

/// 取流的对象：由条目决定走哪个取流接口、带哪些参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "api", rename_all = "snake_case")]
pub enum StreamTarget {
    /// 投稿（S01）
    Ugc {
        /// bvid
        bvid: String,
        /// cid
        cid: u64,
    },
    /// 番剧（S02；2.x 用 bvid + cid 请求，`previewer.py:171-179`）
    Pgc {
        /// bvid
        bvid: String,
        /// cid
        cid: u64,
    },
    /// 课堂（S03）
    Pugv {
        /// aid
        aid: u64,
        /// cid
        cid: u64,
        /// `ep_id`
        ep_id: u64,
    },
    /// 音频（S04）
    Audio {
        /// 音频 sid
        sid: u64,
    },
    /// 会员购课程（S05）
    Lesson {
        /// 小节的定位信息
        ids: LessonIds,
    },
}

impl StreamTarget {
    /// 由解析树中的条目得到取流对象。
    ///
    /// 来自个人空间、收藏夹、合集列表、稍后再看、历史记录的条目以及标记为待二次解析的条目返回 `None`：
    /// 它们要先二次解析才能取流（2.x `previewer.py:277-290` 对这些条目直接跳过取流）。
    /// 缺少必要 ID（例如没有 cid 的投稿）时同样返回 `None`。
    pub fn from_item(item: &ParsedItem) -> Option<Self> {
        if item.unresolved
            || matches!(
                item.source,
                Some(
                    SourceKind::Space
                        | SourceKind::Favlist
                        | SourceKind::CollectionList
                        | SourceKind::WatchLater
                        | SourceKind::History
                )
            )
        {
            return None;
        }
        match item.content {
            ContentKind::Ugc if !item.bvid.is_empty() && item.cid != 0 => Some(Self::Ugc {
                bvid: item.bvid.clone(),
                cid: item.cid,
            }),
            ContentKind::Pgc if !item.bvid.is_empty() && item.cid != 0 => Some(Self::Pgc {
                bvid: item.bvid.clone(),
                cid: item.cid,
            }),
            ContentKind::Cheese if item.cid != 0 && item.ep_id != 0 => Some(Self::Pugv {
                aid: item.aid,
                cid: item.cid,
                ep_id: item.ep_id,
            }),
            ContentKind::Audio if item.sid != 0 => Some(Self::Audio { sid: item.sid }),
            ContentKind::Lesson => item.lesson.map(|ids| Self::Lesson { ids }),
            _ => None,
        }
    }

    /// 取流接口在接口目录中的编号（S01～S05）。
    pub const fn endpoint_id(&self) -> &'static str {
        match self {
            Self::Ugc { .. } => "S01",
            Self::Pgc { .. } => "S02",
            Self::Pugv { .. } => "S03",
            Self::Audio { .. } => "S04",
            Self::Lesson { .. } => "S05",
        }
    }
}

/// 一档可选画质。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoQualityOption {
    /// 接口中的 `qn`
    pub qn: u32,
    /// 码表中的画质（码表中没有的 `qn` 为 `None`）
    pub quality: Option<VideoQuality>,
}

/// 一档可选音质。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AudioQualityOption {
    /// 音频流 `id`（杜比全景声统一为 30250，Hi-Res 无损为 30251，与 2.x 一致）
    pub id: u32,
    /// 码表中的音质（码表中没有的 `id` 为 `None`）
    pub quality: Option<AudioQuality>,
}

/// 投稿接口 `support_formats` 声明的一档画质及其编码（2.x `parse/quality.py:207-249`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DeclaredQuality {
    /// `qn`
    pub qn: u32,
    /// 声明的编码（`codecid`，按声明顺序去重）
    pub codecids: Vec<u32>,
}

/// 一条视频流。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoStream {
    /// 画质 `qn`
    pub qn: u32,
    /// 码表中的画质
    pub quality: Option<VideoQuality>,
    /// 编码 `codecid`
    pub codecid: u32,
    /// 码表中的编码
    pub codec: Option<VideoCodec>,
    /// RFC 6381 编码串（例如 `avc1.640032`；MP4 / FLV 为空）
    pub codecs: String,
    /// 带宽（bit/s；MP4 / FLV 为 0）
    pub bandwidth: u64,
    /// 宽（MP4 / FLV 为 0）
    pub width: u32,
    /// 高（MP4 / FLV 为 0）
    pub height: u32,
    /// 帧率原文（例如 `"25"`、`"29.970"`；MP4 / FLV 为空）
    pub frame_rate: String,
    /// MIME 类型（例如 `video/mp4`）
    pub mime_type: String,
    /// HDR 真彩（qn 125）
    pub hdr: bool,
    /// 杜比视界（qn 126）
    pub dolby_vision: bool,
    /// 文件大小（接口给出时）
    pub size: Option<u64>,
}

/// 一条音频流。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AudioStream {
    /// 音质 `id`（杜比全景声统一为 30250，Hi-Res 无损为 30251）
    pub id: u32,
    /// 码表中的音质
    pub quality: Option<AudioQuality>,
    /// RFC 6381 编码串（例如 `mp4a.40.2`）
    pub codecs: String,
    /// 码表中的音频编码
    pub codec: Option<AudioCodec>,
    /// 带宽（bit/s）
    pub bandwidth: u64,
    /// MIME 类型（m4a 为空）
    pub mime_type: String,
    /// 杜比全景声
    pub dolby: bool,
    /// Hi-Res 无损
    pub lossless: bool,
    /// 文件大小（接口给出时）
    pub size: Option<u64>,
}

/// 一个条目的可选流。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StreamInfo {
    /// 取流对象（来源条目）
    pub target: StreamTarget,
    /// 媒体形式
    pub form: MediaForm,
    /// 可选画质，从高到低（2.x `video_quality_choice_data` 去掉"自动"）
    pub video_qualities: Vec<VideoQualityOption>,
    /// 可选音质，按 2.x 的优先顺序：Hi-Res、杜比、192K、132K、64K（2.x `audio_quality_choice_data` 去掉"自动"）
    pub audio_qualities: Vec<AudioQualityOption>,
    /// 投稿接口声明的画质与编码，从高到低；其他接口为空（2.x `declared_quality_map`）
    pub declared: Vec<DeclaredQuality>,
    /// 响应中给出的视频流（同一画质、编码只保留一条）
    pub video: Vec<VideoStream>,
    /// 响应中给出的音频流
    pub audio: Vec<AudioStream>,
    /// 时长（毫秒；接口给出时）
    pub timelength_ms: u64,
    /// 只能试看（接口的 `is_preview`）
    pub preview_only: bool,
}

/// `media.stream_options` 中一个节点的结果（P3 清单 Q4）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StreamOptions {
    /// 节点
    pub node_id: crate::ids::NodeId,
    /// 可选流；取流失败或节点不能取流时为 `None`
    pub info: Option<StreamInfo>,
    /// 失败原因
    pub error: Option<crate::error::CoreError>,
    /// 按当前配置的偏好自动选流时的预计大小（字节）：流给出 `size` 时用它，否则按码率 × 时长估算；无法估算时为 `None`
    pub estimated_bytes: Option<u64>,
}

/// 条目有哪些字幕（`media.subtitle_options`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SubtitleOption {
    /// 语言代码（`extras.subtitle_languages` 用它），例如 `zh-CN`、`ai-zh`
    pub language: String,
    /// 可读名称，例如"中文（简体）"
    pub name: String,
    /// 自动生成的字幕
    pub ai: bool,
}

/// 取流阶段实际选中的流（任务 `outcome.selected`）：前端在任务开始与完成时展示；偏好没有被满足时
/// （指定的画质不可选、指定的编码不可用、指定的音质不存在）给出提示。画质、编码、音质是码表的稳定代码，
/// 码表中没有时为接口的数字。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct SelectedStreams {
    /// 画质（例如 `1080P`；不下载视频时为 `None`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_quality: Option<String>,
    /// 编码（例如 `AVC`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    /// 宽（像素；接口给出时）
    pub width: u32,
    /// 高（像素；接口给出时）
    pub height: u32,
    /// 帧率（接口原文，例如 `29.970`；接口给出时）
    #[serde(skip_serializing_if = "String::is_empty")]
    pub frame_rate: String,
    /// 音质（例如 `192K`；不下载音频或没有音频时为 `None`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_quality: Option<String>,
    /// 主文件的扩展名（`mp4`、`mkv`、`m4a`、`mp3`、`flac`……；只下载附加内容时为 `None`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// 预计下载大小（字节；流给出 `size` 时用它，否则按码率 × 时长估算；无法估算时为 `None`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_bytes: Option<u64>,
    /// 指定了画质但不可选（此时取了最高的可选画质，与 2.x 一致）：指定的画质
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wanted_video_quality: Option<String>,
    /// 指定了编码但这一档画质没有（此时按编码优先级取了别的编码）：指定的编码
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wanted_video_codec: Option<String>,
    /// 指定了音质但不存在（此时没有音频，与 2.x 一致）：指定的音质
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wanted_audio_quality: Option<String>,
    /// 只能试看（接口的 `is_preview`：下载到的只是试看片段）
    pub preview_only: bool,
}

/// 下载哪几路流（配置 `download.streams`、`task.create` 的选项）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StreamSelection {
    /// 视频与音频
    Av,
    /// 只要视频
    VideoOnly,
    /// 只要音频
    AudioOnly,
    /// 都不要（只下载附加内容）
    None,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_from_item() {
        let base = ParsedItem {
            aid: 1,
            bvid: "BV1".into(),
            cid: 2,
            ep_id: 3,
            sid: 4,
            ..ParsedItem::default()
        };
        let with = |content: ContentKind| ParsedItem {
            content,
            ..base.clone()
        };
        assert_eq!(
            StreamTarget::from_item(&with(ContentKind::Ugc)),
            Some(StreamTarget::Ugc {
                bvid: "BV1".into(),
                cid: 2
            })
        );
        assert_eq!(
            StreamTarget::from_item(&with(ContentKind::Pgc)).map(|t| t.endpoint_id()),
            Some("S02")
        );
        assert_eq!(
            StreamTarget::from_item(&with(ContentKind::Cheese)),
            Some(StreamTarget::Pugv {
                aid: 1,
                cid: 2,
                ep_id: 3
            })
        );
        assert_eq!(
            StreamTarget::from_item(&with(ContentKind::Audio)).map(|t| t.endpoint_id()),
            Some("S04")
        );
        assert_eq!(StreamTarget::from_item(&with(ContentKind::Lesson)), None);
        let ids = LessonIds {
            course_id: 1,
            lesson_id: 2,
            item_id: 3,
            section_id: 4,
        };
        let lesson = ParsedItem {
            lesson: Some(ids),
            ..with(ContentKind::Lesson)
        };
        assert_eq!(
            StreamTarget::from_item(&lesson).map(|t| t.endpoint_id()),
            Some("S05")
        );
        let fav = ParsedItem {
            source: Some(SourceKind::Favlist),
            ..with(ContentKind::Ugc)
        };
        assert_eq!(StreamTarget::from_item(&fav), None);
        let unresolved = ParsedItem {
            unresolved: true,
            ..with(ContentKind::Ugc)
        };
        assert_eq!(StreamTarget::from_item(&unresolved), None);
        let no_cid = ParsedItem {
            cid: 0,
            ..with(ContentKind::Ugc)
        };
        assert_eq!(StreamTarget::from_item(&no_cid), None);
    }

    #[test]
    fn serde_shape() {
        let info = StreamInfo {
            target: StreamTarget::Audio { sid: 9 },
            form: MediaForm::M4a,
            video_qualities: vec![],
            audio_qualities: vec![AudioQualityOption {
                id: 30280,
                quality: Some(AudioQuality::K192),
            }],
            declared: vec![],
            video: vec![],
            audio: vec![],
            timelength_ms: 0,
            preview_only: false,
        };
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(v["target"], serde_json::json!({"api": "audio", "sid": 9}));
        assert_eq!(v["form"], "m4a");
        assert_eq!(v["audio_qualities"][0]["quality"], "192K");
        assert_eq!(serde_json::from_value::<StreamInfo>(v).unwrap(), info);
        assert_eq!(MediaForm::from_code("dash"), Some(MediaForm::Dash));
    }
}
