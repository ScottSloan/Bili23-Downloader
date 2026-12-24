//! 工具的返回值。只给出 AI 客户端用得到的字段；文档注释会进入 JSON Schema，所以写英文。
//!
//! 不返回：登录账号的 UID 与头像、播放地址、内部的错误参数以外的诊断信息（ADR-010 §4）。

use bili23_app::App;
use bili23_app::handoff::GUI_PROGRAM;
use bili23_domain::{
    CoreError, FileView, LibraryListItem, LibraryWork, NodeKind, NodeView, SourceState,
    SourceSummary, StreamOptions, SubtitleOption, TaskState, TaskSummary, VariantView,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

/// 去掉空字符串。
fn text(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// 去掉表示"未知"的 0。
fn known(n: u64) -> Option<u64> {
    (n > 0).then_some(n)
}

/// 错误。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ErrorView {
    /// Stable error code, for example `AUTH_REQUIRED`.
    pub code: String,
    /// What went wrong.
    pub message: String,
    /// Whether trying again later may help.
    pub retryable: bool,
    /// Structured details.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub details: Map<String, Value>,
    /// What to do about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl From<&CoreError> for ErrorView {
    fn from(e: &CoreError) -> Self {
        Self {
            code: e.code.to_string(),
            message: e.dev_message.clone(),
            retryable: e.retryable,
            details: e.context.clone(),
            hint: hint(e).map(str::to_owned),
        }
    }
}

/// 常见错误的处理办法。
fn hint(e: &CoreError) -> Option<&'static str> {
    use bili23_domain::ErrorCode as C;
    if e.context.get("reason").and_then(Value::as_str) == Some("link_kind_denied") {
        return Some(
            "Reading watch history and watch later is turned off. Only the user can allow it, in the settings of Bili23 Downloader (mcp.allow_history).",
        );
    }
    if e.code == C::IoEngineBusy
        && e.context.get("program").and_then(Value::as_str) == Some(GUI_PROGRAM)
    {
        return Some(
            "The Bili23 Downloader window is open and manages the downloads, but it does not accept requests from AI clients. Ask the user to turn on the AI assistant (MCP) switch in its settings and check the status shown there, or to close the window. Parsing and queries still work.",
        );
    }
    Some(match e.code {
        C::AuthRequired | C::AuthExpired => {
            "Ask the user to log in with Bili23 Downloader. There is no tool for logging in."
        }
        C::AuthPermission | C::ResVipOnly | C::ResPaidOnly | C::ResRegionLocked => {
            "The logged-in account cannot play this content on the website, so it cannot be downloaded."
        }
        C::Risk412 | C::Risk352 | C::Risk509 | C::RiskCaptchaRequired => {
            "Bilibili is limiting requests. Stop sending requests and tell the user; retrying soon makes it worse."
        }
        C::IoEngineBusy => {
            "Another Bili23 Downloader process is managing the downloads. Ask the user to use or close that one first. Parsing and queries still work."
        }
        C::MediaFfmpegMissing => "FFmpeg was not found. Ask the user to install it.",
        C::ArgInvalidUrl => "Pass a Bilibili link or an ID such as BV1xxxxxxxxx.",
        _ => return None,
    })
}

/// 一个来源。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SourceView {
    /// Source ID, for `get_items`.
    pub source_id: String,
    /// The link this source came from.
    pub input: String,
    /// Title of the video, season, folder and so on.
    pub title: String,
    /// Kind of link: `video`, `bangumi`, `cheese`, `list`, `favlist`, `space` and so on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Uploader of the source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// `pending`, `loading`, `loaded`, `failed` or `paused` (by risk control).
    pub state: String,
    /// Why the source failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorView>,
    /// Number of items loaded so far.
    pub loaded_items: u64,
    /// Number of items in total, when Bilibili reports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_items: Option<u64>,
    /// There are further pages; load them with `load_pages` of `get_items`.
    pub has_more_pages: bool,
    /// An interactive video. Its branches can only be explored in the application window.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub interactive_video: bool,
}

impl From<&SourceSummary> for SourceView {
    fn from(s: &SourceSummary) -> Self {
        Self {
            source_id: s.source_id.to_string(),
            input: s.input.clone(),
            title: s.title.clone(),
            kind: s.link_kind.map(|k| k.to_string()),
            uploader: s.uploader.as_deref().and_then(text),
            state: s.state.to_string(),
            error: s.error.as_ref().map(ErrorView::from),
            loaded_items: s.item_count,
            total_items: s.total_items,
            has_more_pages: s.state != SourceState::Failed && !s.exhausted,
            interactive_video: s.interactive.is_some(),
        }
    }
}

/// 一个条目。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ItemView {
    /// Item ID, valid while the session is open.
    pub item_id: String,
    /// Position within its source, starting at 1. Use it in selection expressions.
    pub index: u64,
    /// Title.
    pub title: String,
    /// Title of the group the item belongs to (section, collection or multi-part video).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Duration in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
    /// Date of publication, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// Uploader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// Page address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Badge shown by Bilibili, in Chinese.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// `allowed`, `restricted` (the account may lack permission) or `invalid` (taken down).
    pub access: String,
    /// The parts of this video are not known yet. They are looked up when you use the item.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unexpanded: bool,
    /// State in the library when it was downloaded before: `complete`, `partial`, `missing` or
    /// `unreachable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_status: Option<String>,
    /// Unfinished download task of this item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// State of that task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_state: Option<String>,
}

impl ItemView {
    /// 由节点生成；`parent` 是它的上级分组。分组节点返回 `None`。
    pub fn new(app: &App, n: &NodeView, parent: Option<&NodeView>) -> Option<Self> {
        let it = n.item.as_ref()?;
        Some(Self {
            item_id: n.node_id.to_string(),
            index: it.item.order,
            title: n.title.clone(),
            group: parent
                .filter(|p| p.kind != NodeKind::Root)
                .and_then(|p| text(&p.title)),
            duration_secs: known(it.item.duration),
            published: app.display_date(it.item.pubtime),
            uploader: it.item.uploader.as_ref().and_then(|u| text(&u.name)),
            url: text(&it.item.url),
            badge: text(&it.item.badge),
            access: it.access.to_string(),
            unexpanded: it.item.unresolved,
            library_status: it.library_state.as_ref().map(|s| s.status.to_string()),
            task_id: it.task_state.as_ref().map(|t| t.task_id.to_string()),
            task_state: it.task_state.as_ref().map(|t| t.state.to_string()),
        })
    }
}

/// `parse_url`、`get_items` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ItemsResult {
    /// Session ID. Pass it to the other tools.
    pub session_id: String,
    /// `ready`, or `in_progress` when loading takes longer than one call may wait. In that case
    /// loading continues in the background: call `get_items` with the same session to go on.
    pub status: String,
    /// The parsed links.
    pub sources: Vec<SourceView>,
    /// The items of this page.
    pub items: Vec<ItemView>,
    /// Number of matching items that are loaded.
    pub total: usize,
    /// `offset` of the next page of results. Absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<usize>,
    /// Why loading further pages stopped early.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_error: Option<ErrorView>,
}

/// 一条视频流。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct VideoStreamView {
    /// Quality, as accepted by `create_download`.
    pub quality: String,
    /// Codec, as accepted by `create_download`.
    pub codec: String,
    /// Width in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Height in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Frame rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<String>,
    /// Size in bytes, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// 一种字幕。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SubtitleView {
    /// Language code, as accepted by `create_download`.
    pub language: String,
    /// Name of the language.
    pub name: String,
    /// Generated automatically.
    pub ai_generated: bool,
}

impl From<SubtitleOption> for SubtitleView {
    fn from(s: SubtitleOption) -> Self {
        Self {
            language: s.language,
            name: s.name,
            ai_generated: s.ai,
        }
    }
}

/// 一个条目的可选流。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StreamOptionsView {
    /// Item ID. For a multi-part video this is the ID of one of its parts.
    pub item_id: String,
    /// Title.
    pub title: String,
    /// Video qualities available to the current account, best first.
    pub video_qualities: Vec<String>,
    /// Audio qualities available to the current account, best first.
    pub audio_qualities: Vec<String>,
    /// The individual video streams.
    pub video_streams: Vec<VideoStreamView>,
    /// Estimated size in bytes with the user's settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_bytes: Option<u64>,
    /// Only a preview is available to the current account.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub preview_only: bool,
    /// Subtitle languages, when `include_subtitles` was set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<Vec<SubtitleView>>,
    /// Why this item could not be queried.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorView>,
}

impl StreamOptionsView {
    /// 由取流结果生成。
    pub fn new(o: &StreamOptions, title: String) -> Self {
        let info = o.info.as_ref();
        // 码表中没有的画质、音质不能在 create_download 中指定，不列出
        Self {
            item_id: o.node_id.to_string(),
            title,
            video_qualities: info.map_or_else(Vec::new, |i| {
                i.video_qualities
                    .iter()
                    .filter_map(|q| q.quality.map(|x| x.to_string()))
                    .collect()
            }),
            audio_qualities: info.map_or_else(Vec::new, |i| {
                i.audio_qualities
                    .iter()
                    .filter_map(|q| q.quality.map(|x| x.to_string()))
                    .collect()
            }),
            video_streams: info.map_or_else(Vec::new, |i| {
                i.video
                    .iter()
                    .filter_map(|v| {
                        Some(VideoStreamView {
                            quality: v.quality?.to_string(),
                            codec: v.codec?.to_string(),
                            width: (v.width > 0).then_some(v.width),
                            height: (v.height > 0).then_some(v.height),
                            frame_rate: text(&v.frame_rate),
                            size: v.size,
                        })
                    })
                    .collect()
            }),
            estimated_bytes: o.estimated_bytes,
            preview_only: info.is_some_and(|i| i.preview_only),
            subtitles: None,
            error: o.error.as_ref().map(ErrorView::from),
        }
    }
}

/// `get_stream_options` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StreamOptionsResult {
    /// `ready` or `in_progress`; when in progress, call the tool again with the same arguments.
    pub status: String,
    /// One entry per item.
    pub items: Vec<StreamOptionsView>,
    /// Further parts of multi-part videos that were left out: one call covers at most 4 items.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_queried: Vec<String>,
}

/// 任务的摘要。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskView {
    /// Task ID.
    pub task_id: String,
    /// `queued`, `resolving`, `awaiting_decision` (needs the user, in the application),
    /// `downloading`, `paused`, `post_processing`, `registering`, `completed`,
    /// `completed_with_warnings`, `failed`, `cancelled` or `skipped`.
    pub state: String,
    /// Title.
    pub title: String,
    /// Uploader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// Page address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Bytes downloaded.
    pub done_bytes: u64,
    /// Total bytes, once known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// Progress in percent, once the size is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u64>,
    /// Creation time, Unix milliseconds.
    pub created_at_ms: i64,
    /// Completion time, Unix milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
}

impl From<&TaskSummary> for TaskView {
    fn from(t: &TaskSummary) -> Self {
        Self {
            task_id: t.id.to_string(),
            state: t.state.to_string(),
            title: t.title.clone(),
            uploader: t.uploader.as_deref().and_then(text),
            url: t.url.as_deref().and_then(text),
            done_bytes: t.done_bytes,
            total_bytes: t.total_bytes,
            percent: t
                .total_bytes
                .filter(|n| *n > 0)
                .map(|n| (t.done_bytes.min(n).saturating_mul(100)) / n),
            created_at_ms: t.created_at_ms,
            completed_at_ms: t.completed_at_ms,
        }
    }
}

/// 任务的详情。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskDetail {
    /// The task.
    #[serde(flatten)]
    pub task: TaskView,
    /// Where the file is saved, without the extension. Known once the download has started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The streams that were actually selected: `video_quality`, `video_codec`, `width`, `height`,
    /// `frame_rate`, `audio_quality`, `container`, `estimated_bytes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Map<String, Value>>,
    /// Why the task failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorView>,
    /// Problems that did not stop the download, such as missing subtitles.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<ErrorView>,
    /// Further explanation of the state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl From<&TaskSummary> for TaskDetail {
    fn from(t: &TaskSummary) -> Self {
        let get = |k: &str| t.outcome.as_ref().and_then(|o| o.get(k));
        let error = |v: &Value| {
            serde_json::from_value::<CoreError>(v.clone())
                .ok()
                .map(|e| ErrorView::from(&e))
        };
        let note = match t.state {
            TaskState::AwaitingDecision => Some(
                "The user has to decide in Bili23 Downloader what to do with the existing file.",
            ),
            TaskState::Skipped => Some("Skipped because the item is already in the library."),
            TaskState::Queued if get("auto_retry_in_secs").is_some() => {
                Some("Failed before and will be retried automatically.")
            }
            TaskState::Queued if get("interrupted") == Some(&Value::Bool(true)) => {
                Some("Interrupted earlier. It continues the next time downloads run.")
            }
            _ => None,
        };
        Self {
            task: TaskView::from(t),
            path: t.final_path.clone(),
            selected: get("selected").and_then(Value::as_object).cloned(),
            error: get("error").and_then(error),
            warnings: get("warnings")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(error).collect())
                .unwrap_or_default(),
            note: note.map(str::to_owned),
        }
    }
}

/// `create_download` 的结果。
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct CreateResult {
    /// `created`, or `in_progress` when looking up the items takes longer than one call may wait.
    /// In that case nothing has been created yet: call the tool again with the same arguments.
    pub status: String,
    /// New tasks. They download in the background; check them with `get_task` or `list_tasks`.
    pub created: Vec<TaskView>,
    /// Unfinished tasks that already existed with the same options. They were continued.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub continued: Vec<TaskView>,
    /// Unfinished tasks that already existed with other options. They were left unchanged and no
    /// new task was created. To use the new options, cancel the old task first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept_existing: Vec<TaskView>,
    /// Items that are already in the library and were skipped. Use `on_exists: keep_both` only if
    /// the user wants a second copy.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub already_downloaded: Vec<TaskView>,
    /// Items that occurred twice in the request.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub duplicate_item_ids: Vec<String>,
    /// Items that could not be looked up. No task was created for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed_item_ids: Vec<String>,
    /// Why they could not be looked up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup_error: Option<ErrorView>,
}

/// 被拒绝的任务。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Rejection {
    /// Task ID.
    pub task_id: String,
    /// Why the operation does not apply, usually because of the state of the task.
    pub error: ErrorView,
}

/// 批量操作任务的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskOpResult {
    /// The tasks the operation applied to, with their new state.
    pub tasks: Vec<TaskView>,
    /// The tasks it did not apply to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<Rejection>,
}

/// `list_tasks` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskListResult {
    /// The tasks of this page.
    pub tasks: Vec<TaskView>,
    /// Pass it as `cursor` to get the next page. Absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Number of tasks in each state, over the whole list.
    pub counts: std::collections::BTreeMap<String, u64>,
    /// New downloads are held back because Bilibili is limiting requests.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held_by_risk_control: bool,
}

/// `get_login_status` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LoginResult {
    /// Whether an account is logged in. Without login only low qualities are available.
    pub logged_in: bool,
    /// Nickname of the account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    /// Whether the account has an active premium membership.
    pub vip: bool,
}

/// 媒体库中的一部作品。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct WorkView {
    /// Work ID, for `get_library_work`.
    pub work_id: String,
    /// `season`, `collection`, `archive` (multi-part video), `course` or `single`.
    pub kind: String,
    /// `ugc` (video), `pgc` (bangumi, film), `cheese`, `lesson` or `audio`.
    pub content_kind: String,
    /// Title.
    pub title: String,
    /// Uploader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    /// Date of publication, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// Number of items in the library.
    pub item_count: u32,
    /// `complete`, `partial`, `missing` (files are gone) or `unreachable` (drive not connected).
    pub status: String,
}

impl WorkView {
    /// 由作品生成。
    pub fn new(app: &App, w: &LibraryWork) -> Self {
        Self {
            work_id: w.work_id.clone(),
            kind: w.kind.to_string(),
            content_kind: w.content_kind.to_string(),
            title: w.title.clone(),
            uploader: text(&w.uploader),
            published: app.display_date(w.pubtime),
            item_count: w.item_count,
            status: w.status.to_string(),
        }
    }
}

/// `search_library` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LibraryResult {
    /// The works of this page.
    pub works: Vec<WorkView>,
    /// Number of matching works.
    pub total: u32,
    /// `offset` of the next page. Absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<u32>,
}

/// 一个文件。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LibraryFile {
    /// Full path.
    pub path: String,
    /// What the file is: `main`, `cover`, `nfo`, `subtitle:…`, `danmaku:…` and so on.
    pub role: String,
    /// Size in bytes.
    pub size: u64,
    /// `present`, `changed`, `missing`, `unreachable` or `unknown`.
    pub state: String,
}

impl From<&FileView> for LibraryFile {
    fn from(f: &FileView) -> Self {
        Self {
            path: f.path.clone(),
            role: f.role.to_string(),
            size: f.size,
            state: f.state.to_string(),
        }
    }
}

/// 一个版本（同一条目可以有几份不同画质的文件）。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct VersionView {
    /// Video quality.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_quality: Option<String>,
    /// Video codec.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    /// Audio quality.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_quality: Option<String>,
    /// Status of this version.
    pub status: String,
    /// Its files.
    pub files: Vec<LibraryFile>,
}

impl From<&VariantView> for VersionView {
    fn from(v: &VariantView) -> Self {
        Self {
            video_quality: v.profile.video_quality.clone(),
            video_codec: v.profile.video_codec.clone(),
            audio_quality: v.profile.audio_quality.clone(),
            status: v.status.to_string(),
            files: v.files.iter().map(LibraryFile::from).collect(),
        }
    }
}

/// 媒体库中的一个条目。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LibraryItemView {
    /// Title.
    pub title: String,
    /// Episode or part number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
    /// Duration in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
    /// `complete`, `partial`, `missing` or `unreachable`.
    pub status: String,
    /// The downloaded versions with their files.
    pub versions: Vec<VersionView>,
}

impl LibraryItemView {
    /// 由列表中的条目与它的各版本生成。
    pub fn new(it: &LibraryListItem, variants: &[VariantView]) -> Self {
        Self {
            title: it.title.clone(),
            number: known(it.sort_no),
            duration_secs: known(it.duration),
            status: it.status.to_string(),
            versions: variants.iter().map(VersionView::from).collect(),
        }
    }
}

/// `get_library_work` 的结果。
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LibraryWorkResult {
    /// The work.
    #[serde(flatten)]
    pub work: WorkView,
    /// Page address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Description written by the uploader, shortened to 500 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Files shared by all items, such as the poster.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_files: Vec<LibraryFile>,
    /// The items of this page.
    pub items: Vec<LibraryItemView>,
    /// `offset` of the next page of items. Absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<usize>,
}

/// 简介：最多 500 字。
pub fn description(s: &str) -> Option<String> {
    let s = text(s)?;
    Some(match s.char_indices().nth(500) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    })
}

/// 链接等可能为空的文字。
pub fn non_empty(s: &str) -> Option<String> {
    text(s)
}
