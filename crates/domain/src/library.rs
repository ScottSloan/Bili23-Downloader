//! 媒体库的对外类型（设计草案 03；ADR-006 §2 `library.*`）。
//!
//! 只放 DTO：变体 profile、文件角色与状态、条目汇总状态、查询结果、查重判定的输入输出。
//! `library.db` 的表结构、状态机与检查逻辑在 `bili23-library` 中。
//! 根目录、变体、文件的 ID 是库内的整数（不对外长期承诺，只在一次会话内用于后续操作），
//! 条目用带前缀的 [`MediaItemId`]（ADR-006 §3）。

use serde::{Deserialize, Serialize};

use crate::content::{ContentKind, code_enum};
use crate::error::CoreError;
use crate::ids::{MediaItemId, TaskId};
use crate::parse::LessonIds;

code_enum! {
    /// 变体的种类（草案 03 §2 `Variant.profile.kind`）。
    VariantKind {
        /// 音视频
        Av => "av",
        /// 只有音频
        AudioOnly => "audio_only",
        /// 只有视频
        VideoOnly => "video_only",
        /// 只有附加内容（#507 的场景）
        AttachmentsOnly => "attachments_only",
    }
}

/// 变体的身份（以规范化后的形式比较）。各代码取 `bili23-domain::quality` 的稳定代码；
/// 作为"偏好"使用时（建任务时的查重第 1 检查点），`None` 表示"不限"。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VariantProfile {
    /// 种类
    pub kind: VariantKind,
    /// 画质代码
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_quality: Option<String>,
    /// 视频编码代码
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    /// 音质代码
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_quality: Option<String>,
    /// 容器（`mp4` / `mkv` / `m4a` / `mp3` / `flv`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// 是否保留了原始音视频流
    #[serde(default)]
    pub original_files: bool,
    /// 画质、编码、音质由文件内容推断（收编的文件），不是下载时选定的：分不出的档位按较低的一档记
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inferred: bool,
}

impl VariantProfile {
    /// 只有种类的 profile（其余字段未知）。
    pub const fn of_kind(kind: VariantKind) -> Self {
        Self {
            kind,
            video_quality: None,
            video_codec: None,
            audio_quality: None,
            container: None,
            original_files: false,
            inferred: false,
        }
    }

    /// 本变体是否满足 `wanted`：种类必须相同；`wanted` 中为 `None` 的字段不限；
    /// 本变体中为 `None`（未知，例如接管的文件；没有合并的变体没有容器）而 `wanted` 有值时，视为不满足；
    /// `wanted` 要原始流时，本变体也要有。
    pub fn satisfies(&self, wanted: &Self) -> bool {
        fn field(have: Option<&String>, want: Option<&String>) -> bool {
            want.is_none_or(|w| have == Some(w))
        }
        self.kind == wanted.kind
            && field(self.video_quality.as_ref(), wanted.video_quality.as_ref())
            && field(self.video_codec.as_ref(), wanted.video_codec.as_ref())
            && field(self.audio_quality.as_ref(), wanted.audio_quality.as_ref())
            && field(self.container.as_ref(), wanted.container.as_ref())
            && (self.original_files || !wanted.original_files)
    }
}

/// 文件在产物组中的角色（草案 03 §2 `FileEntry.role`）。字符串形式：`main`、`original_video`、`original_audio`、
/// `danmaku:{格式}`、`subtitle:{语言}:{格式}`、`cover`、`nfo`、`info_json`、`tvshow_nfo`、`poster`。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum FileRole {
    /// 主文件
    Main,
    /// 保留的原始视频流
    OriginalVideo,
    /// 保留的原始音频流
    OriginalAudio,
    /// 弹幕（`xml` / `json` / `ass`）
    Danmaku {
        /// 格式
        format: String,
    },
    /// 字幕
    Subtitle {
        /// 语言代码
        lang: String,
        /// 格式
        format: String,
    },
    /// 封面
    Cover,
    /// 条目 NFO
    Nfo,
    /// JSON 元数据
    InfoJson,
    /// 组级 `tvshow.nfo`
    TvshowNfo,
    /// 组级海报
    Poster,
}

impl FileRole {
    /// 是否是主文件（`Main` / `OriginalVideo` / `OriginalAudio`）。
    pub const fn is_main(&self) -> bool {
        matches!(self, Self::Main | Self::OriginalVideo | Self::OriginalAudio)
    }

    /// 是否是组级共享文件。
    pub const fn is_group_level(&self) -> bool {
        matches!(self, Self::TvshowNfo | Self::Poster)
    }

    /// "打开文件位置"的优先级（草案 03 §8 第 5 条：`Main` > 原始流 > 封面 > 其他），越小越优先。
    pub const fn reveal_rank(&self) -> u8 {
        match self {
            Self::Main => 0,
            Self::OriginalVideo | Self::OriginalAudio => 1,
            Self::Cover => 2,
            _ => 3,
        }
    }
}

crate::string_schema!(
    FileRole,
    "FileRole",
    "文件角色：`main`、`original_video`、`original_audio`、`danmaku:{格式}`、`subtitle:{语言}:{格式}`、`cover`、`nfo`、`info_json`、`tvshow_nfo`、`poster`"
);

impl From<FileRole> for String {
    fn from(r: FileRole) -> Self {
        match r {
            FileRole::Main => "main".into(),
            FileRole::OriginalVideo => "original_video".into(),
            FileRole::OriginalAudio => "original_audio".into(),
            FileRole::Danmaku { format } => format!("danmaku:{format}"),
            FileRole::Subtitle { lang, format } => format!("subtitle:{lang}:{format}"),
            FileRole::Cover => "cover".into(),
            FileRole::Nfo => "nfo".into(),
            FileRole::InfoJson => "info_json".into(),
            FileRole::TvshowNfo => "tvshow_nfo".into(),
            FileRole::Poster => "poster".into(),
        }
    }
}

impl TryFrom<String> for FileRole {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        let parts: Vec<&str> = s.split(':').collect();
        Ok(match parts.as_slice() {
            ["main"] => Self::Main,
            ["original_video"] => Self::OriginalVideo,
            ["original_audio"] => Self::OriginalAudio,
            ["danmaku", f] if !f.is_empty() => Self::Danmaku {
                format: (*f).into(),
            },
            ["subtitle", l, f] if !l.is_empty() && !f.is_empty() => Self::Subtitle {
                lang: (*l).into(),
                format: (*f).into(),
            },
            ["cover"] => Self::Cover,
            ["nfo"] => Self::Nfo,
            ["info_json"] => Self::InfoJson,
            ["tvshow_nfo"] => Self::TvshowNfo,
            ["poster"] => Self::Poster,
            _ => return Err(format!("unknown file role `{s}`")),
        })
    }
}

impl std::fmt::Display for FileRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from(self.clone()))
    }
}

code_enum! {
    /// 文件状态（草案 03 §3）。
    FileState {
        /// 存在，且与记录一致
        Present => "present",
        /// 存在，但大小或修改时间不同，且快速哈希也不同
        Changed => "changed",
        /// 根目录可达，但文件不存在
        Missing => "missing",
        /// 根目录或所在卷不可达（不算缺失）
        Unreachable => "unreachable",
        /// 未检查
        Unknown => "unknown",
    }
}

code_enum! {
    /// 条目与变体的汇总状态（草案 03 §3）。
    ItemStatus {
        /// 某个变体的主文件（`attachments_only` 为附加文件）全部存在
        Complete => "complete",
        /// 有主文件或附加文件缺失
        Partial => "partial",
        /// 所有变体的主文件都缺失
        Missing => "missing",
        /// 全部文件都位于不可达的根目录下
        Unreachable => "unreachable",
    }
}

/// 一个文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileView {
    /// 文件 ID（库内）
    pub file_id: i64,
    /// 根目录 ID
    pub root_id: i64,
    /// 相对根目录的路径（`/` 分隔）
    pub rel_path: String,
    /// 由根目录当前路径拼出的完整路径
    pub path: String,
    /// 角色
    pub role: FileRole,
    /// 大小
    pub size: u64,
    /// 状态
    pub state: FileState,
    /// 上次检查的时间（Unix 毫秒）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at_ms: Option<i64>,
}

/// 一个变体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VariantView {
    /// 变体 ID（库内）
    pub variant_id: i64,
    /// profile
    pub profile: VariantProfile,
    /// 产生它的任务（接管的文件没有）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// 完成时间（Unix 毫秒）
    pub completed_at_ms: i64,
    /// 已嵌入主文件的内容（`cover`、`subtitle:zh-CN`、`chapters`……），不作为独立文件登记
    pub embedded: Vec<String>,
    /// 汇总状态
    pub status: ItemStatus,
    /// 文件
    pub files: Vec<FileView>,
}

code_enum! {
    /// 视频的动态范围。
    DynamicRange {
        /// 标准动态范围
        Sdr => "sdr",
        /// HDR10（PQ）
        Hdr10 => "hdr10",
        /// HLG
        Hlg => "hlg",
        /// 杜比视界
        DolbyVision => "dolby_vision",
    }
}

/// 媒体信息中的视频流。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoTrack {
    /// 编码（ffprobe 的名字：`h264`、`hevc`、`av1`……）
    pub codec: String,
    /// 编码档次（`High`、`Main 10`……），未知时为空
    pub profile: String,
    /// 宽
    pub width: u32,
    /// 高
    pub height: u32,
    /// 帧率，未知时为 0
    pub frame_rate: f64,
    /// 位深，未知时为 0
    pub bit_depth: u32,
    /// 动态范围
    pub dynamic_range: DynamicRange,
    /// 码率（bit/s），未知时为 0
    pub bit_rate: u64,
}

/// 媒体信息中的音频流。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AudioTrack {
    /// 编码（`aac`、`flac`、`eac3`、`mp3`……）
    pub codec: String,
    /// 杜比全景声
    pub atmos: bool,
    /// 声道数
    pub channels: u32,
    /// 采样率
    pub sample_rate: u32,
    /// 码率（bit/s），未知时为 0
    pub bit_rate: u64,
    /// 语言，未知时为空
    pub language: String,
    /// 标题，没有时为空
    pub title: String,
}

/// 内嵌的字幕（含弹幕轨）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SubtitleTrackInfo {
    /// 格式（`ass`、`subrip`……）
    pub codec: String,
    /// 语言，未知时为空
    pub language: String,
    /// 标题，没有时为空
    pub title: String,
}

/// 一个主文件的媒体信息（`library.media_info`），由 ffprobe 读出。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct MediaInfo {
    /// 文件可能损坏：读不出内容，或者内容比标明的时长短很多
    pub damaged: bool,
    /// 容器（ffprobe 的名字）
    pub format: String,
    /// 时长（毫秒），未知时为 0
    pub duration_ms: u64,
    /// 总码率（bit/s），未知时为 0
    pub bit_rate: u64,
    /// 视频流
    pub video: Vec<VideoTrack>,
    /// 音频流
    pub audio: Vec<AudioTrack>,
    /// 内嵌字幕
    pub subtitles: Vec<SubtitleTrackInfo>,
    /// 章节数
    pub chapters: u32,
    /// 内嵌封面
    pub has_cover: bool,
    /// 文件里记的来源键（3.x 的产物才有）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
}

/// `library.media_info` 的一项：读到了信息，或者说明为什么读不到。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MediaInfoEntry {
    /// 文件
    pub file_id: i64,
    /// 媒体信息
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<MediaInfo>,
    /// 读不到的原因（文件不在、没有 ffprobe……）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreError>,
}

/// 刷新元数据时没有成功的一个条目：原有的信息保持不变。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RefreshProblem {
    /// 条目
    pub item_id: MediaItemId,
    /// 标题
    pub title: String,
    /// 原因：稿件已失效（`RES_NOT_FOUND`）、不支持刷新（`PARSE_UNSUPPORTED`）、需要登录……
    pub error: CoreError,
}

/// `library.refresh` 的结果（`operation.finished` 的 `result`）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RefreshReport {
    /// 范围内的条目数
    pub total: u32,
    /// 已更新的条目数
    pub refreshed: u32,
    /// 没有成功的条目数
    pub failed: u32,
    /// 没有成功的条目（最多列出 200 个）
    pub problems: Vec<RefreshProblem>,
    /// 内容有变化、已经重写的 NFO 与 JSON 文件数
    pub files_written: u32,
    /// 跳过的 NFO 与 JSON：被改过，或者不是本程序写的（完整路径，最多列出 200 个）
    pub files_skipped: Vec<String>,
    /// 没能写入的 NFO 与 JSON（最多列出 200 个；`context.path` 是完整路径）
    pub files_failed: Vec<CoreError>,
    /// 提前停下的原因：触发风控、连不上网络、磁盘已满。已经完成的保留
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<CoreError>,
    /// 用户取消。已经完成的保留
    pub cancelled: bool,
}

/// `library.lookup` 的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LookupEntry {
    /// 查询的来源键
    pub source_key: String,
    /// 库中的条目（没有时为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<MediaItemId>,
    /// 汇总状态（没有条目时为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ItemStatus>,
    /// 各变体的摘要（不含文件列表）
    pub variants: Vec<VariantSummary>,
    /// 稿件级的键（`bili:ugc:{aid}`）：库中已完整下载的分P数（"已下载 3/5 个分P"，草案 03 §6.3）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts_complete: Option<u32>,
}

/// 变体摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VariantSummary {
    /// 变体 ID
    pub variant_id: i64,
    /// profile
    pub profile: VariantProfile,
    /// 汇总状态
    pub status: ItemStatus,
}

/// `library.item` 的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ItemDetail {
    /// 条目 ID
    pub item_id: MediaItemId,
    /// 所属作品的 ID（`library.work` 的参数）；不属于任何组时就是条目自己
    #[serde(default)]
    pub work_id: String,
    /// 来源键
    pub source_key: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 标题快照
    pub title: String,
    /// 首次登记时间（Unix 毫秒）
    pub first_added_at_ms: i64,
    /// 汇总状态
    pub status: ItemStatus,
    /// 变体
    pub variants: Vec<VariantView>,
    /// 关联到条目所在组的共享文件（`tvshow.nfo`、海报）
    pub group_files: Vec<FileView>,
    /// 元数据快照；没有记录时各字段都是未知
    #[serde(default)]
    pub meta: MediaMeta,
}

/// 根目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RootView {
    /// 根目录 ID
    pub root_id: i64,
    /// 当前路径
    pub path: String,
    /// 用户给的名字
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 上次检查时能不能访问；还没有检查过时为空
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reachable: Option<bool>,
    /// 上次确认可达的时间（Unix 毫秒）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reachable_at_ms: Option<i64>,
    /// 之前用过的路径（可以撤销）
    pub path_history: Vec<String>,
    /// 其下登记的文件数
    pub file_count: u64,
    /// 文件夹不能访问，但它所在的磁盘接在别的位置（换了盘符）：文件夹现在的路径，可以直接用来重新指定位置
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<String>,
}

/// `library.list` 的查询。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct LibraryListQuery {
    /// 标题包含的文字
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 内容类型
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_kind: Option<ContentKind>,
    /// 上一页的游标
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// 每页条数（1～1000）
    pub limit: u32,
}

impl Default for LibraryListQuery {
    fn default() -> Self {
        Self {
            text: None,
            content_kind: None,
            after: None,
            limit: 100,
        }
    }
}

/// `library.list` 的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LibraryListItem {
    /// 条目 ID
    pub item_id: MediaItemId,
    /// 来源键
    pub source_key: String,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 标题
    pub title: String,
    /// 首次登记时间
    pub first_added_at_ms: i64,
    /// 汇总状态
    pub status: ItemStatus,
    /// 变体数
    pub variant_count: u32,
    /// 封面地址，未知时为空
    #[serde(default)]
    pub cover: String,
    /// UP 主，未知时为空
    #[serde(default)]
    pub uploader: String,
    /// 发布时间（Unix 秒），未知时为 0
    #[serde(default)]
    pub pubtime: i64,
    /// 时长（秒），未知时为 0
    #[serde(default)]
    pub duration: u64,
    /// 作品内的序号，未知时为 0
    #[serde(default)]
    pub sort_no: u64,
    /// 所属的多P稿件的标题（条目是其中一个分P时）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_title: Option<String>,
}

/// `library.list` 的一页。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LibraryPage {
    /// 条目
    pub items: Vec<LibraryListItem>,
    /// 下一页的游标
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// 条目与作品共用的元数据快照（草案 03 §2 `meta_ref`，L2）。文字为空、数字为 0 都表示未知。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct MediaMeta {
    /// 封面地址（番剧、课程的作品级为竖版海报，其余为横版封面）
    pub cover: String,
    /// UP 主
    pub uploader: String,
    /// UP 主 uid
    pub uploader_uid: u64,
    /// 简介
    pub description: String,
    /// 发布时间（Unix 秒）
    pub pubtime: i64,
    /// 时长（秒）
    pub duration: u64,
    /// 作品内的序号：番剧、课程的集号，多P稿件的分P号
    pub sort_no: u64,
    /// 页面地址
    pub url: String,
    /// 标签、番剧的风格
    pub tags: Vec<String>,
    /// 会员购课程的定位信息（来源键里没有 `lesson_id`、`item_id`，刷新元数据时要用）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lesson: Option<LessonIds>,
}

impl MediaMeta {
    /// 用较新的快照补充：新快照中已知的字段覆盖旧值，未知的保留旧值。
    #[must_use]
    pub fn updated_with(mut self, newer: Self) -> Self {
        fn text(old: &mut String, new: String) {
            if !new.is_empty() {
                *old = new;
            }
        }
        text(&mut self.cover, newer.cover);
        text(&mut self.uploader, newer.uploader);
        text(&mut self.description, newer.description);
        text(&mut self.url, newer.url);
        for (old, new) in [
            (&mut self.uploader_uid, newer.uploader_uid),
            (&mut self.duration, newer.duration),
            (&mut self.sort_no, newer.sort_no),
        ] {
            if new != 0 {
                *old = new;
            }
        }
        if newer.pubtime != 0 {
            self.pubtime = newer.pubtime;
        }
        if !newer.tags.is_empty() {
            self.tags = newer.tags;
        }
        self.lesson = newer.lesson.or(self.lesson);
        self
    }
}

code_enum! {
    /// 作品的种类：媒体库的海报墙一部作品显示为一张海报。
    WorkKind {
        /// 番剧的一季
        Season => "season",
        /// 投稿的合集
        Collection => "collection",
        /// 多P稿件
        Archive => "archive",
        /// 课程（课堂、会员购）
        Course => "course",
        /// 不属于任何组的单个条目
        Single => "single",
    }
}

impl WorkKind {
    /// 由组键（草案 03 §2）判断。
    pub fn of_group_key(key: &str) -> Option<Self> {
        [
            ("bili:pgc:season:", Self::Season),
            ("bili:ugc:collection:", Self::Collection),
            ("bili:ugc:archive:", Self::Archive),
            ("bili:cheese:season:", Self::Course),
            ("bili:lesson:course:", Self::Course),
        ]
        .into_iter()
        .find_map(|(prefix, kind)| key.starts_with(prefix).then_some(kind))
    }
}

code_enum! {
    /// 作品的排序依据。
    WorkSort {
        /// 最近加入的时间
        Added => "added",
        /// 标题
        Title => "title",
        /// UP 主（同一 UP 主的按最近加入排）
        Uploader => "uploader",
        /// 发布时间
        Pubtime => "pubtime",
    }
}

/// `library.works` 的查询。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct LibraryWorksQuery {
    /// 作品标题、条目标题或 UP 主包含的文字，不区分大小写
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 内容类型
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_kind: Option<ContentKind>,
    /// 只要含有这种状态的条目的作品；`complete` 表示全部条目都完整
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ItemStatus>,
    /// 不归并为作品，每个条目各成一项
    pub flat: bool,
    /// 排序依据
    pub sort: WorkSort,
    /// 反向排序。默认方向：时间从新到旧，文字按字典序
    pub reverse: bool,
    /// 跳过前几项
    pub offset: u32,
    /// 最多返回几项（1～1000）
    pub limit: u32,
}

impl Default for LibraryWorksQuery {
    fn default() -> Self {
        Self {
            text: None,
            content_kind: None,
            status: None,
            flat: false,
            sort: WorkSort::Added,
            reverse: false,
            offset: 0,
            limit: 100,
        }
    }
}

/// 一部作品。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LibraryWork {
    /// 作品 ID：组为 `g:{组 ID}`，单个条目为 `i:{条目 ID}`；只用于后续操作，不长期承诺
    pub work_id: String,
    /// 种类
    pub kind: WorkKind,
    /// 内容类型
    pub content_kind: ContentKind,
    /// 标题
    pub title: String,
    /// 封面地址，未知时为空
    pub cover: String,
    /// UP 主，未知时为空
    pub uploader: String,
    /// UP 主 uid，未知时为 0
    pub uploader_uid: u64,
    /// 发布时间（Unix 秒），未知时为 0
    pub pubtime: i64,
    /// 库中的条目数
    pub item_count: u32,
    /// 其中部分下载的条目数
    pub partial_count: u32,
    /// 其中文件缺失的条目数
    pub missing_count: u32,
    /// 其中无法访问的条目数
    pub unreachable_count: u32,
    /// 汇总状态：各条目状态相同时就是它，否则为 `partial`
    pub status: ItemStatus,
    /// 最近一个条目加入的时间
    pub last_added_at_ms: i64,
    /// 单个条目时，条目的 ID
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<MediaItemId>,
}

/// 各状态的作品数（按当前的文字、类型条件，不受状态条件影响），筛选菜单用。
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct WorkCounts {
    /// 全部
    pub all: u32,
    /// 全部条目都完整的
    pub complete: u32,
    /// 含有部分下载的条目的
    pub partial: u32,
    /// 含有文件缺失的条目的
    pub missing: u32,
    /// 含有无法访问的条目的
    pub unreachable: u32,
}

/// `library.works` 的一页。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LibraryWorksPage {
    /// 作品
    pub works: Vec<LibraryWork>,
    /// 符合条件的作品总数
    pub total: u32,
    /// 库中的条目总数（不受条件影响）
    pub library_items: u32,
    /// 各状态的作品数
    pub counts: WorkCounts,
}

/// 选中的作品（`library.select`）：换成其中的全部条目，用于批量检查、刷新、移除。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "select", rename_all = "snake_case")]
pub enum WorkSelection {
    /// 若干作品
    Works {
        /// 作品
        work_ids: Vec<String>,
    },
    /// 符合条件的全部作品（忽略查询中的 `offset` 与 `limit`）
    Query {
        /// 查询条件
        query: LibraryWorksQuery,
    },
}

/// 作品详情（`library.work`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LibraryWorkDetail {
    /// 作品
    pub work: LibraryWork,
    /// 作品级的元数据
    pub meta: MediaMeta,
    /// 条目，按作品内的顺序
    pub items: Vec<LibraryListItem>,
    /// 作品共用的文件（`tvshow.nfo`、海报）
    pub files: Vec<FileView>,
}

/// 检查的范围。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum CheckScope {
    /// 若干条目
    Items {
        /// 条目
        item_ids: Vec<MediaItemId>,
    },
    /// 一个根目录
    Root {
        /// 根目录
        root_id: i64,
    },
    /// 全部
    All,
}

/// 重定位的抽样验证报告（草案 03 §5.3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RelocateReport {
    /// 根目录
    pub root_id: i64,
    /// 新路径
    pub new_path: String,
    /// 抽样数
    pub sampled: u32,
    /// 在新路径下找到且大小、快速哈希一致的数量
    pub matched: u32,
    /// 是否达到阈值（默认 90%）
    pub passed: bool,
    /// 不一致的相对路径（最多 20 条）
    pub mismatches: Vec<String>,
}

code_enum! {
    /// 删除记录时如何处理文件（草案 03 §8）。
    RemoveFiles {
        /// 只删记录（默认）
        None => "none",
        /// 移入回收站
        Trash => "trash",
        /// 永久删除（需要用户另外选择）
        Permanent => "permanent",
    }
}

code_enum! {
    /// 查重命中的情形（草案 03 §6.2）。
    DedupCase {
        /// 库中没有这个条目，或者条目没有任何变体
        NotInLibrary => "not_in_library",
        /// 已有相同变体，且文件存在
        SameVariantPresent => "same_variant_present",
        /// 只有其他变体
        OtherVariant => "other_variant",
        /// 曾经下载过（相同变体），但文件缺失
        Missing => "missing",
        /// 相同变体的文件位于不可达的根目录
        Unreachable => "unreachable",
    }
}

code_enum! {
    /// 查重之后怎么做（草案 03 §6.2 的"策略"）。
    DedupAction {
        /// 直接下载
        Proceed => "proceed",
        /// 跳过（任务标记为"已存在，已跳过"）
        Skip => "skip",
        /// 询问用户（任务进入 `awaiting_decision`）
        Ask => "ask",
        /// 仍然下载，作为新的一份（按产物组规则改名，不覆盖）
        DownloadAnyway => "download_anyway",
        /// 下载为新变体
        NewVariant => "new_variant",
        /// 替换：新变体完成后可以把旧变体移入回收站
        Replace => "replace",
        /// 覆盖：先把旧文件移入回收站再写入
        Overwrite => "overwrite",
        /// 先查找移动过的文件
        FindFirst => "find_first",
    }
}

/// 各命中情形的默认策略（草案 03 §11，【已定】）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct DedupPolicy {
    /// 相同变体已存在时
    pub same_variant: DedupAction,
    /// 已有其他变体时
    pub other_variant: DedupAction,
    /// 文件缺失时
    pub missing: DedupAction,
    /// 文件位于不可达根目录时
    pub unreachable: DedupAction,
}

impl Default for DedupPolicy {
    fn default() -> Self {
        Self {
            same_variant: DedupAction::Ask,
            other_variant: DedupAction::Ask,
            missing: DedupAction::Proceed,
            unreachable: DedupAction::Ask,
        }
    }
}

/// 一种查重情形可以怎么处理：设置界面与查重问题的选项由它生成。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DedupChoice {
    /// 情形
    pub case: DedupCase,
    /// 对应的配置键 `library.dedup.<key>`
    pub key: String,
    /// 允许的动作，按显示顺序
    pub actions: Vec<DedupAction>,
}

impl DedupCase {
    /// 这种情形下可以选的动作（配置、`--on-exists` 与 `task.resolve_conflicts` 的回答都按它校验，草案 03 §6.2）。
    pub const fn allowed_actions(self) -> &'static [DedupAction] {
        use DedupAction as A;
        match self {
            Self::NotInLibrary => &[A::Proceed],
            Self::SameVariantPresent => &[A::Ask, A::Skip, A::DownloadAnyway, A::Overwrite],
            Self::OtherVariant => &[A::Ask, A::Skip, A::NewVariant, A::Replace],
            Self::Missing => &[A::Proceed, A::Skip, A::FindFirst],
            Self::Unreachable => &[A::Ask, A::Skip, A::DownloadAnyway],
        }
    }

    /// 对应的配置键 `library.dedup.<键>`；不可配置的情形为 `None`。
    pub const fn config_key(self) -> Option<&'static str> {
        match self {
            Self::NotInLibrary => None,
            Self::SameVariantPresent => Some("same_variant"),
            Self::OtherVariant => Some("other_variant"),
            Self::Missing => Some("missing"),
            Self::Unreachable => Some("unreachable"),
        }
    }

    /// 可以配置策略的各种情形与允许的动作（`library.dedup_cases`）。
    pub fn choices() -> Vec<DedupChoice> {
        Self::ALL
            .iter()
            .filter_map(|c| {
                Some(DedupChoice {
                    case: *c,
                    key: c.config_key()?.to_owned(),
                    actions: c.allowed_actions().to_vec(),
                })
            })
            .collect()
    }

    /// `action` 是否可以用于这种情形。
    pub fn allows(self, action: DedupAction) -> bool {
        self.allowed_actions().contains(&action)
    }
}

impl DedupPolicy {
    /// 校验各情形的取值；不合法时返回 `(配置键的末段, 取值)`。
    ///
    /// # Errors
    ///
    /// 某个情形配置了它不允许的动作（例如"已有其他变体时"配置为 `overwrite`）。
    pub fn validate(&self) -> Result<(), (&'static str, DedupAction)> {
        let pairs = [
            (
                "same_variant",
                DedupCase::SameVariantPresent,
                self.same_variant,
            ),
            ("other_variant", DedupCase::OtherVariant, self.other_variant),
            ("missing", DedupCase::Missing, self.missing),
            ("unreachable", DedupCase::Unreachable, self.unreachable),
        ];
        for (key, case, action) in pairs {
            if !case.allows(action) {
                return Err((key, action));
            }
        }
        Ok(())
    }

    /// CLI `--on-exists` 的取值：表达"跳过 / 两份都留 / 用新的替换旧的"三种意图，套用到会询问的各个情形
    /// （P4 清单 Q5）。`download_anyway` 与 `new_variant` 都是"两份都留"，`overwrite` 与 `replace` 都是"用新的替换旧的"；
    /// 某种情形不允许该动作时取同一意图下它允许的那个（文件位于不可达根目录时无法替换，按"两份都留"）。
    /// "文件缺失时"不受影响。`proceed`、`ask`、`find_first` 不是合法的 `--on-exists` 取值，返回 `None`。
    pub fn on_exists(self, action: DedupAction) -> Option<Self> {
        use DedupAction as A;
        let (same, other, unreachable) = match action {
            A::Skip => (A::Skip, A::Skip, A::Skip),
            A::DownloadAnyway | A::NewVariant => {
                (A::DownloadAnyway, A::NewVariant, A::DownloadAnyway)
            }
            A::Overwrite | A::Replace => (A::Overwrite, A::Replace, A::DownloadAnyway),
            A::Proceed | A::Ask | A::FindFirst => return None,
        };
        Some(Self {
            same_variant: same,
            other_variant: other,
            unreachable,
            ..self
        })
    }
}

/// `library.find_moved` 的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FindMovedReport {
    /// 找回的文件：文件 ID 与新路径
    pub found: Vec<(i64, String)>,
    /// 仍然缺失的文件数
    pub still_missing: u32,
}

/// `library.remove_records` 的结果。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RemoveReport {
    /// 删除了记录的条目
    pub removed: Vec<MediaItemId>,
    /// 删除（或移入回收站）的文件
    pub deleted_files: Vec<String>,
    /// 因为还被其他条目或组使用而保留的共享文件
    pub kept_shared: Vec<String>,
    /// 没有移除的条目与原因：所在的文件夹没有接入、文件与登记时不一致、删除文件失败（记录都保留），
    /// 或者条目已经不在库中
    pub failed: Vec<(MediaItemId, CoreError)>,
}

/// 移除之前的统计（`library.remove_preview`）：让用户在确认之前看到会涉及多少内容。
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct RemovePreview {
    /// 涉及的作品数
    pub works: u32,
    /// 条目数
    pub items: u32,
    /// 只属于这些条目的文件数（连同文件一起移除时会处理的）
    pub files: u32,
    /// 其中没有发现问题的文件数（按最近一次检查）
    pub files_intact: u32,
}

/// 打开文件位置的对象（`library.reveal` 的参数）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum RevealTarget {
    /// 条目：按角色优先级选出第一个存在的文件
    Item {
        /// 条目
        item_id: MediaItemId,
    },
    /// 一个文件
    File {
        /// 文件
        file_id: i64,
    },
}

/// 打开文件位置的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RevealOutcome {
    /// 选中了文件
    Revealed {
        /// 文件路径
        path: String,
    },
    /// 文件都不在了，打开了所在目录
    OpenedDir {
        /// 目录
        path: String,
    },
}

/// `library.adopt` 的结果（`operation.finished` 的 `result`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AdoptReport {
    /// 新登记的组（变体）数
    pub registered: u32,
    /// 已经在库中的（跳过）
    pub already_known: u32,
    /// 只确定到稿件、分P未确定的
    pub part_unresolved: u32,
    /// 识别不了的
    pub unrecognized: u32,
    /// 新登记的主文件中可能损坏的（完整路径）
    #[serde(default)]
    pub damaged: Vec<String>,
    /// 中途取消：已经读完的照常登记，其余的没有处理
    #[serde(default)]
    pub cancelled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_roundtrip() {
        let roles = [
            FileRole::Main,
            FileRole::OriginalVideo,
            FileRole::OriginalAudio,
            FileRole::Danmaku {
                format: "ass".into(),
            },
            FileRole::Subtitle {
                lang: "zh-CN".into(),
                format: "srt".into(),
            },
            FileRole::Cover,
            FileRole::Nfo,
            FileRole::InfoJson,
            FileRole::TvshowNfo,
            FileRole::Poster,
        ];
        for r in roles {
            let s = String::from(r.clone());
            assert_eq!(FileRole::try_from(s.clone()).unwrap(), r);
            assert_eq!(r.to_string(), s);
            let v = serde_json::to_value(&r).unwrap();
            assert_eq!(serde_json::from_value::<FileRole>(v).unwrap(), r);
        }
        assert!(FileRole::try_from("danmaku:".to_owned()).is_err());
        assert!(FileRole::try_from("x".to_owned()).is_err());
        assert!(FileRole::Main.is_main() && !FileRole::Cover.is_main());
        assert!(FileRole::Poster.is_group_level());
        assert!(FileRole::Main.reveal_rank() < FileRole::OriginalAudio.reveal_rank());
        assert!(FileRole::OriginalAudio.reveal_rank() < FileRole::Cover.reveal_rank());
        assert!(FileRole::Cover.reveal_rank() < FileRole::Nfo.reveal_rank());
    }

    #[test]
    fn profile_matching() {
        let have = VariantProfile {
            video_quality: Some("1080p".into()),
            video_codec: Some("avc".into()),
            container: Some("mp4".into()),
            ..VariantProfile::of_kind(VariantKind::Av)
        };
        assert!(have.satisfies(&VariantProfile::of_kind(VariantKind::Av)));
        assert!(!have.satisfies(&VariantProfile::of_kind(VariantKind::AudioOnly)));
        let want = VariantProfile {
            video_quality: Some("1080p".into()),
            ..VariantProfile::of_kind(VariantKind::Av)
        };
        assert!(have.satisfies(&want));
        let want4k = VariantProfile {
            video_quality: Some("4k".into()),
            ..want
        };
        assert!(!have.satisfies(&want4k));
        let unknown = VariantProfile::of_kind(VariantKind::Av);
        assert!(!unknown.satisfies(&want4k));
        assert_eq!(DedupPolicy::default().missing, DedupAction::Proceed);
    }

    #[test]
    fn dedup_allowed_validate_and_on_exists() {
        use DedupAction as A;
        assert!(DedupPolicy::default().validate().is_ok());
        for case in DedupCase::ALL {
            for a in case.allowed_actions() {
                assert!(case.allows(*a));
            }
        }
        // 每种可配置的情形都对应 `DedupPolicy` 的一个字段
        let policy = serde_json::to_value(DedupPolicy::default()).unwrap();
        let keys: Vec<_> = DedupCase::choices().into_iter().map(|c| c.key).collect();
        assert_eq!(keys.len(), policy.as_object().unwrap().len());
        assert!(keys.iter().all(|k| policy.get(k).is_some()));
        let bad = DedupPolicy {
            other_variant: A::Overwrite,
            ..DedupPolicy::default()
        };
        assert_eq!(bad.validate(), Err(("other_variant", A::Overwrite)));
        let p = DedupPolicy::default();
        let keep = p.on_exists(A::NewVariant).unwrap();
        assert_eq!(
            (
                keep.same_variant,
                keep.other_variant,
                keep.unreachable,
                keep.missing
            ),
            (
                A::DownloadAnyway,
                A::NewVariant,
                A::DownloadAnyway,
                A::Proceed
            )
        );
        let repl = p.on_exists(A::Overwrite).unwrap();
        assert_eq!(
            (repl.same_variant, repl.other_variant, repl.unreachable),
            (A::Overwrite, A::Replace, A::DownloadAnyway)
        );
        assert_eq!(p.on_exists(A::Skip).unwrap().other_variant, A::Skip);
        for a in [A::Proceed, A::Ask, A::FindFirst] {
            assert!(p.on_exists(a).is_none());
        }
        for a in [
            A::Skip,
            A::DownloadAnyway,
            A::NewVariant,
            A::Replace,
            A::Overwrite,
        ] {
            assert!(p.on_exists(a).unwrap().validate().is_ok(), "{a}");
        }
    }
}
