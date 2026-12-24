//! `download`：解析 → 选择 → 加载剩余页、展开 → 建任务 → 在前台运行到结束（P4 清单第 6 项；W21-c）。
//!
//! 编排与 `bili23 dev download` 相同（P3 报告 §7），去掉测试身份与临时数据目录。查重：`--on-exists` 覆盖配置
//! `library.dedup` 中会询问的情形（`DedupPolicy::on_exists`）；非交互时"询问"按跳过处理（草案 03 §6.1）。

use bili23_app::{App, Filter};
use bili23_domain::{
    AudioQuality, CoreError, CreateOptions, DedupAction, DedupPolicy, ErrorCode, ExtrasOverride,
    NodeId, SessionId, StreamPreference, StreamSelection, TaskId, VideoCodec, VideoQuality,
};
use serde::Serialize;

use crate::cli::{DownloadArgs, OnExists, StreamsArg};
use crate::ctx::Ctx;
use crate::wait::{self, BatchReport};
use crate::{exit, t};

/// `download --dry-run` 的一项（CLI 契约）。
#[derive(Debug, Serialize)]
pub struct PlannedItem {
    /// 节点
    pub node_id: NodeId,
    /// 来源内的序号（与 `--select` 的序号一致）
    pub order: u64,
    /// 标题
    pub title: String,
    /// 来源键
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
}

/// `download` 的结果（CLI 契约）。
#[derive(Debug, Serialize)]
pub struct DownloadReport {
    /// 同一批中来源键重复、没有建任务的节点（W21-c）
    pub duplicates: Vec<NodeId>,
    /// 复用的已有任务（同一来源键已有没有结束的任务，且选项与这次相同）
    pub reused: Vec<TaskId>,
    /// 被替换的已有任务（同一来源键已有没有结束的任务，但选项不同：旧任务已删除，按这次的选项新建）
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaced: Vec<TaskId>,
    /// 各任务的结果
    #[serde(flatten)]
    pub batch: BatchReport,
}

fn bad(field: &str, value: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, format!("invalid {field}"))
        .with("field", field.to_owned())
        .with("value", value.to_owned())
}

/// 画质：稳定代码（不区分大小写，例如 `1080p`、`4k`、`1080p60`）或 `qn` 数字。
pub(crate) fn parse_quality(s: &str) -> Result<u32, CoreError> {
    if let Ok(n) = s.parse::<u32>() {
        return Ok(n);
    }
    VideoQuality::ALL
        .iter()
        .find(|q| q.as_str().eq_ignore_ascii_case(s))
        .map(|q| q.qn())
        .ok_or_else(|| bad("quality", s))
}

/// 编码：`avc` / `hevc` / `av1` 或 `codecid` 数字。
pub(crate) fn parse_codec(s: &str) -> Result<u32, CoreError> {
    if let Ok(n) = s.parse::<u32>() {
        return Ok(n);
    }
    VideoCodec::ALL
        .iter()
        .find(|c| c.as_str().eq_ignore_ascii_case(s))
        .map(|c| c.codecid())
        .ok_or_else(|| bad("codec", s))
}

/// 音质：稳定代码（例如 `192k`、`hi_res`、`dolby_atmos`）或 `id` 数字。
pub(crate) fn parse_audio(s: &str) -> Result<u32, CoreError> {
    if let Ok(n) = s.parse::<u32>() {
        return Ok(n);
    }
    AudioQuality::ALL
        .iter()
        .find(|q| q.as_str().eq_ignore_ascii_case(s))
        .map(|q| q.id())
        .ok_or_else(|| bad("audio", s))
}

fn no_output_dir() -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, "no output directory").with("field", "output_dir")
}

/// 附加内容参数：只覆盖给出的项，格式在这里先校验（联网之前报错）。`--danmaku` / `--subtitles` / `--cover`
/// 不写格式时按配置的格式；`--danmaku` 不写格式且配置中没有弹幕格式时用 ass（2.x 的默认值）。
pub(crate) fn extras_override(
    a: &DownloadArgs,
    config_danmaku: &[String],
) -> Result<Option<ExtrasOverride>, CoreError> {
    let danmaku = match a.danmaku.as_deref() {
        Some("") if config_danmaku.is_empty() => Some(vec!["ass".to_owned()]),
        Some("") => Some(config_danmaku.to_vec()),
        Some(s) => {
            let f: Vec<String> = s
                .split(',')
                .map(|x| x.trim().to_ascii_lowercase())
                .filter(|x| !x.is_empty())
                .collect();
            if f.is_empty()
                || f.iter()
                    .any(|x| !matches!(x.as_str(), "xml" | "json" | "ass"))
            {
                return Err(bad("danmaku", s));
            }
            Some(f)
        }
        None => None,
    };
    // 不写格式（""）时只打开，格式沿用配置
    let format =
        |field: &str, v: Option<&str>, allowed: &[&str]| -> Result<Option<String>, CoreError> {
            match v {
                None | Some("") => Ok(None),
                Some(s) => {
                    let f = s.trim().to_ascii_lowercase();
                    if allowed.contains(&f.as_str()) {
                        Ok(Some(f))
                    } else {
                        Err(bad(field, s))
                    }
                }
            }
        };
    let subtitle_format = format(
        "subtitles",
        a.subtitles.as_deref(),
        &["srt", "ass", "lrc", "txt", "json"],
    )?;
    let cover_format = format("cover", a.cover.as_deref(), &["jpg", "png", "webp", "avif"])?;
    let on = |b: bool| b.then_some(true);
    let o = ExtrasOverride {
        danmaku_formats: danmaku,
        subtitles: on(a.subtitles.is_some() || !a.subtitle_langs.is_empty()),
        subtitle_format,
        subtitle_languages: (!a.subtitle_langs.is_empty()).then(|| a.subtitle_langs.clone()),
        cover: on(a.cover.is_some()),
        cover_format,
        nfo: on(a.nfo),
        json_metadata: on(a.metadata),
        chapters: on(a.chapters),
    };
    Ok((o != ExtrasOverride::default()).then_some(o))
}

/// `--on-exists`：套用到配置的查重策略上（草案 03 §6.2；P4 清单 Q5 ③）。
pub(crate) fn on_exists_policy(base: DedupPolicy, o: OnExists) -> DedupPolicy {
    let action = match o {
        OnExists::Skip => DedupAction::Skip,
        OnExists::KeepBoth => DedupAction::DownloadAnyway,
        OnExists::Replace => DedupAction::Overwrite,
    };
    base.on_exists(action).unwrap_or(base)
}

/// 看起来像链接或编号（而不是附加内容的格式）：`--danmaku <链接>` 时 clap 会把链接当成格式（可选值的参数）。
/// 格式只有字母，链接总带 `/` 或 `.`（不写域名字面量：端点只能定义在接口目录中，`check-endpoints`）。
fn looks_like_link(v: &str) -> bool {
    let l = v.trim().to_ascii_lowercase();
    let id = |p: &str| {
        l.strip_prefix(p)
            .is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_digit()))
    };
    l.contains('/')
        || l.contains('.')
        || l.starts_with("bv1")
        || ["av", "ep", "ss", "md"].iter().any(|p| id(p))
}

/// `--danmaku` / `--subtitles` / `--cover` 后面跟的是链接时，把它挪回链接列表，格式按配置（B16）。
pub(crate) fn relocate_links(a: &mut DownloadArgs) {
    for v in [&mut a.danmaku, &mut a.subtitles, &mut a.cover] {
        if let Some(x) = v.as_deref().filter(|x| looks_like_link(x)) {
            a.urls.push(x.to_owned());
            *v = Some(String::new());
        }
    }
}

/// `--dry-run`：列出将要下载的条目（序号是来源内的序号，与 `--select` 一致），不建任务。
async fn dry_run(ctx: &Ctx, app: &App, s: SessionId, nodes: &[NodeId]) -> Result<u8, CoreError> {
    let mut items = Vec::new();
    for n in nodes {
        let (v, _) = app.node_detail(s, *n).await?;
        let it = v.item.as_ref();
        items.push(PlannedItem {
            node_id: *n,
            order: it.map_or(0, |it| it.item.order),
            title: v.title.clone(),
            source_key: it
                .and_then(|it| it.source_key.as_ref())
                .map(ToString::to_string),
        });
    }
    ctx.result(&items, |c| {
        for it in &items {
            c.out(&format!(
                "{:>4}. {}  {}",
                it.order,
                it.title,
                it.source_key.as_deref().unwrap_or("")
            ));
        }
        c.note(&t!(
            c.lang,
            "共 {0} 个条目（--dry-run，未建任务）",
            items.len()
        ));
    });
    Ok(exit::OK)
}

/// 默认的 `auto` 选择：链接指向某个条目时只要它（稿件链接即使属于合集），否则全部。
async fn select(
    app: &App,
    s: SessionId,
    expr: &str,
    max_pages: u32,
) -> Result<Vec<NodeId>, CoreError> {
    if expr == "auto" {
        let t = app.prepare_selection(s, "target", max_pages).await?;
        if !t.node_ids.is_empty() {
            return Ok(t.node_ids);
        }
        return Ok(app.prepare_selection(s, "all", max_pages).await?.node_ids);
    }
    Ok(app.prepare_selection(s, expr, max_pages).await?.node_ids)
}

/// 2.x #544：未登录（或登录已失效）时只能取到未登录可看的画质，用户往往下完才发现。CLI 不阻塞，只在要下载音视频流、
/// 人类可读模式下提示一行（多一次 nav 请求；查不到登录状态时不提示）。GUI 的确认对话框见推迟事项 P5-30。
async fn hint_if_anonymous(ctx: &Ctx, app: &App, streams: Option<StreamSelection>) {
    if ctx.g.machine() || ctx.g.quiet {
        return;
    }
    let streams = match streams {
        Some(s) => s,
        None => app
            .config_get(Some("download.streams"))
            .await
            .ok()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or(StreamSelection::Av),
    };
    if streams == StreamSelection::None {
        return;
    }
    if app.login_status().await.is_ok_and(|s| !s.logged_in) {
        ctx.note(t!(
            ctx.lang,
            "提示：未登录（或登录已失效），只能下载未登录可看的画质（通常最高 480P）；用 `bili23 login qr` 登录后再下载可以拿到更高画质"
        ));
    }
}

/// 建任务之后的提示：新建、替换、续传各几个（B7：新建 0 个时不说"保存到"）。
fn announce(ctx: &Ctx, created: &bili23_domain::CreateReport, output_dir: &std::path::Path) {
    if !created.duplicates.is_empty() {
        ctx.note(&t!(
            ctx.lang,
            "{0} 个条目重复，只下载一次",
            created.duplicates.len()
        ));
    }
    // 先说删掉了什么，再说新建了什么（复测反馈：反过来读不顺）
    if !created.replaced.is_empty() {
        ctx.note(&t!(
            ctx.lang,
            "{0} 个条目原有没有结束的任务，但这次的选项（输出目录、画质、编码、附加内容等）不同：已删除旧任务",
            created.replaced.len()
        ));
    }
    let fresh = created.tasks.len() - created.reused.len();
    if fresh > 0 {
        ctx.note(&t!(
            ctx.lang,
            "新建 {0} 个任务，保存到 {1}",
            fresh,
            output_dir.display()
        ));
    }
    if !created.reused.is_empty() {
        ctx.note(&t!(
            ctx.lang,
            "接着运行 {0} 个没有结束的任务（选项与这次相同，从断点继续）",
            created.reused.len()
        ));
    }
}

pub async fn run(ctx: &mut Ctx, mut a: DownloadArgs) -> Result<u8, CoreError> {
    relocate_links(&mut a);
    if a.urls.is_empty() {
        return Err(
            CoreError::new(ErrorCode::ArgInvalid, "missing url").with("reason", "missing_url")
        );
    }
    ctx.set_jobs(a.jobs);
    let app = ctx.app()?;
    // 参数先校验，再联网
    let video_quality = a.quality.as_deref().map(parse_quality).transpose()?;
    let video_codec = a.codec.as_deref().map(parse_codec).transpose()?;
    let audio_quality = a.audio.as_deref().map(parse_audio).transpose()?;
    let config_danmaku: Vec<String> = if a.danmaku.as_deref() == Some("") {
        serde_json::from_value(app.config_get(Some("extras.danmaku_formats")).await?)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let extras = extras_override(&a, &config_danmaku)?;
    // 输出目录在联网之前定下：参数、配置 `download.default_dir`、系统的"下载"目录
    let output_dir = a
        .dir
        .clone()
        .or_else(|| app.default_output_dir())
        .ok_or_else(no_output_dir)?;
    let dedup = match a.on_exists {
        Some(o) => {
            let base: DedupPolicy =
                serde_json::from_value(app.config_get(Some("library.dedup")).await?)
                    .unwrap_or_default();
            Some(on_exists_policy(base, o))
        }
        None => None,
    };
    let urls = ctx.urls(&a.urls);
    let s = super::parse::open_and_parse(ctx, &app, urls, None).await?;
    let mut nodes = select(&app, s, &a.select, a.max_pages).await?;
    if let Some(n) = a.limit {
        nodes.truncate(n);
    }
    if nodes.is_empty() {
        return Err(
            CoreError::new(ErrorCode::ArgBadSelection, "nothing selected")
                .with("select", a.select.clone()),
        );
    }
    if a.dry_run {
        return dry_run(ctx, &app, s, &nodes).await;
    }
    let preference = (video_quality.is_some() || video_codec.is_some() || audio_quality.is_some())
        .then(|| StreamPreference {
            video_quality,
            video_codec,
            audio_quality,
            ..app.stream_preference()
        });
    let streams = a.streams.map(|s| match s {
        StreamsArg::Av => StreamSelection::Av,
        StreamsArg::VideoOnly => StreamSelection::VideoOnly,
        StreamsArg::AudioOnly => StreamSelection::AudioOnly,
        StreamsArg::None => StreamSelection::None,
    });
    let opts = CreateOptions {
        output_dir: Some(output_dir.clone()),
        extras,
        preference,
        streams,
        dedup,
        merge: a.no_merge.then_some(false),
        non_interactive: !ctx.interactive(),
        ..CreateOptions::default()
    };
    hint_if_anonymous(ctx, &app, streams).await;
    // 先订阅再建任务，事件不会漏
    let mut sub = app.subscribe(Filter::default(), None);
    let created = app.task_create(s, nodes, opts).await?;
    announce(ctx, &created, &output_dir);
    let batch = wait::follow(ctx, &app, &mut sub, Some(created.tasks)).await?;
    let code = exit::for_batch(batch.outcome(), a.on_exists.is_some());
    let report = DownloadReport {
        duplicates: created.duplicates,
        reused: created.reused,
        replaced: created.replaced,
        batch,
    };
    ctx.result(&report, |c| wait::print_report(c, &report.batch));
    if code == exit::EXISTS {
        ctx.note(t!(
            ctx.lang,
            "提示：查重按条目、不分输出目录。另存一份：--on-exists keep_both；用新的替换旧的：--on-exists replace"
        ));
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args() {
        assert_eq!(parse_quality("1080p").unwrap(), 80);
        assert_eq!(parse_quality("4K").unwrap(), 120);
        assert_eq!(parse_quality("116").unwrap(), 116);
        assert!(parse_quality("1081p").is_err());
        assert_eq!(parse_codec("hevc").unwrap(), 12);
        assert!(parse_codec("vp9").is_err());
        assert_eq!(parse_audio("192k").unwrap(), 30280);
        let p = on_exists_policy(DedupPolicy::default(), OnExists::Replace);
        assert_eq!(p.other_variant, DedupAction::Replace);
        assert_eq!(p.same_variant, DedupAction::Overwrite);
        let p = on_exists_policy(DedupPolicy::default(), OnExists::KeepBoth);
        assert_eq!(p.other_variant, DedupAction::NewVariant);
        assert_eq!(p.same_variant, DedupAction::DownloadAnyway);
    }

    #[test]
    fn link_after_optional_value_flag_and_on_exists_aliases() {
        use clap::Parser;
        let parse = |argv: &[&str]| match crate::cli::Cli::parse_from(argv).cmd {
            Some(crate::cli::Cmd::Download(a)) => a,
            _ => unreachable!(),
        };
        let url = "https://www.bilibili.com/video/BV1GJ411x7h7";
        let mut d = parse(&["bili23", "download", "--danmaku", url]);
        relocate_links(&mut d);
        assert_eq!(d.urls, [url]);
        assert_eq!(d.danmaku.as_deref(), Some(""));
        let mut d = parse(&[
            "bili23",
            "download",
            "--cover",
            "BV1GJ411x7h7",
            "--subtitles",
            "srt",
        ]);
        relocate_links(&mut d);
        assert_eq!(d.urls, ["BV1GJ411x7h7"]);
        assert_eq!(
            (d.cover.as_deref(), d.subtitles.as_deref()),
            (Some(""), Some("srt"))
        );
        let mut d = parse(&["bili23", "download", "ep289986", "--danmaku", "ass,xml"]);
        relocate_links(&mut d);
        assert_eq!(d.urls, ["ep289986"]);
        assert_eq!(d.danmaku.as_deref(), Some("ass,xml"));
        for (v, want) in [
            ("skip", OnExists::Skip),
            ("keep_both", OnExists::KeepBoth),
            ("download_anyway", OnExists::KeepBoth),
            ("new_variant", OnExists::KeepBoth),
            ("replace", OnExists::Replace),
            ("overwrite", OnExists::Replace),
        ] {
            let d = parse(&["bili23", "download", url, "--on-exists", v]);
            assert_eq!(d.on_exists, Some(want), "{v}");
        }
        assert!(
            crate::cli::Cli::try_parse_from(["bili23", "download", url, "--on-exists", "ask"])
                .is_err()
        );
    }

    #[test]
    fn extras_flags() {
        use clap::Parser;
        let parse = |extra: &[&str]| {
            let mut argv = vec!["bili23", "download", "https://b23.tv/x"];
            argv.extend_from_slice(extra);
            match crate::cli::Cli::parse_from(argv).cmd {
                Some(crate::cli::Cmd::Download(a)) => extras_override(&a, &["xml".to_owned()]),
                _ => unreachable!(),
            }
        };
        assert_eq!(parse(&[]).unwrap(), None);
        // 写了格式：按参数
        let o = parse(&[
            "--danmaku",
            "ASS, xml",
            "--cover",
            "png",
            "--subtitle",
            "srt",
            "--nfo",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(o.danmaku_formats, Some(vec!["ass".into(), "xml".into()]));
        assert_eq!(
            (o.cover, o.cover_format.as_deref()),
            (Some(true), Some("png"))
        );
        assert_eq!(
            (o.subtitles, o.subtitle_format.as_deref()),
            (Some(true), Some("srt"))
        );
        assert_eq!(o.nfo, Some(true));
        // 不写格式：只打开，格式按配置（弹幕取配置中的格式）
        let o = parse(&["--danmaku", "--subtitles", "--cover"])
            .unwrap()
            .unwrap();
        assert_eq!(o.danmaku_formats, Some(vec!["xml".into()]));
        assert_eq!((o.subtitles, o.subtitle_format), (Some(true), None));
        assert_eq!((o.cover, o.cover_format), (Some(true), None));
        // 只写语言也会打开字幕
        let o = parse(&["--subtitle-langs", "zh-CN,ai-zh"])
            .unwrap()
            .unwrap();
        assert_eq!(o.subtitles, Some(true));
        assert_eq!(
            o.subtitle_languages,
            Some(vec!["zh-CN".into(), "ai-zh".into()])
        );
        for (flag, v) in [
            ("--danmaku", "srt"),
            ("--subtitles", "vtt"),
            ("--cover", "bmp"),
        ] {
            let e = parse(&[flag, v]).unwrap_err();
            assert_eq!(e.code, ErrorCode::ArgInvalid);
            assert_eq!(
                crate::msg::message(bili23_domain::Lang::ZhCn, &e),
                format!("参数无效：{flag} {v}")
            );
        }
    }
}
