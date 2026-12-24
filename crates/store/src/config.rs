//! 配置 schema v1（ADR-003 §4：TOML；ADR-002 §5：带 schema 版本、只向前迁移、迁移前备份；P1 执行清单 Q8）。
//!
//! - 配置文件**只存用户改过的值**，内置默认值在代码里，读取时合并（R1 §4 第 11 条）；
//! - 例外：附加文件限定词（W4）在首次运行时按界面语言写入文件，之后固定不变，所以必须显式落盘；
//! - 3.0 发布前 v1 允许破坏性修改且不写迁移；3.0 发布时冻结，此后的破坏性修改都要升版本并提供迁移；
//! - 代理密码、Cookie 等凭据不进配置，存系统凭据库（R1 §4 第 10 条，`bili23-platform::secret`）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use bili23_domain::Lang;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 当前的配置 schema 版本。
pub const SCHEMA_VERSION: u32 = 1;

/// 配置（v1）。分组按 R1 §3.0；P1 只放 P1～P3 已能确定的键，其余按"只增不改、新键带默认值"陆续加入。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Config {
    /// 配置格式版本
    pub schema_version: u32,
    /// 下载
    pub download: Download,
    /// 画质 / 音质 / 编码优先级
    pub stream: Stream,
    /// 后处理
    pub postprocess: Postprocess,
    /// 附加内容（弹幕、字幕、章节、封面、NFO、JSON 元数据）
    pub extras: Extras,
    /// 命名
    pub naming: Naming,
    /// 网络
    pub network: Network,
    /// 解析（P2）
    pub parse: Parse,
    /// 更新检查
    pub update: Update,
    /// 媒体库（P4：查重策略）
    pub library: Library,
    /// 界面（GUI 与 CLI 共用）
    pub ui: Ui,
    /// AI 助手（MCP 服务器，ADR-010）
    pub mcp: Mcp,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            download: Download::default(),
            stream: Stream::default(),
            postprocess: Postprocess::default(),
            extras: Extras::default(),
            naming: Naming::default(),
            network: Network::default(),
            parse: Parse::default(),
            update: Update::default(),
            library: Library::default(),
            ui: Ui::default(),
            mcp: Mcp::default(),
        }
    }
}

/// AI 助手（MCP 服务器，ADR-010）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Mcp {
    /// 界面打开时在本机开放 MCP 的 HTTP 端点（默认关闭）
    pub enabled: bool,
    /// HTTP 端点的端口，1024～65535（默认 23360）。被占用时报错，不自动换
    pub port: u16,
    /// 只提供查看类工具，不能创建或改动下载任务（默认关闭）
    pub read_only: bool,
    /// 允许读取历史记录和稍后再看（默认关闭）
    pub allow_history: bool,
}

impl Default for Mcp {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 23360,
            read_only: false,
            allow_history: false,
        }
    }
}

/// 界面。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Ui {
    /// 界面语言
    pub language: Language,
}

/// 界面语言。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Language {
    /// 跟随系统
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// 简体中文
    #[serde(rename = "zh-CN")]
    ZhCn,
    /// 繁体中文
    #[serde(rename = "zh-TW")]
    ZhTw,
    /// English
    #[serde(rename = "en-US")]
    EnUs,
}

impl Language {
    /// 选定的语言；跟随系统时为 `None`。
    pub fn chosen(self) -> Option<Lang> {
        match self {
            Self::Auto => None,
            Self::ZhCn => Some(Lang::ZhCn),
            Self::ZhTw => Some(Lang::ZhTw),
            Self::EnUs => Some(Lang::EnUs),
        }
    }
}

/// 下载。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Download {
    /// 默认下载目录；不设置时使用系统的"下载"目录（由 app 层解析）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_dir: Option<PathBuf>,
    /// 单个任务的分片并发数（1～10，2.x 默认 4）
    pub connections_per_task: u8,
    /// 同时下载的任务数（1～10；默认值待 P3 吞吐实测后定，暂沿用 2.x 的 1）
    pub max_concurrent_tasks: u8,
    /// 限速（MiB/s）；不设置表示不限速
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_limit_mib_s: Option<f64>,
    /// 任务级自动重试的最大次数（0 表示关闭，2.x 默认 5）
    pub auto_retry_max_attempts: u8,
    /// 下载哪几路流
    pub streams: StreamSelection,
    /// 回退链在同画质的其他编码上重试（#486，R6 §2.5 第 2 条；P3 清单 Q5）
    pub fallback_other_codec: bool,
    /// CDN 镜像主机名：B 站下发的原始地址全部不可用时，把主机依次换成这些镜像再试。不设置时用内置列表
    /// （国内 8 个在前、海外 2 个在后，2.x #569 的 `cdn_server_list`）；设为空列表表示不改写。
    /// 不区分地区：取流接口签发的地址已经按出口地区分配了节点（有意差异 D22）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cdn_mirrors: Option<Vec<String>>,
}

impl Default for Download {
    fn default() -> Self {
        Self {
            default_dir: None,
            connections_per_task: 4,
            max_concurrent_tasks: 1,
            speed_limit_mib_s: None,
            auto_retry_max_attempts: 5,
            streams: StreamSelection::Av,
            fallback_other_codec: true,
            cdn_mirrors: None,
        }
    }
}

pub use bili23_domain::StreamSelection;

/// 画质 / 音质 / 编码优先级，取值是 `bili23-domain::quality` 的稳定代码。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Stream {
    /// 画质优先级（2.x 默认 8K → 360P）
    pub video_quality_priority: Vec<String>,
    /// 音质优先级（2.x 默认 Hi-Res → 64K）
    pub audio_quality_priority: Vec<String>,
    /// 编码优先级（2.x 默认 AVC → HEVC → AV1）
    pub video_codec_priority: Vec<String>,
}

impl Default for Stream {
    fn default() -> Self {
        use bili23_domain::{AudioQuality, VideoCodec, VideoQuality};
        Self {
            video_quality_priority: VideoQuality::ALL
                .iter()
                .map(|q| q.as_str().to_owned())
                .collect(),
            audio_quality_priority: AudioQuality::ALL
                .iter()
                .map(|q| q.as_str().to_owned())
                .collect(),
            video_codec_priority: VideoCodec::ALL
                .iter()
                .map(|c| c.as_str().to_owned())
                .collect(),
        }
    }
}

/// 后处理。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Postprocess {
    /// 合并容器
    pub container: Container,
    /// 是否合并音视频。关闭后视频流与音频流各存一个文件（只对分开提供的流有效）
    pub merge: bool,
    /// 合并后另外保留哪些原始流（`stem.video.m4s` / `stem.audio.m4s`）；不合并时无效
    pub keep_original_streams: KeepOriginal,
    /// 纯音频是否转码为 MP3
    pub m4a_to_mp3: bool,
    /// 同时运行的 FFmpeg 任务数（1～4，#490）
    pub max_concurrent_ffmpeg: u8,
    /// FFmpeg 的来源（ADR-005 §3）：随包 / 系统 PATH / 用户指定目录
    pub ffmpeg_source: FfmpegSource,
    /// `ffmpeg_source = "custom"` 时的目录（ffprobe 在同一目录下查找）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ffmpeg_dir: Option<PathBuf>,
}

/// FFmpeg 的来源（ADR-005 §3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FfmpegSource {
    /// 随包
    Bundled,
    /// 系统 PATH
    System,
    /// 用户指定的目录
    Custom,
}

impl Default for Postprocess {
    fn default() -> Self {
        Self {
            container: Container::Mp4,
            merge: true,
            keep_original_streams: KeepOriginal::None,
            m4a_to_mp3: false,
            max_concurrent_ffmpeg: 1,
            ffmpeg_source: FfmpegSource::Bundled,
            ffmpeg_dir: None,
        }
    }
}

/// 附加内容（P3 清单第 8 项；Q10）。任何一项失败都只降级为"完成（有警告）"，不影响主产物（#488）。
#[allow(clippy::struct_excessive_bools)] // 一组互相独立的开关，与设置页一一对应
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Extras {
    /// 弹幕格式：`xml` / `json` / `ass`，可以多选；空表示不下载
    pub danmaku_formats: Vec<String>,
    /// 输出 MKV 时把弹幕嵌入为一条 ASS 字幕轨（默认不显示，排在字幕轨之后）；与是否另存弹幕文件无关
    pub embed_danmaku: bool,
    /// 弹幕存成 ASS 或嵌入时的样式
    pub danmaku_style: DanmakuStyle,
    /// 字幕
    pub subtitles: bool,
    /// 字幕文件格式：`srt` / `ass` / `lrc` / `txt` / `json`
    pub subtitle_format: String,
    /// 只要这些语言的字幕（接口的语言代码，例如 `zh-CN`、`ai-zh`，不区分大小写）；空表示全部
    pub subtitle_languages: Vec<String>,
    /// 输出 MKV 时把字幕嵌入为字幕轨（另存的字幕文件照常生成）
    pub embed_subtitles: bool,
    /// 字幕存成 ASS 或嵌入时的样式
    pub subtitle_style: SubtitleStyle,
    /// 章节：嵌入主文件（视频有章节时）
    pub chapters: bool,
    /// 封面：另存为图片（`stem.<cover_format>`）
    pub cover: bool,
    /// 另存的封面格式：`jpg` / `png` / `webp` / `avif`（由图片服务器转换，与 2.x 相同；嵌入主文件时总是用 jpg）
    pub cover_format: String,
    /// 封面：嵌入主文件（MKV 为附件，MP4 为 `attached_pic`）
    pub embed_cover: bool,
    /// NFO（Kodi / Jellyfin）
    pub nfo: bool,
    /// JSON 元数据
    pub json_metadata: bool,
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            danmaku_formats: Vec::new(),
            embed_danmaku: false,
            danmaku_style: DanmakuStyle::default(),
            subtitles: false,
            subtitle_format: "srt".into(),
            subtitle_languages: Vec::new(),
            embed_subtitles: false,
            subtitle_style: SubtitleStyle::default(),
            chapters: false,
            cover: false,
            cover_format: "jpg".into(),
            embed_cover: false,
            nfo: false,
            json_metadata: false,
        }
    }
}

impl Extras {
    /// 是否要下载任何附加内容。
    pub fn any(&self) -> bool {
        !self.danmaku_formats.is_empty()
            || self.embed_danmaku
            || self.subtitles
            || self.embed_subtitles
            || self.chapters
            || self.cover
            || self.embed_cover
            || self.nfo
            || self.json_metadata
    }
}

/// 弹幕的 ASS 样式（与 2.x `danmaku_style` 的项目和默认值相同）。
#[allow(clippy::struct_excessive_bools)] // 互相独立的字体开关
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct DanmakuStyle {
    /// 字体名
    pub font: String,
    /// 字号（像素，1～1000）
    pub font_size: u32,
    /// 粗体
    pub bold: bool,
    /// 斜体
    pub italic: bool,
    /// 下划线
    pub underline: bool,
    /// 删除线
    pub strike: bool,
    /// 描边宽度（像素，0～100）
    pub border: f64,
    /// 阴影（像素，0～100）
    pub shadow: f64,
    /// 显示区域占画面高度的百分比（10～100）
    pub display_area: u32,
    /// 不透明度百分比（10～100）
    pub opacity: u32,
    /// 滚动弹幕的显示时长（秒，3～15）
    pub scroll_duration: f64,
    /// 顶部、底部弹幕的显示时长（秒，3～15）
    pub static_duration: f64,
    /// 同一行相邻滚动弹幕的最小间距（像素，0～300）
    pub min_gap: u32,
    /// 画面宽（像素，1～10000）
    pub width: u32,
    /// 画面高（像素，1～10000）
    pub height: u32,
}

impl Default for DanmakuStyle {
    fn default() -> Self {
        Self {
            font: "黑体".into(),
            font_size: 36,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            border: 1.0,
            shadow: 0.0,
            display_area: 60,
            opacity: 80,
            scroll_duration: 10.0,
            static_duration: 5.0,
            min_gap: 100,
            width: 1280,
            height: 720,
        }
    }
}

/// 字幕的 ASS 样式（与 2.x `subtitle_style` 的项目和默认值相同）。
#[allow(clippy::struct_excessive_bools)] // 互相独立的字体开关
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SubtitleStyle {
    /// 字体名
    pub font: String,
    /// 字号（像素，1～1000）
    pub font_size: u32,
    /// 粗体
    pub bold: bool,
    /// 斜体
    pub italic: bool,
    /// 下划线
    pub underline: bool,
    /// 删除线
    pub strike: bool,
    /// 描边宽度（像素，0～100）
    pub border: f64,
    /// 阴影（像素，0～100）
    pub shadow: f64,
    /// 文字颜色（ASS 写法 `&HAABBGGRR`，AA 为 00 时不透明）
    pub primary: String,
    /// 次要颜色（卡拉 OK 效果用）
    pub secondary: String,
    /// 描边颜色
    pub border_color: String,
    /// 阴影颜色
    pub shadow_color: String,
    /// 左边距（像素，0～1000）
    pub margin_left: u32,
    /// 右边距（像素，0～1000）
    pub margin_right: u32,
    /// 垂直边距（像素，0～1000）
    pub margin_vertical: u32,
    /// 对齐方式：数字小键盘上的位置（1～9，2 为底部居中）
    pub alignment: u8,
    /// 画面宽（像素，1～10000）
    pub width: u32,
    /// 画面高（像素，1～10000）
    pub height: u32,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            font: "黑体".into(),
            font_size: 36,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            border: 1.0,
            shadow: 0.0,
            primary: "&H00FFFFFF".into(),
            secondary: "&H000000FF".into(),
            border_color: "&H00000000".into(),
            shadow_color: "&H00000000".into(),
            margin_left: 10,
            margin_right: 10,
            margin_vertical: 20,
            alignment: 2,
            width: 1280,
            height: 720,
        }
    }
}

/// 字体名写进 ASS 的 Style 行：不能为空，也不能有逗号和换行，否则后面的字段会错位。
fn font_ok(font: &str) -> bool {
    !font.trim().is_empty() && !font.contains([',', '\n', '\r'])
}

/// ASS 颜色 `&HAABBGGRR`。
fn ass_color_ok(c: &str) -> bool {
    c.strip_prefix("&H")
        .is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn ensure(cond: bool, key: &'static str, reason: &'static str) -> Result<(), Invalid> {
    if cond {
        Ok(())
    } else {
        Err(Invalid { key, reason })
    }
}

fn outline_ok(v: f64) -> bool {
    (0.0..=100.0).contains(&v)
}

fn screen_ok(v: u32) -> bool {
    (1..=10_000).contains(&v)
}

fn check_danmaku_style(d: &DanmakuStyle) -> Result<(), Invalid> {
    let secs = 3.0..=15.0;
    ensure(
        font_ok(&d.font),
        "extras.danmaku_style.font",
        "invalid font name",
    )?;
    ensure(
        (1..=1000).contains(&d.font_size),
        "extras.danmaku_style.font_size",
        "must be 1 to 1000",
    )?;
    ensure(
        outline_ok(d.border),
        "extras.danmaku_style.border",
        "must be 0 to 100",
    )?;
    ensure(
        outline_ok(d.shadow),
        "extras.danmaku_style.shadow",
        "must be 0 to 100",
    )?;
    ensure(
        (10..=100).contains(&d.display_area),
        "extras.danmaku_style.display_area",
        "must be 10 to 100",
    )?;
    ensure(
        (10..=100).contains(&d.opacity),
        "extras.danmaku_style.opacity",
        "must be 10 to 100",
    )?;
    ensure(
        secs.contains(&d.scroll_duration),
        "extras.danmaku_style.scroll_duration",
        "must be 3 to 15",
    )?;
    ensure(
        secs.contains(&d.static_duration),
        "extras.danmaku_style.static_duration",
        "must be 3 to 15",
    )?;
    ensure(
        d.min_gap <= 300,
        "extras.danmaku_style.min_gap",
        "must be 0 to 300",
    )?;
    ensure(
        screen_ok(d.width),
        "extras.danmaku_style.width",
        "must be 1 to 10000",
    )?;
    ensure(
        screen_ok(d.height),
        "extras.danmaku_style.height",
        "must be 1 to 10000",
    )
}

fn check_subtitle_style(s: &SubtitleStyle) -> Result<(), Invalid> {
    let color = "must be an ASS color like &H00FFFFFF";
    ensure(
        font_ok(&s.font),
        "extras.subtitle_style.font",
        "invalid font name",
    )?;
    ensure(
        (1..=1000).contains(&s.font_size),
        "extras.subtitle_style.font_size",
        "must be 1 to 1000",
    )?;
    ensure(
        outline_ok(s.border),
        "extras.subtitle_style.border",
        "must be 0 to 100",
    )?;
    ensure(
        outline_ok(s.shadow),
        "extras.subtitle_style.shadow",
        "must be 0 to 100",
    )?;
    ensure(
        ass_color_ok(&s.primary),
        "extras.subtitle_style.primary",
        color,
    )?;
    ensure(
        ass_color_ok(&s.secondary),
        "extras.subtitle_style.secondary",
        color,
    )?;
    ensure(
        ass_color_ok(&s.border_color),
        "extras.subtitle_style.border_color",
        color,
    )?;
    ensure(
        ass_color_ok(&s.shadow_color),
        "extras.subtitle_style.shadow_color",
        color,
    )?;
    ensure(
        s.margin_left <= 1000,
        "extras.subtitle_style.margin_left",
        "must be 0 to 1000",
    )?;
    ensure(
        s.margin_right <= 1000,
        "extras.subtitle_style.margin_right",
        "must be 0 to 1000",
    )?;
    ensure(
        s.margin_vertical <= 1000,
        "extras.subtitle_style.margin_vertical",
        "must be 0 to 1000",
    )?;
    ensure(
        (1..=9).contains(&s.alignment),
        "extras.subtitle_style.alignment",
        "must be 1 to 9",
    )?;
    ensure(
        screen_ok(s.width),
        "extras.subtitle_style.width",
        "must be 1 to 10000",
    )?;
    ensure(
        screen_ok(s.height),
        "extras.subtitle_style.height",
        "must be 1 to 10000",
    )
}

/// 合并容器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    /// MP4
    Mp4,
    /// MKV
    Mkv,
}

/// 合并后保留的原始流。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeepOriginal {
    /// 不保留
    None,
    /// 保留视频流
    Video,
    /// 保留音频流
    Audio,
    /// 都保留
    Both,
}

/// 命名（草案 02；W3～W5）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Naming {
    /// 时间变量的默认时区：`local`（W3，系统本地时区）、`UTC`、`UTC+8` 等
    pub timezone: String,
    /// "兼容 260 路径"（W5：默认开启）
    pub compat_260: bool,
    /// 附加文件限定词（W4：首次运行时按界面语言写入）
    pub qualifiers: Qualifiers,
    /// 命名上下文 → 规则 ID；不设置时使用内置默认规则（`builtin.<上下文>`）
    pub bindings: BTreeMap<String, String>,
}

impl Default for Naming {
    fn default() -> Self {
        Self {
            timezone: "local".into(),
            compat_260: true,
            qualifiers: Qualifiers::for_locale(""),
            bindings: BTreeMap::new(),
        }
    }
}

/// 附加文件限定词（W4）。与 `bili23-naming::group::Qualifiers` 的取值一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Qualifiers {
    /// 弹幕；留空即为 `stem.ass`（#505）
    pub danmaku: String,
    /// 字幕的额外限定词；默认不加
    pub subtitle: String,
    /// JSON 元数据
    pub metadata: String,
}

impl Default for Qualifiers {
    fn default() -> Self {
        Self::for_locale("")
    }
}

impl Qualifiers {
    /// 按界面语言生成默认值：中文界面 `弹幕` / `info`，其他语言 `danmaku` / `info`。
    pub fn for_locale(locale: &str) -> Self {
        let zh = locale
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("zh"));
        Self {
            danmaku: if zh { "弹幕" } else { "danmaku" }.into(),
            subtitle: String::new(),
            metadata: "info".into(),
        }
    }
}

/// 2.22 的默认 UA（2.x `util/common/config.py:455`，P2 清单 Q14）。发版前更新，写进发布清单。
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36 Edg/147.0.0.0";

/// 网络。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Network {
    /// 代理（ADR-003 §2：只支持 HTTP 代理；密码存凭据库）
    pub proxy: Proxy,
    /// User-Agent（`buvid_fp` 由它计算，修改后风控参数会重新生成）
    pub user_agent: String,
    /// API 客户端是否允许 HTTP/2（默认关闭，P2 清单 Q4）
    pub http2: bool,
    /// API 请求的全局并发上限（1～16，默认 4，P2 清单 Q6）
    pub api_max_concurrency: u8,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            proxy: Proxy::default(),
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            http2: false,
            api_max_concurrency: 4,
        }
    }
}

/// 解析（P2：草案 01 §4.2、§9；W6、W7）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Parse {
    /// 连续加载时页与页之间的间隔（毫秒，默认 2000，沿用 2.x 的 `auto_parse_interval`）
    pub page_interval_ms: u64,
    /// 批量解析时链接之间的间隔（毫秒，默认 500，沿用 2.x `parser/dynamic.py`）
    pub batch_interval_ms: u64,
    /// 目标在后续页时自动连续加载的页数上限（默认 20，W7-3）
    pub auto_locate_max_pages: u8,
    /// 解析完成后默认勾选哪些条目（草案 01 §6，2.x 的 `auto_select_mode`）
    pub default_selection: DefaultSelection,
    /// 重启后恢复解析会话（默认关闭，W6）：只恢复查询、已加载页码与标签顺序
    pub restore_sessions: bool,
    /// 后台空闲时自动展开未展开的条目（默认关闭，W7-6）；只有图形界面会做
    pub background_resolve: bool,
    /// 多久没有访问的会话转为休眠（分钟，默认 30，W6；按内存预算触发留到 P5）
    pub dormant_after_minutes: u32,
}

/// 解析完成后的默认勾选。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DefaultSelection {
    /// 链接指向的条目；链接没有指向某一项时（列表、合集）全部勾选
    Target,
    /// 全部条目，番剧只勾选正片
    Main,
    /// 全部条目
    All,
    /// 不勾选
    None,
}

impl Default for Parse {
    fn default() -> Self {
        Self {
            page_interval_ms: 2000,
            batch_interval_ms: 500,
            auto_locate_max_pages: 20,
            default_selection: DefaultSelection::Target,
            restore_sessions: false,
            background_resolve: false,
            dormant_after_minutes: 30,
        }
    }
}

/// 代理。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Proxy {
    /// 模式
    pub mode: ProxyMode,
    /// 手动模式下的代理地址，形如 `http://host:port`（不含密码）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// 手动模式下的用户名（密码在凭据库）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

impl Default for Proxy {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            url: None,
            username: None,
        }
    }
}

/// 代理模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    /// 不使用代理
    Disabled,
    /// 跟随系统
    System,
    /// 手动 HTTP 代理
    Manual,
}

/// 更新检查（ADR-005：只检查，不自动更新）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Update {
    /// 是否包含预发布版本
    pub include_prerelease: bool,
    /// 用户选择跳过的版本
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
}

/// 媒体库（草案 03 §11）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Library {
    /// 下载前查重的策略（草案 03 §6.2；取值为 `DedupAction` 的代码，各情形允许的取值见 `DedupCase::allowed_actions`）
    pub dedup: bili23_domain::DedupPolicy,
    /// 监听本地磁盘上的媒体库文件夹，文件改名、移走、删除后及时更新状态。只在图形界面运行时有效
    pub watch: bool,
    /// 空闲时在后台轮流检查全部文件。只在图形界面运行时有效
    pub background_check: bool,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            dedup: bili23_domain::DedupPolicy::default(),
            watch: true,
            background_check: false,
        }
    }
}

/// 配置的取值错误（键路径与原因）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    /// 键路径，例如 `download.connections_per_task`
    pub key: &'static str,
    /// 原因（英文，只用于诊断）
    pub reason: &'static str,
}

impl Config {
    /// 校验取值范围。
    ///
    /// # Errors
    ///
    /// 取值超出范围或格式不对时返回 [`Invalid`]，带键路径。
    #[allow(clippy::too_many_lines)] // 逐个键校验，按配置的顺序排列
    pub fn validate(&self) -> Result<(), Invalid> {
        let range = |key, v: u8, lo: u8, hi: u8| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(Invalid {
                    key,
                    reason: "out of range",
                })
            }
        };
        range(
            "download.connections_per_task",
            self.download.connections_per_task,
            1,
            10,
        )?;
        range(
            "download.max_concurrent_tasks",
            self.download.max_concurrent_tasks,
            1,
            10,
        )?;
        range(
            "download.auto_retry_max_attempts",
            self.download.auto_retry_max_attempts,
            0,
            20,
        )?;
        range(
            "postprocess.max_concurrent_ffmpeg",
            self.postprocess.max_concurrent_ffmpeg,
            1,
            4,
        )?;
        range(
            "network.api_max_concurrency",
            self.network.api_max_concurrency,
            1,
            16,
        )?;
        if self.mcp.port < 1024 {
            return Err(Invalid {
                key: "mcp.port",
                reason: "out of range",
            });
        }
        if self.network.user_agent.trim().is_empty() || !self.network.user_agent.is_ascii() {
            // buvid_fp 只能由 ASCII 的 UA 计算（2.x 同样限制）
            return Err(Invalid {
                key: "network.user_agent",
                reason: "must be non-empty ascii",
            });
        }
        if self
            .extras
            .danmaku_formats
            .iter()
            .any(|f| !matches!(f.as_str(), "xml" | "json" | "ass"))
        {
            return Err(Invalid {
                key: "extras.danmaku_formats",
                reason: "must be xml, json or ass",
            });
        }
        if !matches!(
            self.extras.cover_format.as_str(),
            "jpg" | "png" | "webp" | "avif"
        ) {
            return Err(Invalid {
                key: "extras.cover_format",
                reason: "must be jpg, png, webp or avif",
            });
        }
        if !matches!(
            self.extras.subtitle_format.as_str(),
            "srt" | "ass" | "lrc" | "txt" | "json"
        ) {
            return Err(Invalid {
                key: "extras.subtitle_format",
                reason: "must be srt, ass, lrc, txt or json",
            });
        }
        if self
            .extras
            .subtitle_languages
            .iter()
            .any(|l| l.trim().is_empty())
        {
            return Err(Invalid {
                key: "extras.subtitle_languages",
                reason: "language code must not be empty",
            });
        }
        check_danmaku_style(&self.extras.danmaku_style)?;
        check_subtitle_style(&self.extras.subtitle_style)?;
        if self.postprocess.ffmpeg_source == FfmpegSource::Custom
            && self.postprocess.ffmpeg_dir.is_none()
        {
            return Err(Invalid {
                key: "postprocess.ffmpeg_dir",
                reason: "required when ffmpeg_source is custom",
            });
        }
        if self
            .download
            .speed_limit_mib_s
            .is_some_and(|v| !(v.is_finite() && v > 0.0))
        {
            return Err(Invalid {
                key: "download.speed_limit_mib_s",
                reason: "must be a positive number",
            });
        }
        if !timezone_ok(&self.naming.timezone) {
            return Err(Invalid {
                key: "naming.timezone",
                reason: "expected local, UTC or UTC±H[H][MM]",
            });
        }
        if self.network.proxy.mode == ProxyMode::Manual
            && !self
                .network
                .proxy
                .url
                .as_deref()
                .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"))
        {
            return Err(Invalid {
                key: "network.proxy.url",
                reason: "manual proxy needs an http(s):// url",
            });
        }
        if let Err((key, _)) = self.library.dedup.validate() {
            return Err(Invalid {
                key: match key {
                    "same_variant" => "library.dedup.same_variant",
                    "other_variant" => "library.dedup.other_variant",
                    "missing" => "library.dedup.missing",
                    _ => "library.dedup.unreachable",
                },
                reason: "action not allowed for this case",
            });
        }
        if self.network.proxy.url.as_deref().is_some_and(|u| {
            u.split_once("://")
                .map_or(u, |(_, rest)| rest)
                .split('/')
                .next()
                .is_some_and(|authority| authority.contains('@'))
        }) {
            // 用户名放 `network.proxy.username`，密码在凭据库（R1 §4 第 10 条）
            return Err(Invalid {
                key: "network.proxy.url",
                reason: "credentials must not be embedded in the url",
            });
        }
        check_codes(&self.stream)
    }
}

/// `naming.timezone` 的取值：`local`、`UTC`、`UTC±H`、`UTC±HH`、`UTC±HHMM`。
fn timezone_ok(tz: &str) -> bool {
    tz == "local"
        || tz.strip_prefix("UTC").is_some_and(|rest| {
            rest.is_empty()
                || ((rest.starts_with('+') || rest.starts_with('-'))
                    && matches!(rest.len(), 2 | 3 | 5)
                    && rest[1..].bytes().all(|b| b.is_ascii_digit()))
        })
}

/// 优先级列表中的代码必须是 `bili23-domain::quality` 中的稳定代码。
fn check_codes(stream: &Stream) -> Result<(), Invalid> {
    use bili23_domain::{AudioQuality, VideoCodec, VideoQuality};
    let unknown = |key| {
        Err(Invalid {
            key,
            reason: "unknown code",
        })
    };
    if !stream
        .video_quality_priority
        .iter()
        .all(|c| VideoQuality::from_code(c).is_some())
    {
        return unknown("stream.video_quality_priority");
    }
    if !stream
        .audio_quality_priority
        .iter()
        .all(|c| AudioQuality::from_code(c).is_some())
    {
        return unknown("stream.audio_quality_priority");
    }
    if !stream
        .video_codec_priority
        .iter()
        .all(|c| VideoCodec::from_code(c).is_some())
    {
        return unknown("stream.video_codec_priority");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let c = Config::default();
        assert_eq!(c.schema_version, SCHEMA_VERSION);
        c.validate().unwrap();
        assert_eq!(c.stream.video_quality_priority[0], "8K");
        assert_eq!(c.stream.video_codec_priority, ["AVC", "HEVC", "AV1"]);
        assert!(c.naming.compat_260, "W5");
        assert_eq!(c.naming.timezone, "local", "W3");
    }

    #[test]
    fn qualifier_defaults() {
        assert_eq!(Qualifiers::for_locale("zh-CN").danmaku, "弹幕");
        assert_eq!(Qualifiers::for_locale("ZH_tw").danmaku, "弹幕");
        assert_eq!(Qualifiers::for_locale("en-US").danmaku, "danmaku");
        assert_eq!(Qualifiers::default().metadata, "info");
        assert!(Qualifiers::for_locale("zh").subtitle.is_empty());
    }

    #[test]
    fn validation() {
        let bad = |f: &dyn Fn(&mut Config)| {
            let mut c = Config::default();
            f(&mut c);
            c.validate().unwrap_err().key
        };
        assert_eq!(
            bad(&|c| c.download.connections_per_task = 0),
            "download.connections_per_task"
        );
        assert_eq!(
            bad(&|c| c.download.max_concurrent_tasks = 11),
            "download.max_concurrent_tasks"
        );
        assert_eq!(
            bad(&|c| c.download.auto_retry_max_attempts = 21),
            "download.auto_retry_max_attempts"
        );
        assert_eq!(
            bad(&|c| c.postprocess.max_concurrent_ffmpeg = 5),
            "postprocess.max_concurrent_ffmpeg"
        );
        assert_eq!(
            bad(&|c| c.download.speed_limit_mib_s = Some(0.0)),
            "download.speed_limit_mib_s"
        );
        assert_eq!(
            bad(&|c| c.naming.timezone = "Mars".into()),
            "naming.timezone"
        );
        assert_eq!(
            bad(&|c| c.naming.timezone = "UTC+".into()),
            "naming.timezone"
        );
        assert_eq!(
            bad(&|c| c.network.proxy.mode = ProxyMode::Manual),
            "network.proxy.url"
        );
        assert_eq!(
            bad(&|c| c.stream.video_quality_priority.push("9K".into())),
            "stream.video_quality_priority"
        );
        assert_eq!(
            bad(&|c| c.stream.audio_quality_priority.push("x".into())),
            "stream.audio_quality_priority"
        );
        assert_eq!(
            bad(&|c| c.stream.video_codec_priority.push("VP9".into())),
            "stream.video_codec_priority"
        );
        let mut c = Config::default();
        c.naming.timezone = "UTC+0530".into();
        c.network.proxy = Proxy {
            mode: ProxyMode::Manual,
            url: Some("http://127.0.0.1:7890".into()),
            username: None,
        };
        c.download.speed_limit_mib_s = Some(1.5);
        c.validate().unwrap();
        for tz in ["UTC", "UTC+8", "UTC-05"] {
            c.naming.timezone = tz.into();
            c.validate().unwrap();
        }
    }
}
