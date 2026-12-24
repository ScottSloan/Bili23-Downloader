//! 工具的参数。文档注释会进入 JSON Schema，由 AI 客户端读取，所以写英文（清单第 3 节）。
//!
//! 每个参数结构都拒绝未知字段：调用方写错或想指定不支持的内容（例如保存路径）时直接报错，不悄悄忽略。

use std::borrow::Cow;
use std::str::FromStr;

use bili23_domain::{
    AudioQuality, ContentKind, ItemStatus, NodeId, SessionId, SourceId, TaskId, TaskSort,
    TaskState, VideoCodec, VideoQuality, WorkSort,
};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

/// 取值是一组稳定代码的领域枚举。
pub trait Code: Copy + 'static {
    /// 全部代码。
    fn codes() -> Vec<&'static str>;
    /// 由代码解析，不区分大小写。
    fn parse(code: &str) -> Option<Self>;
}

macro_rules! codes {
    ($($ty:ty),+ $(,)?) => {$(
        impl Code for $ty {
            fn codes() -> Vec<&'static str> {
                <$ty>::ALL.iter().map(|v| v.as_str()).collect()
            }
            fn parse(code: &str) -> Option<Self> {
                <$ty>::from_code_ignore_case(code)
            }
        }
    )+};
}

codes!(
    AudioQuality,
    ContentKind,
    ItemStatus,
    TaskSort,
    TaskState,
    VideoCodec,
    VideoQuality,
    WorkSort,
);

/// 参数中的一个代码：不区分大小写，写错时报错并列出可选值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice<T>(pub T);

impl<'de, T: Code> Deserialize<'de> for Choice<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        T::parse(s.trim()).map(Self).ok_or_else(|| {
            D::Error::custom(format!(
                "unknown value `{s}`, expected one of: {}",
                T::codes().join(", ")
            ))
        })
    }
}

impl<T: Code> JsonSchema for Choice<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("Choice_{}", std::any::type_name::<T>()).into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "enum": T::codes()})
    }
}

/// 参数中的一个 ID。领域类型的解析错误是中文，这里换成英文。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id<T>(pub T);

/// 有类型前缀的 ID。
pub trait IdType: FromStr + Copy {
    /// 前缀（不含下划线）。
    const PREFIX: &'static str;
}

macro_rules! ids {
    ($($ty:ty),+ $(,)?) => {$(
        impl IdType for $ty {
            const PREFIX: &'static str = <$ty>::PREFIX;
        }
    )+};
}

ids!(SessionId, NodeId, SourceId, TaskId);

impl<'de, T: IdType> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.trim()
            .parse()
            .map(Self)
            .map_err(|_| {
                D::Error::custom(format!(
                    "`{s}` is not a valid ID, expected `{}_` followed by 32 hexadecimal digits; use the IDs returned by the other tools",
                    T::PREFIX
                ))
            })
    }
}

impl<T: IdType> JsonSchema for Id<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("Id_{}", T::PREFIX).into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type": "string", "pattern": format!("^{}_[0-9a-f]{{32}}$", T::PREFIX)})
    }
}

/// `parse_url`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParseUrl {
    /// A Bilibili link (video, bangumi, course, favorites folder, collection, user space, audio,
    /// short link), a BV/av/ep/ss ID, or share text that contains links. At most 10 links.
    pub url: String,
}

/// `get_items`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetItems {
    /// Session returned by `parse_url`.
    pub session_id: Id<SessionId>,
    /// Which items to list, as space-separated clauses that are combined with AND. Clauses: `all`,
    /// `loaded`, `target` (what the link points to), `1,3-5,8-` (item indexes), `main` (main
    /// episodes of a bangumi), `section:2` or `section:"title"`, `page:1-3`, `source:2`,
    /// `available`, `not-in-library`. Prefix a clause with `!` to exclude it. Default: `loaded`.
    #[serde(default)]
    pub select: Option<String>,
    /// Load up to this many further pages before listing, for sources whose `has_more_pages` is
    /// true. Default 0: list only what is already loaded.
    #[serde(default)]
    #[schemars(range(max = 20))]
    pub load_pages: u32,
    /// Only load further pages of this source. Default: every source in the session.
    #[serde(default)]
    pub source_id: Option<Id<SourceId>>,
    /// Skip this many matching items. Default 0.
    #[serde(default)]
    pub offset: usize,
    /// Return at most this many items. Default 50.
    #[serde(default)]
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<usize>,
}

/// `get_stream_options`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetStreamOptions {
    /// Session returned by `parse_url`.
    pub session_id: Id<SessionId>,
    /// Items to query, 1 to 4 IDs from `parse_url` or `get_items`.
    #[schemars(length(min = 1, max = 4))]
    pub item_ids: Vec<Id<NodeId>>,
    /// Also list the available subtitle languages. Default false.
    #[serde(default)]
    pub include_subtitles: bool,
}

/// 下载哪几路流。
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Streams {
    /// Video and audio
    Av,
    /// Video only
    VideoOnly,
    /// Audio only
    AudioOnly,
    /// No media, only the extras
    None,
}

/// 库中已有时怎么做。没有"覆盖"：MCP 不能覆盖已有文件（ADR-010 §4）。
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum OnExists {
    /// Do not download again
    #[default]
    Skip,
    /// Download again and keep both files
    KeepBoth,
}

/// 弹幕格式。
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
#[allow(missing_docs)]
pub enum DanmakuFormat {
    Xml,
    Json,
    Ass,
}

impl DanmakuFormat {
    /// 配置中的写法。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Ass => "ass",
        }
    }
}

/// 字幕格式。
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
#[allow(missing_docs)]
pub enum SubtitleFormat {
    Srt,
    Ass,
    Lrc,
    Txt,
    Json,
}

impl SubtitleFormat {
    /// 配置中的写法。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Ass => "ass",
            Self::Lrc => "lrc",
            Self::Txt => "txt",
            Self::Json => "json",
        }
    }
}

/// 封面格式。
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
#[allow(missing_docs)]
pub enum CoverFormat {
    Jpg,
    Png,
    Webp,
    Avif,
}

impl CoverFormat {
    /// 配置中的写法。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Avif => "avif",
        }
    }
}

/// 附加内容；没有给出的项沿用用户的设置。
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
#[schemars(inline)]
pub struct Extras {
    /// Danmaku (bullet comments) files to save. An empty list turns them off.
    pub danmaku_formats: Option<Vec<DanmakuFormat>>,
    /// Save subtitles.
    pub subtitles: Option<bool>,
    /// Subtitle file format.
    pub subtitle_format: Option<SubtitleFormat>,
    /// Only these subtitle languages, as listed by `get_stream_options`. An empty list means all.
    pub subtitle_languages: Option<Vec<String>>,
    /// Save the cover image as a file.
    pub cover: Option<bool>,
    /// Cover image format.
    pub cover_format: Option<CoverFormat>,
    /// Save an NFO file for media servers.
    pub nfo: Option<bool>,
    /// Save the metadata as a JSON file.
    pub json_metadata: Option<bool>,
    /// Embed chapters into the media file.
    pub chapters: Option<bool>,
}

/// `create_download`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDownload {
    /// Session returned by `parse_url`.
    pub session_id: Id<SessionId>,
    /// Items to download, up to 200 IDs from `parse_url` or `get_items`. A multi-part video stands
    /// for all its parts. Give either this or `select`.
    #[serde(default)]
    #[schemars(length(max = 200))]
    pub item_ids: Option<Vec<Id<NodeId>>>,
    /// Items to download as a selection expression, with the same syntax as in `get_items`. Must
    /// match at most 200 items. Give either this or `item_ids`.
    #[serde(default)]
    pub select: Option<String>,
    /// Preferred video quality. If an item does not have it, the next lower one is used. Default:
    /// the user's settings.
    #[serde(default)]
    pub video_quality: Option<Choice<VideoQuality>>,
    /// Preferred video codec. Default: the user's settings.
    #[serde(default)]
    pub video_codec: Option<Choice<VideoCodec>>,
    /// Preferred audio quality. Default: the user's settings.
    #[serde(default)]
    pub audio_quality: Option<Choice<AudioQuality>>,
    /// Which streams to download. Default: the user's settings.
    #[serde(default)]
    pub streams: Option<Streams>,
    /// Extra files to save. Anything left out follows the user's settings.
    #[serde(default)]
    pub extras: Option<Extras>,
    /// What to do with items that are already in the library. Default `skip`.
    #[serde(default)]
    pub on_exists: OnExists,
}

/// `pause_tasks`、`resume_tasks`、`cancel_tasks`、`retry_tasks`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskIds {
    /// 1 to 200 task IDs from `create_download` or `list_tasks`.
    #[schemars(length(min = 1, max = 200))]
    pub task_ids: Vec<Id<TaskId>>,
}

/// `list_tasks`
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct ListTasks {
    /// Only tasks in these states. Default: all.
    pub states: Vec<Choice<TaskState>>,
    /// Only tasks whose title contains this text.
    pub text: Option<String>,
    /// Sort key. Default `created`.
    pub sort: Option<Choice<TaskSort>>,
    /// Sort in ascending order. Default false: newest first.
    pub ascending: bool,
    /// `next_cursor` of the previous page.
    pub cursor: Option<String>,
    /// Return at most this many tasks. Default 20.
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u32>,
}

/// `get_task`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetTask {
    /// Task ID from `create_download` or `list_tasks`.
    pub task_id: Id<TaskId>,
}

/// `get_login_status`
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// `search_library`
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct SearchLibrary {
    /// Text contained in a work title, an item title or the uploader name. Default: everything.
    pub text: Option<String>,
    /// Only this kind of content.
    pub content_kind: Option<Choice<ContentKind>>,
    /// Only works that contain items in this state. `complete` means every item is complete.
    pub status: Option<Choice<ItemStatus>>,
    /// Sort key. Default `added`, newest first.
    pub sort: Option<Choice<WorkSort>>,
    /// Reverse the sort order.
    pub reverse: bool,
    /// Skip this many works. Default 0.
    pub offset: u32,
    /// Return at most this many works. Default 20.
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u32>,
}

/// `get_library_work`
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetLibraryWork {
    /// `work_id` returned by `search_library`.
    pub work_id: String,
    /// Skip this many items of the work. Default 0.
    #[serde(default)]
    pub offset: usize,
    /// Return at most this many items. Default 50.
    #[serde(default)]
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn choices_ignore_case_and_list_the_options() {
        let c: Choice<VideoQuality> = serde_json::from_value(json!("1080p60")).unwrap();
        assert_eq!(c.0.as_str(), "1080P60");
        let e = serde_json::from_value::<Choice<VideoCodec>>(json!("vp9"))
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("`vp9`") && e.contains("AVC") && e.contains("AV1"),
            "{e}"
        );
    }

    #[test]
    fn ids_report_english_errors() {
        let id = format!("ses_{}", "0".repeat(32));
        assert!(serde_json::from_value::<Id<SessionId>>(json!(id)).is_ok());
        for bad in ["ses_1", "tsk_00000000000000000000000000000000", ""] {
            let e = serde_json::from_value::<Id<SessionId>>(json!(bad))
                .unwrap_err()
                .to_string();
            assert!(e.is_ascii() && e.contains("`ses_`"), "{e}");
        }
    }
}
