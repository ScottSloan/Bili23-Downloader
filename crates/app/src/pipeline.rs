//! 任务流水线（P3 清单第 7、8 项；草案 02 §7、草案 03 §7）：`bili23_download::TaskPipeline` 的正式实现，
//! 以及由解析会话中的节点建任务的 `task.create`。
//!
//! | 阶段 | 做什么 |
//! |---|---|
//! | 建任务 | 每个节点：命名输入（[`crate::naming_ops`]）、取流对象、偏好、后处理选项、命名规则快照，固化成 [`TaskSpec`]；渲染预览路径 |
//! | 取流（`resolve`） | 按偏好请求下载用的取流接口，选流（缺档时按画质补取一次），补上 `on_stream_selected` 的变量，渲染**最终路径**（此后不变）；生成回退链用的解析器 |
//! | 下载 | 由 `bili23-download` 完成（候选：原始地址 → 镜像改写；不区分地区，有意差异 D22） |
//! | 后处理 | 合并 / 重封装到临时文件，完成后改名到最终路径；产物组冲突时整组改名 `stem (1)`（D4） |
//! | 查重与预留（`resolve` 中） | 查重第 2 检查点按**实际变体**判定（草案 03 §6.1）：跳过、询问（`awaiting_decision`）或继续；继续时以 `task_id` 预留产物组的最终基名，与磁盘上已有的文件或其他任务的预留冲突时整组改名 `stem (1)`（D4） |
//! | 入库（`register`） | 以 `task_id` 为幂等键登记变体与文件（草案 03 §7），发出媒体库变化事件 |
//! | 清理（`discard`） | 释放预留、清理临时目录，不删除任何成品（D2） |
//!
//! 临时文件放在输出目录下的 `.bili23-tmp/<task_id>/`，与成品在同一个卷上，最后原子改名（P3 清单 Q11）。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use bili23_api::cdn::{CandidateKind, CdnOptions};
use bili23_api::net::BoxFuture;
use bili23_api::playurl::urls::StreamUrls;
use bili23_domain::select::{
    StreamPreference, VideoChoice, estimate_bytes, merge_video_streams, pick_after_supplement,
    select_audio, select_video,
};
use bili23_domain::{
    AudioCodec, AudioQuality, CoreError, DedupAction, DedupPolicy, ErrorCode, FileRole, MediaForm,
    NamingContext, NodeId, ParsedItem, SelectedStreams, SessionId, StreamInfo, StreamTarget,
    TaskId, TaskListQuery, TaskState, VariantKind, VariantProfile, VideoCodec, VideoQuality,
};
use bili23_download::fallback::{FallbackOutcome, ResolveStep, StreamResolver};
use bili23_download::{
    Candidate, FileSpec, NewTask, ResolveOutcome, TaskContext, TaskPipeline, TaskRecord, Tier,
};
use bili23_library::{RegFile, Registration};
use bili23_naming::{
    Catalog, DispatchReason, LimitOptions, NamingRule, RenderContext, Value as NValue,
};
use bili23_store::config::{Container, KeepOriginal, Postprocess, StreamSelection};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use crate::library_meta::{Source, groups_of, item_meta};
use crate::{App, Inner};

/// 任务参数的格式版本（固化在 `tasks.db` 的 `spec` 中；只增不改，ADR-002 §5）。
pub const SPEC_VERSION: u32 = 1;
/// 临时目录名。
pub const TEMP_DIR: &str = ".bili23-tmp";
/// 请求 CDN 时带的 Referer（2.x 下载请求的做法；地址在接口目录中）。
const REFERER: &str = bili23_api::endpoints::REFERER;

/// 命名规则的快照（草案 02 §7.1：建任务时固化，之后修改规则不影响已建的任务）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamingSnapshot {
    /// 规则
    pub rule: NamingRule,
    /// 命名上下文
    pub context: NamingContext,
    /// 分派原因
    pub reason: DispatchReason,
    /// 建任务时的变量表
    pub vars: BTreeMap<String, NValue>,
    /// 时间变量的时区（配置 `naming.timezone`）
    pub timezone: String,
    /// "兼容 260 路径"
    pub compat_260: bool,
}

/// 固化的任务参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskSpec {
    /// 格式版本
    pub v: u32,
    /// 取流对象
    pub target: StreamTarget,
    /// 选流偏好（只固化偏好，不固化具体的 qn，P3 清单 Q4）
    pub preference: StreamPreference,
    /// 下载哪几路流
    pub streams: StreamSelection,
    /// 后处理选项
    pub postprocess: Postprocess,
    /// 输出根目录
    pub output_dir: PathBuf,
    /// 命名规则快照
    pub naming: NamingSnapshot,
    /// 元数据快照（NFO、JSON 元数据使用，#498：按来源隔离）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Json>,
    /// 封面地址
    #[serde(default)]
    pub cover: String,
    /// 附加内容选项（建任务时固化）
    #[serde(default)]
    pub extras: bili23_store::config::Extras,
    /// 条目快照（附加内容的获取对象、NFO 与 JSON 元数据使用）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ParsedItem>,
    /// 查重策略（建任务时固化：选项或配置 `library.dedup`，P4-11）
    #[serde(default)]
    pub dedup: DedupPolicy,
    /// 非交互：查重的"询问"按跳过处理（草案 03 §6.1）
    #[serde(default)]
    pub non_interactive: bool,
    /// 合并失败后选择了"不合并，直接保留"：下载的流原样移到保存位置，不运行 FFmpeg
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_streams: bool,
}

/// 合并失败时错误的 context 中的标记：可以改为"不合并，直接保留"。
const CAN_KEEP_STREAMS: &str = "can_keep_streams";

/// 合并失败的任务改为"不合并，直接保留"之后的参数。
///
/// # Errors
///
/// 任务不是因为合并失败而结束的（`ARG_INVALID`，`context.state` 为当前状态）。
pub(crate) fn keep_streams_spec(record: &TaskRecord) -> Result<Json, CoreError> {
    let allowed = record.state == TaskState::Failed
        && record
            .outcome
            .as_ref()
            .and_then(|o| o.pointer(&format!("/error/context/{CAN_KEEP_STREAMS}")))
            == Some(&Json::Bool(true));
    if !allowed {
        return Err(
            CoreError::new(ErrorCode::ArgInvalid, "merge did not fail for this task")
                .with("state", record.state.as_str())
                .with("reason", "not_merge_failure"),
        );
    }
    let spec = TaskSpec {
        keep_streams: true,
        ..spec_of(record)?
    };
    serde_json::to_value(spec).map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))
}

/// 原样保留时主文件的扩展名：下载到的流本来的容器。
fn raw_ext(form: MediaForm, has_video: bool) -> &'static str {
    match form {
        MediaForm::Flv => "flv",
        MediaForm::Mp4 => "mp4",
        MediaForm::Dash | MediaForm::M4a if has_video => "mp4",
        MediaForm::Dash | MediaForm::M4a => "m4a",
    }
}

pub use bili23_domain::{CreateOptions, CreateReport};

/// 除成品主文件外还要留下哪些流文件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Streams {
    /// 只有主文件
    Merged,
    /// 主文件之外另存原始流：(视频, 音频)
    MergedKeeping(bool, bool),
    /// 不合并：主文件只有视频，音频另存
    Separate,
}

/// 合并与保留原始流只在视频、音频是分开的两路流时有意义。
fn stream_layout(p: &Postprocess, form: MediaForm, both: bool) -> Streams {
    if !both || form != MediaForm::Dash {
        return Streams::Merged;
    }
    match (p.merge, p.keep_original_streams) {
        (false, _) => Streams::Separate,
        (true, KeepOriginal::None) => Streams::Merged,
        (true, KeepOriginal::Video) => Streams::MergedKeeping(true, false),
        (true, KeepOriginal::Audio) => Streams::MergedKeeping(false, true),
        (true, KeepOriginal::Both) => Streams::MergedKeeping(true, true),
    }
}

/// 原始流的扩展名（`stem.video.m4s`）。
const ORIGINAL_VIDEO_EXT: &str = "video.m4s";
const ORIGINAL_AUDIO_EXT: &str = "audio.m4s";

impl Streams {
    /// 另存的流文件的扩展名，预留文件名时用。
    fn extensions(self, audio_ext: &'static str) -> Vec<&'static str> {
        match self {
            Self::Merged => Vec::new(),
            Self::MergedKeeping(v, a) => [(v, ORIGINAL_VIDEO_EXT), (a, ORIGINAL_AUDIO_EXT)]
                .into_iter()
                .filter_map(|(keep, ext)| keep.then_some(ext))
                .collect(),
            Self::Separate => vec![audio_ext],
        }
    }
}

/// 取流阶段定下的计划，留给后处理使用（进程内；重启后取流阶段会重新生成）。
#[derive(Debug, Clone)]
struct Plan {
    /// 最终基名（不含扩展名）
    stem: PathBuf,
    /// 临时目录
    temp: PathBuf,
    /// 媒体形式
    form: MediaForm,
    /// 是否有视频（决定成品的容器）
    has_video: bool,
    /// 视频是否 HEVC（MKV 要打 `hvc1` 标签）
    hevc: bool,
    /// 主文件的扩展名
    main_ext: &'static str,
    /// 音频单独成文件时的扩展名（纯音频，或不合并）
    audio_ext: &'static str,
    /// 流文件怎么留
    streams: Streams,
    /// 实际变体（媒体库登记与查重使用）
    profile: VariantProfile,
    /// 成品主文件（后处理完成后填入）
    main: Option<PathBuf>,
    /// 另存的附加文件（后处理完成后填入）
    extra_files: Vec<(PathBuf, FileRole, Option<String>)>,
    /// 已嵌入主文件的内容（`cover` / `chapters` / `subtitles`），不登记为独立文件（草案 03 §2）
    embedded: Vec<String>,
    /// 查重选择了"覆盖"或"替换"时要退役的旧变体（P4 清单 Q5）
    retire: Option<Retire>,
    /// 给用户的附带说明（例如要了字幕、但这个条目没有字幕），完成时写进 `detail.notes`
    notes: Vec<String>,
}

/// 要退役的旧变体：覆盖时在新产物改名到位之前移入回收站（腾出原来的文件名），替换时在新产物就位之后。
#[derive(Debug, Clone)]
struct Retire {
    /// `Overwrite` 或 `Replace`
    action: DedupAction,
    /// 旧变体
    variants: Vec<i64>,
    /// 覆盖时旧主文件的基名（不含扩展名），回收成功后新产物改用它
    old_stem: Option<PathBuf>,
}

/// 正式的任务流水线。持有 `App` 的弱引用（避免 App → 任务服务 → 流水线 → App 的引用环）。
pub(crate) struct AppPipeline {
    inner: Weak<Inner>,
    plans: Mutex<HashMap<TaskId, Plan>>,
    /// 附加内容失败的提示节流：同类提示 60 秒内只发一次（#488）
    throttle: bili23_api::extras::WarningThrottle,
}

impl AppPipeline {
    pub(crate) fn new(app: &App) -> Self {
        Self {
            inner: Arc::downgrade(&app.inner),
            plans: Mutex::new(HashMap::new()),
            throttle: bili23_api::extras::WarningThrottle::new(Duration::from_secs(60)),
        }
    }

    fn app(&self) -> Result<App, CoreError> {
        self.inner
            .upgrade()
            .map(|inner| App { inner })
            .ok_or_else(|| CoreError::new(ErrorCode::Internal, "app has been dropped"))
    }
}

pub(crate) fn spec_of(record: &TaskRecord) -> Result<TaskSpec, CoreError> {
    serde_json::from_value(record.spec.clone()).map_err(|e| {
        CoreError::new(ErrorCode::Internal, format!("bad task spec: {e}"))
            .with("task_id", record.id.to_string())
    })
}

pub(crate) fn time_zone(name: &str) -> jiff::tz::TimeZone {
    match name {
        "" | "local" => bili23_platform::tz::local_time_zone().unwrap_or_else(|f| f),
        other => jiff::tz::TimeZone::get(other).unwrap_or(jiff::tz::TimeZone::UTC),
    }
}

/// 文件基名之后要预留的长度：产物组中最长的后缀，加上冲突改名的 ` (99)`（草案 02 §6；P4-16）。
/// 按配置的附加文件限定词计算；字幕的语言要下载时才知道，按较长的 `zh-Hans` 估算。
pub(crate) fn reserved_suffix(q: &bili23_store::config::Qualifiers) -> String {
    use bili23_naming::group::{Artifact, Qualifiers, longest_suffix};
    let q = Qualifiers {
        danmaku: q.danmaku.clone(),
        subtitle: q.subtitle.clone(),
        metadata: q.metadata.clone(),
    };
    let mut arts = vec![
        Artifact::Main { ext: "flac".into() },
        Artifact::Cover { ext: "webp".into() },
        Artifact::Nfo,
        Artifact::Metadata,
        Artifact::Subtitle {
            lang: "zh-Hans".into(),
            ext: "json".into(),
        },
    ];
    for ext in ["ass", "xml", "json"] {
        arts.push(Artifact::Danmaku { ext: ext.into() });
    }
    longest_suffix(&arts, &q)
}

/// 渲染命名规则，返回相对输出目录的路径段（最后一段是文件基名）。
fn render(
    snap: &NamingSnapshot,
    vars: &BTreeMap<String, NValue>,
    output_dir: &Path,
    stream_selected: bool,
    reserved: &str,
) -> Result<Vec<String>, CoreError> {
    let catalog = Catalog::builtin();
    let mut ctx = RenderContext::new(&catalog, time_zone(&snap.timezone));
    ctx.options = snap.rule.options;
    ctx.stream_selected = stream_selected;
    ctx.limits = Some(LimitOptions {
        compat_260: snap.compat_260,
        root: output_dir.to_string_lossy().into_owned(),
        // 为最长的附加文件后缀与冲突改名预留长度（例如 ` (99).弹幕.json`）
        reserved_suffix: reserved.to_owned(),
    });
    let r = bili23_naming::render(&snap.rule.template, vars, &ctx).map_err(|e| {
        CoreError::new(ErrorCode::ArgInvalidNamingRule, e.to_string())
            .with("rule_id", snap.rule.id.clone())
    })?;
    if r.segments.is_empty() {
        return Err(
            CoreError::new(ErrorCode::ArgInvalidNamingRule, "empty file name")
                .with("rule_id", snap.rule.id.clone()),
        );
    }
    Ok(r.segments)
}

fn join(dir: &Path, segments: &[String]) -> PathBuf {
    segments.iter().fold(dir.to_path_buf(), |p, s| p.join(s))
}

fn container_ext(c: Container) -> &'static str {
    match c {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
    }
}

/// 产物组中各产物相对基名的后缀（草案 02 §6），预留时据此判断冲突。字幕的语言要下载时才知道，不在其中。
/// `originals` 是另存的流文件的扩展名。
fn group_suffixes(
    ext: &str,
    originals: &[&str],
    cover: &str,
    q: &bili23_store::config::Qualifiers,
) -> Vec<String> {
    use bili23_naming::group::{Artifact, Qualifiers, file_name};
    let q = Qualifiers {
        danmaku: q.danmaku.clone(),
        subtitle: q.subtitle.clone(),
        metadata: q.metadata.clone(),
    };
    let mut arts = vec![
        Artifact::Cover { ext: cover.into() },
        Artifact::Nfo,
        Artifact::Metadata,
    ];
    for e in ["ass", "xml", "json"] {
        arts.push(Artifact::Danmaku { ext: e.into() });
    }
    if !ext.is_empty() {
        arts.push(Artifact::Main { ext: ext.into() });
    }
    arts.extend(originals.iter().map(|e| Artifact::Original {
        ext: (*e).to_owned(),
    }));
    arts.iter()
        .map(|a| file_name("x", a, &q).trim_start_matches('x').to_owned())
        .collect()
}

/// 建任务时按偏好得到的变体（第 1 检查点用）：没有指定的字段为 `None`，与任何值都匹配。
fn preference_profile(spec: &TaskSpec) -> VariantProfile {
    let kind = match spec.streams {
        StreamSelection::Av => VariantKind::Av,
        StreamSelection::VideoOnly => VariantKind::VideoOnly,
        StreamSelection::AudioOnly => VariantKind::AudioOnly,
        StreamSelection::None => VariantKind::AttachmentsOnly,
    };
    let mut p = VariantProfile::of_kind(kind);
    p.video_quality = spec
        .preference
        .video_quality
        .and_then(VideoQuality::from_qn)
        .map(|q| q.as_str().to_owned());
    p.video_codec = spec
        .preference
        .video_codec
        .and_then(VideoCodec::from_codecid)
        .map(|c| c.as_str().to_owned());
    p.audio_quality = spec
        .preference
        .audio_quality
        .and_then(AudioQuality::from_id)
        .map(|q| q.as_str().to_owned());
    // 合并方式也是偏好：没有合并的版本不能当成"已有合并的版本"，反过来也一样
    if kind == VariantKind::Av {
        let pp = &spec.postprocess;
        p.container = pp.merge.then(|| container_ext(pp.container).to_owned());
        p.original_files = !pp.merge || pp.keep_original_streams != KeepOriginal::None;
    }
    p
}

/// 覆盖 / 替换要退役的旧变体：覆盖取与实际变体相同的变体，替换取其余变体（草案 03 §6.2）。
async fn retire_plan(
    app: &App,
    source_key: &str,
    profile: &VariantProfile,
    action: DedupAction,
) -> Result<Retire, CoreError> {
    let detail = match app.inner.library.item(source_key).await {
        Ok(d) => Some(d),
        Err(e) if e.code == ErrorCode::LibNotFound => None,
        Err(e) => return Err(e),
    };
    let overwrite = action == DedupAction::Overwrite;
    let mut variants = Vec::new();
    let mut old_stem = None;
    for v in detail.iter().flat_map(|d| d.variants.iter()) {
        if v.profile.satisfies(profile) != overwrite {
            continue;
        }
        variants.push(v.variant_id);
        if overwrite && old_stem.is_none() {
            old_stem = v
                .files
                .iter()
                .find(|f| f.role == FileRole::Main)
                .map(|f| Path::new(&f.path).with_extension(""));
        }
    }
    Ok(Retire {
        action,
        variants,
        old_stem,
    })
}

/// 纯音频的扩展名（2.x `REMUX_AUDIO_MUXERS`）。
fn audio_ext(info: &StreamInfo, id: u32, to_mp3: bool) -> &'static str {
    if to_mp3 {
        return "mp3";
    }
    match info.audio.iter().find(|a| a.id == id).and_then(|a| a.codec) {
        Some(AudioCodec::Flac) => "flac",
        Some(AudioCodec::Eac3) => "ec3",
        _ => "m4a",
    }
}

fn tier(kind: CandidateKind) -> Tier {
    match kind {
        CandidateKind::Original => Tier::Original,
        CandidateKind::Mirror => Tier::Mirror,
    }
}

/// 候选地址的选项：原始地址在前、镜像兜底（`prefer_mirrors` 不开放，有意差异 D24）。
fn cdn_options(d: &bili23_store::config::Download) -> CdnOptions {
    let mut o = CdnOptions::default();
    if let Some(m) = &d.cdn_mirrors {
        o.mirrors.clone_from(m);
    }
    o
}

fn file(key: String, part: PathBuf, urls: &[String], opts: &CdnOptions) -> FileSpec {
    FileSpec {
        key,
        part_path: part,
        candidates: bili23_api::cdn::candidates(urls, opts, &|_| false)
            .into_iter()
            .map(|c| Candidate::new(c.url, tier(c.kind)))
            .collect(),
        headers: vec![("Referer".into(), REFERER.into())],
    }
}

/// 请求下载用的取流接口，整理出可选流与全部地址。
async fn fetch_streams(
    app: &App,
    target: &StreamTarget,
    qn: Option<u32>,
) -> Result<(StreamInfo, StreamUrls), CoreError> {
    let v = app
        .inner
        .api
        .json(&bili23_api::playurl::download_request(target, qn))
        .await?;
    let info = bili23_api::playurl::organize(target, &v)?;
    let urls = bili23_api::playurl::urls::extract(target, &v)?;
    Ok((info, urls))
}

/// 选流（2.x `video_info.py`、`audio_info.py`）：缺档时按画质补取一次（2.x `supplement_video_info`）。
async fn choose(
    app: &App,
    spec: &TaskSpec,
    info: &mut StreamInfo,
    urls: &mut StreamUrls,
) -> Result<(Option<VideoChoice>, Option<u32>), CoreError> {
    let want_video = matches!(
        spec.streams,
        StreamSelection::Av | StreamSelection::VideoOnly
    );
    let want_audio = matches!(
        spec.streams,
        StreamSelection::Av | StreamSelection::AudioOnly
    );
    let mut video = if want_video {
        select_video(info, &spec.preference)
    } else {
        None
    };
    if let Some(c) = video.filter(|c| !c.present) {
        let (extra, extra_urls) = fetch_streams(app, &spec.target, Some(c.qn)).await?;
        merge_video_streams(info, &extra.video);
        for v in extra_urls.video {
            if urls.video(v.qn, v.codecid).is_none() {
                urls.video.push(v);
            }
        }
        video = pick_after_supplement(info, c.qn, c.codecid);
    }
    let audio = if want_audio {
        select_audio(info, &spec.preference)
    } else {
        None
    };
    Ok((video, audio))
}

/// 实际选中的流（任务 `outcome.selected`），以及偏好没有被满足的项。
fn selected_streams(
    spec: &TaskSpec,
    info: &StreamInfo,
    video: Option<VideoChoice>,
    audio: Option<u32>,
    ext: &str,
) -> SelectedStreams {
    let q =
        |qn: u32| VideoQuality::from_qn(qn).map_or_else(|| qn.to_string(), |x| x.as_str().into());
    let c = |id: u32| {
        VideoCodec::from_codecid(id).map_or_else(|| id.to_string(), |x| x.as_str().into())
    };
    let a =
        |id: u32| AudioQuality::from_id(id).map_or_else(|| id.to_string(), |x| x.as_str().into());
    let stream = video.and_then(|v| {
        info.video
            .iter()
            .find(|s| s.qn == v.qn && s.codecid == v.codecid)
    });
    let want_audio = matches!(
        spec.streams,
        StreamSelection::Av | StreamSelection::AudioOnly
    );
    let pref = &spec.preference;
    SelectedStreams {
        video_quality: video.map(|v| q(v.qn)),
        video_codec: video.map(|v| c(v.codecid)),
        width: stream.map_or(0, |s| s.width),
        height: stream.map_or(0, |s| s.height),
        frame_rate: stream.map(|s| s.frame_rate.clone()).unwrap_or_default(),
        audio_quality: audio.map(a),
        container: (!ext.is_empty()).then(|| ext.to_owned()),
        estimated_bytes: estimate_bytes(info, video, audio),
        wanted_video_quality: pref
            .video_quality
            .filter(|w| video.is_some_and(|v| v.qn != *w))
            .map(q),
        wanted_video_codec: pref
            .video_codec
            .filter(|w| video.is_some_and(|v| v.codecid != *w))
            .map(c),
        wanted_audio_quality: pref
            .audio_quality
            .filter(|_| want_audio && audio.is_none())
            .map(a),
        preview_only: info.preview_only,
    }
}

/// 回退链用的解析器（P3 清单 Q5）。
struct AppResolver {
    inner: Weak<Inner>,
    spec: TaskSpec,
    temp: PathBuf,
    cdn: CdnOptions,
    form: MediaForm,
    video: Option<VideoChoice>,
    audio: Option<u32>,
    state: Mutex<(StreamInfo, StreamUrls)>,
}

impl AppResolver {
    fn files(&self, urls: &StreamUrls, codecid: Option<u32>) -> Option<Vec<FileSpec>> {
        let mut out = Vec::new();
        match self.form {
            MediaForm::Dash | MediaForm::M4a => {
                if let Some(v) = self.video {
                    let c = codecid.unwrap_or(v.codecid);
                    let u = urls.video(v.qn, c)?;
                    out.push(file(
                        "video".into(),
                        self.temp.join(format!("video.{}.{c}.part", v.qn)),
                        u,
                        &self.cdn,
                    ));
                }
                if let Some(id) = self.audio {
                    let u = urls.audio(id)?;
                    out.push(file(
                        "audio".into(),
                        self.temp.join(format!("audio.{id}.part")),
                        u,
                        &self.cdn,
                    ));
                }
            }
            MediaForm::Flv | MediaForm::Mp4 => {
                if self.video.is_some() || self.audio.is_some() {
                    for (i, seg) in urls.durl.iter().enumerate() {
                        out.push(file(
                            format!("seg.{i}"),
                            self.temp.join(format!("seg.{i}.part")),
                            seg,
                            &self.cdn,
                        ));
                    }
                }
            }
        }
        Some(out)
    }

    /// 同画质的其他编码，按偏好中的编码优先级排列（不含已选的编码）。
    fn other_codecs(&self, info: &StreamInfo) -> Vec<u32> {
        let Some(v) = self.video else {
            return Vec::new();
        };
        let mut codecs: Vec<u32> = info
            .video
            .iter()
            .filter(|s| s.qn == v.qn && s.codecid != v.codecid)
            .map(|s| s.codecid)
            .collect();
        codecs.dedup();
        let prio = &self.spec.preference.video_codec_priority;
        codecs.sort_by_key(|c| prio.iter().position(|p| p == c).unwrap_or(usize::MAX));
        codecs
    }
}

impl StreamResolver for AppResolver {
    fn resolve(
        &self,
        step: ResolveStep,
    ) -> BoxFuture<'_, Result<Option<Vec<FileSpec>>, CoreError>> {
        Box::pin(async move {
            match step {
                ResolveStep::Initial => {
                    let st = self
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    Ok(self.files(&st.1, None))
                }
                ResolveStep::Refetch => {
                    let app = self
                        .inner
                        .upgrade()
                        .map(|inner| App { inner })
                        .ok_or_else(|| {
                            CoreError::new(ErrorCode::Internal, "app has been dropped")
                        })?;
                    let qn = self
                        .video
                        .map(|v| v.qn)
                        .or(self.spec.preference.video_quality);
                    let fresh = fetch_streams(&app, &self.spec.target, qn).await?;
                    let files = self.files(&fresh.1, None);
                    *self
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = fresh;
                    Ok(files)
                }
                ResolveStep::OtherCodec(n) => {
                    let st = self
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let others = self.other_codecs(&st.0);
                    let Some(c) = others.get(n as usize - 1).copied() else {
                        return Ok(None);
                    };
                    Ok(self.files(&st.1, Some(c)))
                }
            }
        })
    }
}

impl TaskPipeline for AppPipeline {
    #[allow(clippy::too_many_lines)] // 取流、选流、最终路径、查重、预留是一条顺序流程
    fn resolve<'a>(
        &'a self,
        ctx: &'a TaskContext,
    ) -> BoxFuture<'a, Result<ResolveOutcome, CoreError>> {
        Box::pin(async move {
            let app = self.app()?;
            let spec = spec_of(&ctx.record)?;
            let cfg = app.config();
            let (mut info, mut urls) =
                fetch_streams(&app, &spec.target, spec.preference.video_quality).await?;
            let (video, audio) = choose(&app, &spec, &mut info, &mut urls).await?;
            if video.is_none() && audio.is_none() && spec.streams != StreamSelection::None {
                return Err(CoreError::new(
                    ErrorCode::ResNotFound,
                    "no stream matches the preference",
                )
                .with("task_id", ctx.record.id.to_string()));
            }
            // 选定码流后补上 on_stream_selected 的变量，渲染最终路径（草案 02 §7.2）
            let mut vars = spec.naming.vars.clone();
            if let Some(v) = video {
                if let Some(q) = VideoQuality::from_qn(v.qn) {
                    vars.insert("video_quality".into(), NValue::Text(q.as_str().into()));
                }
                if let Some(c) = VideoCodec::from_codecid(v.codecid) {
                    vars.insert("video_codec".into(), NValue::Text(c.as_str().into()));
                }
            }
            if let Some(q) = audio.and_then(AudioQuality::from_id) {
                vars.insert("audio_quality".into(), NValue::Text(q.as_str().into()));
            }
            let segments = render(
                &spec.naming,
                &vars,
                &spec.output_dir,
                true,
                &reserved_suffix(&cfg.naming.qualifiers),
            )?;
            let stem = join(&spec.output_dir, &segments);
            let ext = if spec.keep_streams && (video.is_some() || audio.is_some()) {
                raw_ext(info.form, video.is_some())
            } else if video.is_some() {
                container_ext(spec.postprocess.container)
            } else if let Some(id) = audio {
                audio_ext(&info, id, spec.postprocess.m4a_to_mp3)
            } else {
                ""
            };
            let audio_file_ext = audio.filter(|_| !spec.keep_streams).map_or("m4a", |id| {
                audio_ext(&info, id, spec.postprocess.m4a_to_mp3)
            });
            let both = video.is_some() && audio.is_some();
            let layout = if spec.keep_streams && both && info.form == MediaForm::Dash {
                Streams::Separate
            } else {
                stream_layout(&spec.postprocess, info.form, both)
            };
            let profile = VariantProfile {
                kind: match (video.is_some(), audio.is_some()) {
                    (true, true) => VariantKind::Av,
                    (true, false) => VariantKind::VideoOnly,
                    (false, true) => VariantKind::AudioOnly,
                    (false, false) => VariantKind::AttachmentsOnly,
                },
                video_quality: video
                    .and_then(|v| VideoQuality::from_qn(v.qn))
                    .map(|q| q.as_str().to_owned()),
                video_codec: video
                    .and_then(|v| VideoCodec::from_codecid(v.codecid))
                    .map(|c| c.as_str().to_owned()),
                audio_quality: audio
                    .and_then(AudioQuality::from_id)
                    .map(|q| q.as_str().to_owned()),
                // 没有合并的两个文件不算某个容器的成品：以后要合并的版本时不当成"已有"
                container: (!ext.is_empty() && layout != Streams::Separate && !spec.keep_streams)
                    .then(|| ext.to_owned()),
                original_files: layout != Streams::Merged || spec.keep_streams,
                inferred: false,
            };
            // 查重第 2 检查点：按实际变体判定（草案 03 §6.1）。用户回答过时按回答执行。
            // "不合并，直接保留"不查重：用户已经明确要这些流，跳过会把它们丢在临时目录里；已有的版本也不覆盖
            let source_key = ctx.record.source_key.clone();
            let mut retire = None;
            if !source_key.is_empty() && !spec.keep_streams {
                let mut variants = app.inner.library.dedup_variants(&source_key).await?;
                let mut case = bili23_library::dedup::assess(&variants, &profile);
                let policy =
                    |case| bili23_library::dedup::decide(case, &spec.dedup, !spec.non_interactive);
                // "文件缺失时先查找"：在保存位置里找一遍，找到后按新的情形判定；找不到就照常下载
                if !ctx.decision_is_new && policy(case) == DedupAction::FindFirst {
                    variants = app
                        .find_missing_files(&source_key, &spec.output_dir)
                        .await?;
                    case = bili23_library::dedup::assess(&variants, &profile);
                }
                // 刚给出的回答不是该情形允许的动作时按跳过处理（`DedupCase::allowed_actions`）；
                // 以前给出的回答不再适用时（中途情形变了），按策略重新判定
                let answer = ctx
                    .decision
                    .as_ref()
                    .and_then(|d| d.get("choice"))
                    .and_then(Json::as_str)
                    .and_then(|c| {
                        DedupAction::from_code(c)
                            .filter(|a| case.allows(*a) && *a != DedupAction::Ask)
                            .or(ctx.decision_is_new.then_some(DedupAction::Skip))
                    });
                let answered = answer.is_some();
                let action = answer.unwrap_or_else(|| policy(case));
                match action {
                    DedupAction::Skip => {
                        return Ok(ResolveOutcome::Skip {
                            reason: json!({"kind": "exists", "case": case, "profile": profile, "answered": answered}),
                        });
                    }
                    DedupAction::Overwrite | DedupAction::Replace => {
                        retire = Some(retire_plan(&app, &source_key, &profile, action).await?);
                    }
                    DedupAction::Ask => {
                        let existing: Vec<Json> = variants
                            .iter()
                            .map(|(p, st)| json!({"profile": p, "status": st}))
                            .collect();
                        return Ok(ResolveOutcome::Ask {
                            question: json!({"case": case, "profile": profile, "existing": existing}),
                        });
                    }
                    // `find_first`：已经查找过，文件仍然缺失
                    _ => {}
                }
            }
            // 产物组预留：与磁盘上已有的文件、其他任务的预留冲突时整组改名（D4），此后最终路径不再改变
            let dir = stem.parent().map(Path::to_path_buf).unwrap_or_default();
            let base = stem
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let reserved = app
                .inner
                .library
                .reserve(
                    ctx.record.id,
                    &source_key,
                    &dir,
                    &base,
                    group_suffixes(
                        ext,
                        &layout.extensions(audio_file_ext),
                        &spec.extras.cover_format,
                        &cfg.naming.qualifiers,
                    ),
                )
                .await?;
            let stem = dir.join(reserved);
            let temp = spec
                .output_dir
                .join(TEMP_DIR)
                .join(ctx.record.id.to_string());
            let hevc = video
                .is_some_and(|v| VideoCodec::from_codecid(v.codecid) == Some(VideoCodec::Hevc));
            let plan = Plan {
                stem: stem.clone(),
                temp: temp.clone(),
                form: info.form,
                has_video: video.is_some(),
                hevc,
                main_ext: ext,
                audio_ext: audio_file_ext,
                streams: layout,
                profile,
                main: None,
                extra_files: Vec::new(),
                embedded: Vec::new(),
                retire,
                notes: Vec::new(),
            };
            self.plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(ctx.record.id, plan);
            let selected = serde_json::to_value(selected_streams(&spec, &info, video, audio, ext))
                .unwrap_or_default();
            let resolver = AppResolver {
                inner: self.inner.clone(),
                temp,
                cdn: cdn_options(&cfg.download),
                form: info.form,
                video,
                audio,
                state: Mutex::new((info, urls)),
                spec,
            };
            Ok(ResolveOutcome::Ready {
                resolver: Arc::new(resolver),
                final_path: Some(stem.to_string_lossy().into_owned()),
                selected: Some(selected),
            })
        })
    }

    #[allow(clippy::too_many_lines)] // 附加内容获取、嵌入、合并、改名、另存是一条顺序流程
    fn post_process<'a>(
        &'a self,
        ctx: &'a TaskContext,
        files: &'a FallbackOutcome,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<CoreError>, CoreError>> {
        Box::pin(async move {
            let app = self.app()?;
            let spec = spec_of(&ctx.record)?;
            let plan = self
                .plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&ctx.record.id)
                .cloned()
                .ok_or_else(|| CoreError::new(ErrorCode::Internal, "missing plan for task"))?;
            // 只下载附加内容（attachments_only）时没有主文件：附加内容照样取回、另存，不运行 FFmpeg
            let attachments_only = files.files.is_empty();
            let part = |key: &str| {
                files
                    .files
                    .iter()
                    .find(|(f, _)| f.key == key)
                    .map(|(f, _)| f.part_path.clone())
            };
            let ext = plan.main_ext;
            let out_tmp = plan.temp.join(format!("out.{ext}"));
            let mkv = ext == "mkv";
            let embed_subtitles = spec.extras.embed_subtitles
                && plan.has_video
                && !spec.keep_streams
                && !attachments_only
                && matches!(ext, "mp4" | "mkv");
            let source_key = ctx.record.source_key.clone();
            // 附加内容：先取回来，要嵌入的写进临时目录（#488：任何一项失败都只降级）
            let mut warnings: Vec<CoreError> = Vec::new();
            let fetched = match (&spec.item, spec.extras.any()) {
                (Some(item), true) => {
                    let meta = spec.meta.clone().unwrap_or(Json::Null);
                    let target = bili23_api::extras::ExtrasTarget::from_item(item, &meta);
                    let want_subs = spec.extras.subtitles || embed_subtitles;
                    let xplan = bili23_api::extras::ExtrasPlan {
                        danmaku: !spec.extras.danmaku_formats.is_empty()
                            || (spec.extras.embed_danmaku && mkv),
                        subtitles: want_subs,
                        subtitle_languages: (!spec.extras.subtitle_languages.is_empty())
                            .then(|| spec.extras.subtitle_languages.clone()),
                        chapters: spec.extras.chapters && plan.has_video,
                        cover: (spec.extras.cover || spec.extras.embed_cover)
                            .then(|| fetched_cover_ext(&spec.extras).to_owned()),
                        metadata: spec.extras.nfo || spec.extras.json_metadata,
                    };
                    let ex = bili23_api::extras::fetch(&app.inner.api, &target, &xplan).await?;
                    warnings.extend(ex.warnings.iter().cloned());
                    Some(ex)
                }
                _ => None,
            };
            let notes = fetched
                .as_ref()
                .map(|ex| absent_extras(&spec, ex, plan.has_video))
                .unwrap_or_default();
            if attachments_only {
                // 没有主文件：附加内容按预留的基名另存（`write_extras` 只取路径的目录与文件名，扩展名是占位）
                let mut extra_files = Vec::new();
                if let Some(ex) = &fetched {
                    let main = plan.stem.with_file_name(format!(
                        "{}.none",
                        plan.stem
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ));
                    if let Some(dir) = main.parent() {
                        tokio::fs::create_dir_all(dir)
                            .await
                            .map_err(|e| bili23_download::fetch::io_error(&e, dir))?;
                    }
                    extra_files = write_extras(&app, &spec, ctx, &main, ex, &mut warnings).await;
                }
                if let Some(p) = self
                    .plans
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get_mut(&ctx.record.id)
                {
                    p.extra_files = extra_files;
                    p.notes = notes;
                }
                remove_temp(&plan.temp).await;
                return Ok(warnings);
            }
            let ffmpeg = if spec.keep_streams {
                PathBuf::new()
            } else {
                app.ffmpeg().map_err(|e| e.with(CAN_KEEP_STREAMS, true))?
            };
            let mut embedded: Vec<String> = Vec::new();
            let mut extras = bili23_media::ffmpeg::Extras {
                source_key: (!source_key.is_empty()).then(|| source_key.clone()),
                ..bili23_media::ffmpeg::Extras::default()
            };
            if let (Some(ex), true) = (&fetched, plan.has_video && !spec.keep_streams) {
                let embed_bytes = if !spec.extras.embed_cover {
                    None
                } else if matches!(fetched_cover_ext(&spec.extras), "jpg" | "png") {
                    ex.cover.clone()
                } else {
                    // 另存的格式（webp / avif）不能嵌入：按 jpg 再取一次
                    match bili23_api::extras::fetch_cover(&app.inner.api, &spec.cover, "jpg").await
                    {
                        Ok(b) => Some(b),
                        Err(e) => {
                            warnings.push(e.with("extra", "cover"));
                            None
                        }
                    }
                };
                if let Some(bytes) = &embed_bytes {
                    let ext = match fetched_cover_ext(&spec.extras) {
                        "png" => "png",
                        _ => "jpg",
                    };
                    let f = plan.temp.join(format!("cover.{ext}"));
                    match tokio::fs::write(&f, bytes).await {
                        Ok(()) => {
                            extras.cover = Some(f);
                            embedded.push("cover".into());
                        }
                        Err(e) => warnings
                            .push(bili23_download::fetch::io_error(&e, &f).with("extra", "cover")),
                    }
                }
                if spec.extras.chapters
                    && let Some(vp) = ex.view_points.as_ref().filter(|v| !v.is_empty())
                {
                    let duration = spec
                        .item
                        .as_ref()
                        .map_or(0, |i| i64::try_from(i.duration).unwrap_or(0));
                    let f = plan.temp.join("chapters.txt");
                    match tokio::fs::write(&f, bili23_media::chapter::to_ffmetadata(vp, duration))
                        .await
                    {
                        Ok(()) => {
                            extras.chapter = Some(f);
                            embedded.push("chapters".into());
                        }
                        Err(e) => warnings.push(
                            bili23_download::fetch::io_error(&e, &f).with("extra", "chapters"),
                        ),
                    }
                }
                // 旧版随包 FFmpeg 缺少 mov_text，跳过字幕并提示，避免整个视频合并失败。
                if embed_subtitles
                    && !mkv
                    && !ex.subtitles.is_empty()
                    && !has_mov_text(&ffmpeg).await
                {
                    warnings.push(
                        CoreError::new(
                            ErrorCode::MediaComponentMissing,
                            "FFmpeg 缺少 mov_text 编码器，未能嵌入 MP4 字幕",
                        )
                        .with("extra", "subtitle")
                        .with("missing", serde_json::json!({"encoder": ["mov_text"]})),
                    );
                } else if embed_subtitles {
                    for (i, sub) in ex.subtitles.iter().enumerate() {
                        let f = plan.temp.join(format!("sub.{i}.ass"));
                        let ass = bili23_media::subtitle::to_ass(
                            &sub.data,
                            &sub.lan_doc,
                            &subtitle_style(&spec.extras.subtitle_style),
                        );
                        if tokio::fs::write(&f, ass).await.is_ok() {
                            extras.subtitles.push(bili23_media::ffmpeg::SubtitleTrack {
                                file: f,
                                title: Some(sub.lan_doc.clone()),
                                language: Some(bili23_media::subtitle::iso639_2(&sub.lan)),
                                default: i == 0,
                            });
                        }
                    }
                    if !extras.subtitles.is_empty() {
                        embedded.push("subtitles".into());
                    }
                }
                // 弹幕轨排在字幕轨之后，并且从不设为默认轨：打开视频只显示字幕，弹幕由用户自己打开（与 2.x 相同）
                if spec.extras.embed_danmaku
                    && mkv
                    && let Some(segs) = &ex.danmaku_segments
                {
                    match bili23_media::danmaku::decode_segments(segs) {
                        Ok(elems) if !elems.is_empty() => {
                            let f = plan.temp.join("danmaku.ass");
                            let ass = bili23_media::danmaku_ass::to_ass(
                                &elems,
                                &ctx.record.title,
                                &danmaku_style(&spec.extras.danmaku_style),
                            );
                            match tokio::fs::write(&f, ass).await {
                                Ok(()) => {
                                    extras.subtitles.push(bili23_media::ffmpeg::SubtitleTrack {
                                        file: f,
                                        title: Some("弹幕".into()),
                                        language: Some("chi".into()),
                                        default: false,
                                    });
                                    embedded.push("danmaku".into());
                                }
                                Err(e) => warnings.push(
                                    bili23_download::fetch::io_error(&e, &f)
                                        .with("extra", "danmaku"),
                                ),
                            }
                        }
                        // 同时另存弹幕文件时，`write_extras` 会报同样的警告
                        Err(e) if spec.extras.danmaku_formats.is_empty() => warnings.push(
                            CoreError::new(ErrorCode::MediaDanmakuDecode, e.to_string())
                                .with("extra", "danmaku"),
                        ),
                        Ok(_) | Err(_) => {}
                    }
                }
            }
            let mut jobs: Vec<Vec<std::ffi::OsString>> = Vec::with_capacity(2);
            let mut separate_audio: Option<PathBuf> = None;
            // 原样保留时：主文件直接用下载到的流；分段的视频，其余各段放在旁边
            let mut raw_main: Option<PathBuf> = None;
            let mut raw_parts: Vec<PathBuf> = Vec::new();
            let main_job = match plan.form {
                _ if spec.keep_streams => {
                    if matches!(plan.form, MediaForm::Flv | MediaForm::Mp4) {
                        let mut parts = files.files.iter().map(|(f, _)| f.part_path.clone());
                        raw_main = parts.next();
                        raw_parts = parts.collect();
                    } else {
                        raw_main = part("video").or_else(|| part("audio"));
                        separate_audio = part("video").and_then(|_| part("audio"));
                    }
                    None
                }
                MediaForm::Flv | MediaForm::Mp4 => {
                    let parts: Vec<PathBuf> = files
                        .files
                        .iter()
                        .map(|(f, _)| f.part_path.clone())
                        .collect();
                    let list = plan.temp.join("concat.txt");
                    tokio::fs::write(&list, bili23_media::ffmpeg::concat_list(&parts))
                        .await
                        .map_err(|e| bili23_download::fetch::io_error(&e, &list))?;
                    Some(bili23_media::ffmpeg::merge_video_parts(
                        &list, &out_tmp, &extras,
                    ))
                }
                MediaForm::Dash | MediaForm::M4a => {
                    let audio_job = |a: &Path, out: &Path| {
                        let key = extras.source_key.as_deref();
                        if spec.postprocess.m4a_to_mp3 {
                            bili23_media::ffmpeg::convert_m4a_to_mp3_tagged(a, out, key)
                        } else {
                            bili23_media::ffmpeg::remux_audio_tagged(a, out, key)
                        }
                    };
                    Some(match (part("video"), part("audio")) {
                        (Some(v), Some(a)) if plan.streams != Streams::Separate => {
                            bili23_media::ffmpeg::merge_video_audio(
                                &v, &a, &out_tmp, &extras, plan.hevc,
                            )
                        }
                        (Some(v), audio) => {
                            if let Some(a) = audio {
                                let out = plan.temp.join(format!("out.audio.{}", plan.audio_ext));
                                jobs.push(audio_job(&a, &out));
                                separate_audio = Some(out);
                            }
                            let list = plan.temp.join("concat.txt");
                            tokio::fs::write(
                                &list,
                                bili23_media::ffmpeg::concat_list(std::slice::from_ref(&v)),
                            )
                            .await
                            .map_err(|e| bili23_download::fetch::io_error(&e, &list))?;
                            bili23_media::ffmpeg::merge_video_parts(&list, &out_tmp, &extras)
                        }
                        (None, Some(a)) => audio_job(&a, &out_tmp),
                        (None, None) => return Ok(Vec::new()),
                    })
                }
            };
            if let Some(job) = main_job {
                jobs.insert(0, job);
            }
            let out_tmp = raw_main.unwrap_or(out_tmp);
            for argv in &jobs {
                match bili23_media::runner::run(
                    &ffmpeg,
                    argv,
                    &bili23_media::runner::RunOptions::default(),
                    cancel,
                    |_| {},
                )
                .await
                {
                    Ok(_) => {}
                    Err(bili23_media::runner::RunError::Cancelled) => return Ok(Vec::new()),
                    Err(bili23_media::runner::RunError::Failed(e)) => {
                        tracing::info!(task_id = %ctx.record.id, code = %e.code, context = ?e.context, "ffmpeg failed");
                        return Err(e.with(CAN_KEEP_STREAMS, true));
                    }
                }
            }
            // 覆盖：旧变体移入回收站后改用它原来的基名；回收站失败只警告，新产物按预留的基名另存，旧文件保留（W8-2）
            let mut stem = plan.stem.clone();
            if let Some(r) = plan
                .retire
                .as_ref()
                .filter(|r| r.action == DedupAction::Overwrite)
            {
                match app.inner.library.retire_variants(r.variants.clone()).await {
                    Ok((_, ch)) => {
                        app.publish_library_changes(None, &ch);
                        if let Some(old) =
                            r.old_stem.as_ref().filter(|o| o.parent() == stem.parent())
                        {
                            stem.clone_from(old);
                        }
                    }
                    Err(e) => warnings.push(e.with("dedup", "overwrite")),
                }
            }
            // 基名已经预留过；万一预留之后有人在同一位置放了同名文件，仍然不覆盖（D4）
            let dest = free_name(&stem, ext).await;
            if let Some(dir) = dest.parent() {
                tokio::fs::create_dir_all(dir)
                    .await
                    .map_err(|e| bili23_download::fetch::io_error(&e, dir))?;
            }
            tokio::fs::rename(&out_tmp, &dest)
                .await
                .map_err(|e| bili23_download::fetch::io_error(&e, &dest))?;
            let mut extra_files = Vec::new();
            if let Some(from) = &separate_audio {
                // 视频文件已经就位：音频放不好就是任务失败，不能只当警告
                let to = move_beside(from, &dest, plan.audio_ext).await?;
                extra_files.push((to, FileRole::OriginalAudio, None));
            }
            for (i, from) in raw_parts.iter().enumerate() {
                let to = move_beside(from, &dest, &format!("{}.{ext}", i + 2)).await?;
                extra_files.push((to, FileRole::OriginalVideo, None));
            }
            if let Streams::MergedKeeping(video, audio) = plan.streams {
                for (keep, key, ext, role) in [
                    (video, "video", ORIGINAL_VIDEO_EXT, FileRole::OriginalVideo),
                    (audio, "audio", ORIGINAL_AUDIO_EXT, FileRole::OriginalAudio),
                ] {
                    let Some(from) = part(key).filter(|_| keep) else {
                        continue;
                    };
                    match move_beside(&from, &dest, ext).await {
                        Ok(to) => extra_files.push((to, role, None)),
                        Err(e) => warnings.push(e.with("extra", "original_streams")),
                    }
                }
            }
            if let Some(ex) = &fetched {
                extra_files.extend(write_extras(&app, &spec, ctx, &dest, ex, &mut warnings).await);
            }
            if let Some(p) = self
                .plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_mut(&ctx.record.id)
            {
                p.main = Some(dest.clone());
                p.extra_files = extra_files;
                p.embedded = embedded;
                p.notes = notes;
            }
            // 提示节流：同类警告 60 秒内只发一次通知；警告本身都随任务状态送达（`completed_with_warnings`）
            for w in &warnings {
                let key = bili23_api::extras::WarningThrottle::key(w);
                if self.throttle.allow(&key, Instant::now()) {
                    app.inner.notify(
                        bili23_domain::NoticeSeverity::Warning,
                        w.code,
                        w.context.clone(),
                        bili23_domain::Scope {
                            task_id: Some(ctx.record.id),
                            ..bili23_domain::Scope::default()
                        },
                        None,
                    );
                }
            }
            // 替换：新变体就位之后把旧变体移入回收站；失败只警告，旧变体保留
            if let Some(r) = plan
                .retire
                .as_ref()
                .filter(|r| r.action == DedupAction::Replace)
            {
                match app.inner.library.retire_variants(r.variants.clone()).await {
                    Ok((_, ch)) => app.publish_library_changes(None, &ch),
                    Err(e) => warnings.push(e.with("dedup", "replace")),
                }
            }
            // 合并成功后删掉临时目录
            remove_temp(&plan.temp).await;
            Ok(warnings)
        })
    }

    fn register<'a>(&'a self, ctx: &'a TaskContext) -> BoxFuture<'a, Result<(), CoreError>> {
        Box::pin(async move {
            let app = self.app()?;
            let spec = spec_of(&ctx.record)?;
            let plan = self
                .plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&ctx.record.id)
                .cloned();
            let Some(plan) = plan else {
                // 启动恢复时补做登记：计划随进程丢失，媒体库按 task_id 判断是否已登记过（草案 03 §7）
                return Ok(());
            };
            if ctx.record.source_key.is_empty() {
                return Ok(());
            }
            let mut files: Vec<RegFile> = plan
                .main
                .iter()
                .map(|p| RegFile {
                    path: p.clone(),
                    role: FileRole::Main,
                    group_key: None,
                })
                .collect();
            files.extend(
                plan.extra_files
                    .iter()
                    .map(|(path, role, group_key)| RegFile {
                        path: path.clone(),
                        role: role.clone(),
                        group_key: group_key.clone(),
                    }),
            );
            let reg = Registration {
                task_id: ctx.record.id,
                source_key: ctx.record.source_key.clone(),
                content_kind: ctx.record.content_kind,
                title: ctx.record.title.clone(),
                groups: groups_of(ctx.record.content_kind, Source::of(&spec)),
                meta: item_meta(ctx.record.content_kind, Source::of(&spec)),
                profile: plan.profile.clone(),
                embedded: plan.embedded.clone(),
                completed_at_ms: jiff::Timestamp::now().as_millisecond(),
                download_root: spec.output_dir.clone(),
                files,
            };
            let (_, changes) = app.inner.library.register(reg).await?;
            app.publish_library_changes(None, &changes);
            self.plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&ctx.record.id);
            Ok(())
        })
    }

    fn finished(&self, id: TaskId) -> bili23_download::Finished {
        let plans = self
            .plans
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(p) = plans.get(&id) else {
            return bili23_download::Finished::default();
        };
        bili23_download::Finished {
            // 实际写出的主文件（覆盖时改用了旧文件的基名，与取流时预留的 `名字 (1)` 不同）
            final_path: p
                .main
                .as_ref()
                .map(|m| m.with_extension("").to_string_lossy().into_owned()),
            notes: p.notes.clone(),
        }
    }

    fn discard<'a>(&'a self, record: &'a TaskRecord) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.plans
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&record.id);
            if let Ok(app) = self.app() {
                let _ = app.inner.library.release(record.id).await;
            }
            if let Ok(spec) = spec_of(record) {
                remove_temp(&spec.output_dir.join(TEMP_DIR).join(record.id.to_string())).await;
            }
        })
    }
}

/// 把附加内容另存到成品旁边（草案 02 §6 的产物组：与主文件同一个基名），返回写出的文件与角色。
/// 写不了的项记为警告（#488）。`tvshow.nfo`、`poster.jpg` 已存在时不覆盖（它们被同一季的条目共用）。
#[allow(clippy::too_many_lines)] // 每种附加内容一段，按产物组的顺序排列
async fn write_extras(
    app: &App,
    spec: &TaskSpec,
    ctx: &TaskContext,
    main: &Path,
    ex: &bili23_api::extras::Extras,
    warnings: &mut Vec<CoreError>,
) -> Vec<(PathBuf, FileRole, Option<String>)> {
    use bili23_naming::group::{Artifact, Qualifiers, file_name};
    let cfg = app.config();
    let q = Qualifiers {
        danmaku: cfg.naming.qualifiers.danmaku.clone(),
        subtitle: cfg.naming.qualifiers.subtitle.clone(),
        metadata: cfg.naming.qualifiers.metadata.clone(),
    };
    let dir = main.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = main
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = Vec::new();
    let write = |name: String, bytes: Vec<u8>, role: FileRole, group: Option<String>| {
        let path = dir.join(name);
        (path, bytes, role, group)
    };
    let mut pending: Vec<(PathBuf, Vec<u8>, FileRole, Option<String>)> = Vec::new();

    // 弹幕
    if let Some(segs) = ex
        .danmaku_segments
        .as_ref()
        .filter(|_| !spec.extras.danmaku_formats.is_empty())
    {
        match bili23_media::danmaku::decode_segments(segs) {
            Ok(elems) => {
                let cid = spec.item.as_ref().map_or(0, |i| i.cid);
                for fmt in &spec.extras.danmaku_formats {
                    let text = match fmt.as_str() {
                        "xml" => bili23_media::danmaku::to_xml(&elems, cid),
                        "json" => bili23_media::danmaku::to_json(&elems),
                        _ => bili23_media::danmaku_ass::to_ass(
                            &elems,
                            &ctx.record.title,
                            &danmaku_style(&spec.extras.danmaku_style),
                        ),
                    };
                    let name = file_name(&stem, &Artifact::Danmaku { ext: fmt.clone() }, &q);
                    pending.push(write(
                        name,
                        text.into_bytes(),
                        FileRole::Danmaku {
                            format: fmt.clone(),
                        },
                        None,
                    ));
                }
            }
            Err(e) => warnings.push(
                CoreError::new(ErrorCode::MediaDanmakuDecode, e.to_string())
                    .with("extra", "danmaku"),
            ),
        }
    }
    // 字幕
    if spec.extras.subtitles {
        let fmt = spec.extras.subtitle_format.as_str();
        for sub in &ex.subtitles {
            let text = match fmt {
                "ass" => bili23_media::subtitle::to_ass(
                    &sub.data,
                    &sub.lan_doc,
                    &subtitle_style(&spec.extras.subtitle_style),
                ),
                "lrc" => bili23_media::subtitle::to_lrc(&sub.data),
                "txt" => bili23_media::subtitle::to_txt(&sub.data),
                "json" => bili23_media::subtitle::to_json(&sub.data),
                _ => bili23_media::subtitle::to_srt(&sub.data),
            };
            let name = file_name(
                &stem,
                &Artifact::Subtitle {
                    lang: sub.lan.clone(),
                    ext: fmt.to_owned(),
                },
                &q,
            );
            pending.push(write(
                name,
                text.into_bytes(),
                FileRole::Subtitle {
                    lang: sub.lan.clone(),
                    format: fmt.to_owned(),
                },
                None,
            ));
        }
    }
    // 封面
    if spec.extras.cover
        && let Some(bytes) = &ex.cover
    {
        let ext = fetched_cover_ext(&spec.extras);
        let name = file_name(&stem, &Artifact::Cover { ext: ext.into() }, &q);
        pending.push(write(name, bytes.clone(), FileRole::Cover, None));
    }
    // NFO 与 JSON 元数据
    if let Some(item) = spec
        .item
        .as_ref()
        .filter(|_| spec.extras.nfo || spec.extras.json_metadata)
    {
        let meta = spec.meta.clone().unwrap_or(Json::Null);
        let tags = ex.tags.clone().unwrap_or(bili23_domain::Tags {
            status: bili23_domain::TagsStatus::Empty,
            details: Vec::new(),
        });
        let tz = time_zone(&spec.naming.timezone);
        let input = bili23_media::metadata::MetadataInput {
            source_key: &ctx.record.source_key,
            title: &ctx.record.title,
            item,
            meta: &meta,
            tags: &tags,
            description: ex.description.as_deref(),
            tz: &tz,
        };
        if spec.extras.nfo {
            let group = groups_of(ctx.record.content_kind, Source::of(spec))
                .first()
                .map(|g| g.group_key.clone());
            for f in bili23_media::metadata::to_nfo(&input) {
                match f.kind {
                    bili23_media::metadata::NfoKind::Item => {
                        let name = file_name(&stem, &Artifact::Nfo, &q);
                        pending.push(write(name, f.contents.into_bytes(), FileRole::Nfo, None));
                    }
                    bili23_media::metadata::NfoKind::TvShow => {
                        let name = bili23_naming::group::TVSHOW_NFO.to_owned();
                        if tokio::fs::metadata(dir.join(&name)).await.is_err() {
                            pending.push(write(
                                name,
                                f.contents.into_bytes(),
                                FileRole::TvshowNfo,
                                group.clone(),
                            ));
                        }
                        if let Some(bytes) = poster(app, &dir, &meta, warnings).await {
                            let name = bili23_naming::group::POSTER.to_owned();
                            pending.push(write(name, bytes, FileRole::Poster, group.clone()));
                        }
                    }
                }
            }
        }
        if spec.extras.json_metadata {
            let name = file_name(&stem, &Artifact::Metadata, &q);
            let text = bili23_media::metadata::to_json(&input);
            pending.push(write(name, text.into_bytes(), FileRole::InfoJson, None));
        }
    }
    for (path, bytes, role, group) in pending {
        match tokio::fs::write(&path, bytes).await {
            Ok(()) => out.push((path, role, group)),
            Err(e) => warnings
                .push(bili23_download::fetch::io_error(&e, &path).with("extra", role.to_string())),
        }
    }
    out
}

/// `tvshow.nfo` 旁边的海报，供 Jellyfin、Kodi 使用。已有 `poster.jpg`（可能是用户自己放的）或没有海报地址时为 `None`；
/// 取不到时记为警告。
async fn poster(
    app: &App,
    dir: &Path,
    meta: &Json,
    warnings: &mut Vec<CoreError>,
) -> Option<Vec<u8>> {
    let url = meta.get("poster")?.as_str().filter(|u| !u.is_empty())?;
    if tokio::fs::metadata(dir.join(bili23_naming::group::POSTER))
        .await
        .is_ok()
    {
        return None;
    }
    match bili23_api::extras::fetch_cover(&app.inner.api, url, "jpg").await {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            warnings.push(e.with("extra", "poster"));
            None
        }
    }
}

/// 两份任务参数表达的是不是同一个意图：输出目录、流偏好、流选择、附加内容、后处理、查重策略、
/// 命名规则的内容都相同。不比较命名变量（含建任务时间等）与是否交互。
fn same_intent(a: &TaskSpec, b: &TaskSpec) -> bool {
    a.output_dir == b.output_dir
        && a.preference == b.preference
        && a.streams == b.streams
        && a.extras == b.extras
        && a.postprocess == b.postprocess
        && a.dedup == b.dedup
        && a.keep_streams == b.keep_streams
        && a.naming.rule.template == b.naming.rule.template
        && a.naming.rule.options == b.naming.rule.options
}

/// 预检输出目录：建出来（已经存在也行），再在里面建、删一次临时目录，确认能写。
async fn check_output_dir(dir: &Path) -> Result<(), CoreError> {
    let bad =
        |e: &std::io::Error| bili23_download::fetch::io_error(e, dir).with("field", "output_dir");
    tokio::fs::create_dir_all(dir).await.map_err(|e| bad(&e))?;
    let probe = dir.join(TEMP_DIR);
    tokio::fs::create_dir_all(&probe)
        .await
        .map_err(|e| bad(&e))?;
    // 其他任务正在用临时目录时删不掉，忽略
    let _ = tokio::fs::remove_dir(&probe).await;
    Ok(())
}

/// 要了、但这个条目本来就没有的附加内容（取的过程没有出错）：字幕、章节。给用户的说明，不算警告。
fn absent_extras(spec: &TaskSpec, ex: &bili23_api::extras::Extras, has_video: bool) -> Vec<String> {
    let degraded = |names: &[&str]| {
        ex.warnings.iter().any(|w| {
            w.context
                .get("extra")
                .and_then(Json::as_str)
                .is_some_and(|x| names.contains(&x))
        })
    };
    let mut out = Vec::new();
    if spec.extras.subtitles && ex.subtitles.is_empty() && !degraded(&["subtitle", "player_info"]) {
        out.push(if ex.subtitles_filtered {
            "no_matching_subtitles".to_owned()
        } else {
            "no_subtitles".to_owned()
        });
    }
    if spec.extras.chapters
        && has_video
        && ex.view_points.as_ref().is_none_or(Vec::is_empty)
        && !degraded(&["player_info"])
    {
        out.push("no_chapters".to_owned());
    }
    out
}

/// 删除任务的临时目录；`.bili23-tmp` 空了也一并删除（还有其他任务在用时删除会失败，忽略即可）。
async fn remove_temp(task_temp: &Path) {
    let _ = tokio::fs::remove_dir_all(task_temp).await;
    if let Some(parent) = task_temp.parent() {
        let _ = tokio::fs::remove_dir(parent).await;
    }
}

/// 把临时目录中的流文件移到主文件旁边，基名相同；同名文件已存在时另取名字。返回最终路径。
async fn move_beside(from: &Path, main: &Path, ext: &str) -> Result<PathBuf, CoreError> {
    let to = free_name(&main.with_extension(""), ext).await;
    tokio::fs::rename(from, &to)
        .await
        .map_err(|e| bili23_download::fetch::io_error(&e, &to))?;
    Ok(to)
}

/// 不覆盖已有文件：同名时改用 `stem (1)`、`stem (2)`……（D4：不同条目之间不覆盖）。
async fn free_name(stem: &Path, ext: &str) -> PathBuf {
    let base = stem
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = stem.parent().map(Path::to_path_buf).unwrap_or_default();
    for n in 0u32.. {
        let name = if n == 0 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({n}).{ext}")
        };
        let p = dir.join(name);
        if tokio::fs::metadata(&p).await.is_err() {
            return p;
        }
    }
    unreachable!("u32 用尽之前总能找到空位")
}

impl App {
    /// 当前配置下的 FFmpeg（ADR-005 §3：随包 / 系统 / 用户指定；环境变量 `BILI23_FFMPEG_DIR` 优先）。
    ///
    /// # Errors
    ///
    /// 找不到 FFmpeg（`MEDIA_FFMPEG_MISSING`）。
    pub fn ffmpeg(&self) -> Result<PathBuf, CoreError> {
        self.locate_ffmpeg().map(|l| l.ffmpeg)
    }

    pub(crate) fn locate_ffmpeg(&self) -> Result<bili23_media::locate::Located, CoreError> {
        use bili23_media::locate::{Env, Source, locate};
        use bili23_store::config::FfmpegSource;
        let cfg = self.config();
        let source = match cfg.postprocess.ffmpeg_source {
            FfmpegSource::Bundled => Source::Bundled,
            FfmpegSource::System => Source::System,
            FfmpegSource::Custom => {
                Source::Custom(cfg.postprocess.ffmpeg_dir.clone().unwrap_or_default())
            }
        };
        let env = Env::current();
        locate(&source, &env).or_else(|e| match source {
            // 开发环境与从源码运行时没有随包的 FFmpeg：退回系统 PATH
            Source::Bundled => locate(&Source::System, &env).map_err(|_| e),
            _ => Err(e),
        })
    }

    /// 启动任务服务（使用正式的流水线）并派发排队的任务，即 `ensure_tasks_mode(TaskMode::Run)`。重复调用无效果。
    ///
    /// # Errors
    ///
    /// 见 [`App::ensure_tasks_mode`]。
    pub async fn ensure_tasks(&self) -> Result<(), CoreError> {
        self.ensure_tasks_mode(crate::tasks::TaskMode::Run).await
    }

    /// `task.create`：由解析会话中的节点建任务。每个节点一个任务；节点不是可下载的条目、或者还没有展开时报
    /// `ARG_INVALID`（整批都不建；W21-c：展开由调用方编排）。同一批中来源键相同的节点只建第一个，其余列在结果的
    /// `duplicates` 中（W21-c）。新任务的顺序与去重后的节点顺序相同。
    ///
    /// 同一来源键已有没有结束的任务时：选项（输出目录、流偏好、流选择、附加内容、后处理、查重策略、命名规则）相同就复用它，
    /// 列在 `reused`；不同就删除旧任务、按这次的选项新建，旧任务列在 `replaced`（ADR-006"CLI 易用性补丁第 2 轮"）。
    ///
    /// # Errors
    ///
    /// 会话或节点无效（`ARG_INVALID`）；没有输出目录（`ARG_INVALID`）；输出目录建不出来或不能写（`IO_*`，
    /// `context.field = "output_dir"`）；要下载音视频却找不到 FFmpeg（`MEDIA_FFMPEG_MISSING`）；命名规则无效
    /// （`ARG_INVALID_NAMING_RULE`）；查重策略中有不允许的取值（`ARG_INVALID`）；任务服务启动失败。
    #[allow(clippy::too_many_lines)] // 逐个节点：命名输入 → 去重 → 任务参数 → 查重第 1 检查点，是一条顺序流程
    pub async fn task_create(
        &self,
        session: SessionId,
        node_ids: Vec<NodeId>,
        opts: CreateOptions,
    ) -> Result<CreateReport, CoreError> {
        let cfg = self.config();
        let output_dir = opts
            .output_dir
            .clone()
            .or_else(|| self.default_output_dir())
            .ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "no output directory")
                    .with("field", "output_dir")
            })?;
        let preference = opts
            .preference
            .clone()
            .unwrap_or_else(|| self.stream_preference());
        let streams = opts.streams.unwrap_or(cfg.download.streams);
        let dedup = opts.dedup.unwrap_or(cfg.library.dedup);
        if let Err((key, action)) = dedup.validate() {
            return Err(CoreError::new(
                ErrorCode::ArgInvalid,
                "dedup action not allowed for this case",
            )
            .with("field", format!("dedup.{key}"))
            .with("value", action.as_str()));
        }
        let extras = apply_extras(&cfg, opts.extras.as_ref())?;
        // 预检（联网下载之前报错，不建任务）：输出目录能建、能写；要音视频时找得到 FFmpeg
        check_output_dir(&output_dir).await?;
        if streams != StreamSelection::None {
            self.ffmpeg()?;
        }
        let rules = self.rule_picker(opts.naming_rule.as_deref())?;
        let unfinished = self.unfinished_by_source().await?;
        let store = self.task_store().await?;
        let mut order = Vec::with_capacity(node_ids.len());
        let mut reused = Vec::new();
        // 选项不同、要替换的旧任务：(旧任务, 新任务)
        let mut replacing: Vec<(TaskId, TaskId)> = Vec::new();
        let now_ms = jiff::Timestamp::now().as_millisecond();
        let batch = crate::ids::task().to_string();
        let mut tasks = Vec::with_capacity(node_ids.len());
        let mut seen_keys = std::collections::HashSet::new();
        let mut duplicates = Vec::new();
        for node in &node_ids {
            let input = self.naming_input(session, *node)?;
            let (view, _) = self.node_detail(session, *node).await?;
            let item = view.item.ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "node is not an item")
                    .with("node_id", node.to_string())
            })?;
            // 会话内重复的条目只建第一个（W21-c；草案 01 §3.3）
            if let Some(k) = &item.source_key
                && !seen_keys.insert(k.to_string())
            {
                duplicates.push(*node);
                continue;
            }
            let i = tasks.len();
            let target = StreamTarget::from_item(&item.item).ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "node needs to be resolved first")
                    .with("node_id", node.to_string())
            })?;
            let mut vars = input.vars.clone();
            crate::naming_ops::add_create_vars(
                &mut vars,
                now_ms / 1000,
                opts.batch_start.unwrap_or(1) + i as u64,
            );
            let rule = rules.pick(input.context)?;
            let naming = NamingSnapshot {
                rule,
                context: input.context,
                reason: input.reason,
                vars,
                timezone: cfg.naming.timezone.clone(),
                compat_260: cfg.naming.compat_260,
            };
            let preview = render(
                &naming,
                &naming.vars,
                &output_dir,
                false,
                &reserved_suffix(&cfg.naming.qualifiers),
            )?;
            let spec = TaskSpec {
                v: SPEC_VERSION,
                target,
                preference: preference.clone(),
                streams,
                postprocess: Postprocess {
                    merge: opts.merge.unwrap_or(cfg.postprocess.merge),
                    ..cfg.postprocess.clone()
                },
                output_dir: output_dir.clone(),
                naming,
                meta: input.meta.clone(),
                cover: item.item.cover.clone(),
                extras: extras.clone(),
                item: Some(item.item.clone()),
                dedup,
                non_interactive: opts.non_interactive,
                keep_streams: false,
            };
            // 同一来源键已有没有结束的任务：选项相同时复用它（沿用断点），不同时按这次的选项新建、替换掉旧任务
            let mut replaces = None;
            if let Some(k) = &item.source_key
                && let Some((id, _)) = unfinished.get(&k.to_string())
            {
                let old = store
                    .record(*id)
                    .await?
                    .and_then(|r| serde_json::from_value::<TaskSpec>(r.spec).ok());
                if old.is_some_and(|o| same_intent(&o, &spec)) {
                    order.push(*id);
                    reused.push(*id);
                    continue;
                }
                replaces = Some(*id);
            }
            // 查重第 1 检查点（草案 03 §6.1）：按偏好初判。只有策略为"跳过"时在这里生效；
            // "询问"要等选定码流后按实际变体判断（第 2 检查点），避免按偏好误判
            let key = item
                .source_key
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default();
            let mut state = TaskState::Queued;
            if !key.is_empty() {
                let wanted = preference_profile(&spec);
                let variants = self.inner.library.dedup_variants(&key).await?;
                let case = bili23_library::dedup::assess(&variants, &wanted);
                if bili23_library::dedup::decide(case, &dedup, true) == DedupAction::Skip {
                    state = TaskState::Skipped;
                }
            }
            let id = crate::ids::task();
            if let Some(old) = replaces {
                replacing.push((old, id));
            }
            order.push(id);
            tasks.push(NewTask {
                id,
                state,
                title: item.item.title.clone(),
                content_kind: item.item.content,
                source_key: item.source_key.map(|k| k.to_string()).unwrap_or_default(),
                batch_id: Some(batch.clone()),
                created_at_ms: now_ms,
                preview_path: Some(join(&output_dir, &preview).to_string_lossy().into_owned()),
                spec: serde_json::to_value(&spec)
                    .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?,
            });
        }
        // 先删掉被替换的旧任务（清理它的临时文件、释放预留），再派发；删不掉的（正在运行）改为复用
        let mut replaced = Vec::new();
        if !replacing.is_empty() {
            let rejected: std::collections::HashSet<TaskId> = self
                .task_remove(replacing.iter().map(|(old, _)| *old).collect())
                .await?
                .into_iter()
                .map(|r| r.id)
                .collect();
            for (old, new) in replacing {
                if rejected.contains(&old) {
                    tasks.retain(|t| t.id != new);
                    if let Some(slot) = order.iter_mut().find(|x| **x == new) {
                        *slot = old;
                    }
                    reused.push(old);
                } else {
                    replaced.push(old);
                }
            }
        }
        if !tasks.is_empty() || !reused.is_empty() {
            self.ensure_tasks().await?;
        }
        if !tasks.is_empty() {
            self.create_tasks(tasks).await?;
        }
        // 复用的任务：暂停的继续、失败的重试；排队与等待决定的照旧
        let of = |s: TaskState| -> Vec<TaskId> {
            reused
                .iter()
                .filter(|id| unfinished.values().any(|(u, st)| u == *id && *st == s))
                .copied()
                .collect()
        };
        let (paused, failed) = (of(TaskState::Paused), of(TaskState::Failed));
        if !paused.is_empty() {
            self.task_resume(paused).await?;
        }
        if !failed.is_empty() {
            self.task_retry(failed).await?;
        }
        Ok(CreateReport {
            tasks: order,
            duplicates,
            reused,
            replaced,
        })
    }

    /// 把 Unix 时间戳（秒）显示为日期 `YYYY-MM-DD`，时区按配置 `naming.timezone`（默认本机时区）；`ts <= 0` 时为 `None`。
    pub fn display_date(&self, ts: i64) -> Option<String> {
        if ts <= 0 {
            return None;
        }
        let tz = time_zone(&self.config().naming.timezone);
        let t = jiff::Timestamp::from_second(ts).ok()?;
        Some(tz.to_datetime(t).date().to_string())
    }

    /// 默认输出目录：配置 `download.default_dir`，没有设置时用系统的"下载"目录。
    pub fn default_output_dir(&self) -> Option<PathBuf> {
        self.config()
            .download
            .default_dir
            .or_else(bili23_platform::paths::system_download_dir)
    }

    /// 没有结束的任务（排队、运行中、暂停、失败、等待决定），按来源键。
    pub(crate) async fn unfinished_by_source(
        &self,
    ) -> Result<HashMap<String, (TaskId, TaskState)>, CoreError> {
        let mut out = HashMap::new();
        let mut q = TaskListQuery {
            states: vec![
                TaskState::Queued,
                TaskState::Resolving,
                TaskState::Downloading,
                TaskState::PostProcessing,
                TaskState::Registering,
                TaskState::Paused,
                TaskState::Failed,
                TaskState::AwaitingDecision,
            ],
            limit: 1000,
            ..TaskListQuery::default()
        };
        loop {
            let page = self.task_list(q.clone()).await?;
            for t in page.items {
                if !t.source_key.is_empty() {
                    out.entry(t.source_key).or_insert((t.id, t.state));
                }
            }
            match page.next {
                Some(n) => q.after = Some(n),
                None => break,
            }
        }
        Ok(out)
    }
}

/// 配置中的弹幕样式换成生成 ASS 用的样式。
fn danmaku_style(
    s: &bili23_store::config::DanmakuStyle,
) -> bili23_media::danmaku_ass::DanmakuStyle {
    bili23_media::danmaku_ass::DanmakuStyle {
        font: s.font.clone(),
        font_size: s.font_size,
        bold: s.bold,
        italic: s.italic,
        underline: s.underline,
        strike: s.strike,
        border: s.border,
        shadow: s.shadow,
        display_area: s.display_area,
        opacity: s.opacity,
        scroll_duration: s.scroll_duration,
        static_duration: s.static_duration,
        min_gap: s.min_gap,
        width: s.width,
        height: s.height,
    }
}

async fn has_mov_text(ffmpeg: &Path) -> bool {
    use bili23_media::components::{parse_format_list, query_blocking};

    let ffmpeg = ffmpeg.to_owned();
    tokio::task::spawn_blocking(move || {
        parse_format_list(&query_blocking(&ffmpeg, "-encoders"))
            .iter()
            .any(|codec| codec == "mov_text")
    })
    .await
    .unwrap_or(false)
}

/// 配置中的字幕样式换成生成 ASS 用的样式。
fn subtitle_style(s: &bili23_store::config::SubtitleStyle) -> bili23_media::subtitle::AssStyle {
    bili23_media::subtitle::AssStyle {
        font_name: s.font.clone(),
        font_size: s.font_size,
        bold: s.bold,
        italic: s.italic,
        underline: s.underline,
        strike: s.strike,
        border: s.border,
        shadow: s.shadow,
        primary: s.primary.clone(),
        secondary: s.secondary.clone(),
        border_color: s.border_color.clone(),
        shadow_color: s.shadow_color.clone(),
        margin_l: s.margin_left,
        margin_r: s.margin_right,
        margin_v: s.margin_vertical,
        width: s.width,
        height: s.height,
        alignment: s.alignment,
    }
}

/// 取封面用的格式：要另存时用配置的格式；只嵌入主文件时用 jpg。
fn fetched_cover_ext(e: &bili23_store::config::Extras) -> &str {
    if e.cover {
        e.cover_format.as_str()
    } else {
        "jpg"
    }
}

/// 附加内容：配置 `extras.*` 加上建任务时的覆盖，按配置的规则校验。
fn apply_extras(
    cfg: &bili23_store::Config,
    o: Option<&bili23_domain::ExtrasOverride>,
) -> Result<bili23_store::config::Extras, CoreError> {
    let mut e = cfg.extras.clone();
    let Some(o) = o else { return Ok(e) };
    if let Some(f) = &o.danmaku_formats {
        e.danmaku_formats.clone_from(f);
    }
    let set = |dst: &mut bool, v: Option<bool>| {
        if let Some(v) = v {
            *dst = v;
        }
    };
    set(&mut e.subtitles, o.subtitles);
    set(&mut e.cover, o.cover);
    if let Some(f) = &o.subtitle_format {
        e.subtitle_format.clone_from(f);
    }
    if let Some(l) = &o.subtitle_languages {
        e.subtitle_languages.clone_from(l);
    }
    if let Some(f) = &o.cover_format {
        e.cover_format.clone_from(f);
    }
    set(&mut e.nfo, o.nfo);
    set(&mut e.json_metadata, o.json_metadata);
    set(&mut e.chapters, o.chapters);
    let mut check = cfg.clone();
    check.extras = e.clone();
    check.validate().map_err(|i| {
        let value = match i.key {
            "extras.cover_format" => e.cover_format.clone(),
            "extras.subtitle_format" => e.subtitle_format.clone(),
            "extras.subtitle_languages" => e.subtitle_languages.join(","),
            _ => e.danmaku_formats.join(","),
        };
        CoreError::new(ErrorCode::ArgInvalid, i.reason)
            .with("field", i.key)
            .with("value", value)
    })?;
    Ok(e)
}

#[cfg(test)]
mod tests {
    #[test]
    fn extras_override_and_cover_format() {
        let cfg = bili23_store::Config::default();
        // 不覆盖：沿用配置
        assert_eq!(super::apply_extras(&cfg, None).unwrap(), cfg.extras);
        let o = bili23_domain::ExtrasOverride {
            danmaku_formats: Some(vec!["ass".into()]),
            cover: Some(true),
            cover_format: Some("webp".into()),
            subtitles: Some(true),
            ..Default::default()
        };
        let e = super::apply_extras(&cfg, Some(&o)).unwrap();
        assert_eq!(e.danmaku_formats, ["ass"]);
        assert!(e.cover && e.subtitles);
        assert_eq!(e.subtitle_format, cfg.extras.subtitle_format);
        assert_eq!(super::fetched_cover_ext(&e), "webp");
        // 只嵌入：按 jpg 取
        let embed_only = bili23_store::config::Extras {
            embed_cover: true,
            cover_format: "avif".into(),
            ..Default::default()
        };
        assert_eq!(super::fetched_cover_ext(&embed_only), "jpg");
        // 不允许的格式按配置规则报错
        let bad = bili23_domain::ExtrasOverride {
            cover_format: Some("bmp".into()),
            ..Default::default()
        };
        assert_eq!(
            super::apply_extras(&cfg, Some(&bad)).unwrap_err().code,
            bili23_domain::ErrorCode::ArgInvalid
        );
    }

    #[test]
    fn reserved_suffix_follows_qualifiers() {
        let mut q = bili23_store::config::Qualifiers::for_locale("zh-CN");
        let s = super::reserved_suffix(&q);
        assert!(s.starts_with(" (99)."), "{s}");
        q.danmaku = "一个很长很长的弹幕限定词".into();
        let long = super::reserved_suffix(&q);
        assert!(long.contains("一个很长很长的弹幕限定词"), "{long}");
        assert!(long.encode_utf16().count() > s.encode_utf16().count());
    }
}
