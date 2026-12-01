//! `bili23 dev download` / `bili23 dev tasks`：P3 验收用的下载驱动（P3 清单 Q15、第 10 项）。
//!
//! 用于 1600+ 任务长测、吞吐对照与真实产物比对（第 B10 批）；正式的 `bili23 download` 等命令在 P4。
//! 默认使用临时数据目录与内存凭据库；`--data-dir` 指定一个持久目录时，可以在中断后用同一目录续传（启动恢复）。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bili23_app::pipeline::CreateOptions;
use bili23_app::{App, AppOptions, Filter};
use bili23_domain::{EventKind, ExpandPolicy, Projection, TaskListQuery, TaskState};
use clap::Args;

/// `dev download` 的参数。
#[derive(Debug, Args)]
pub struct DownloadArgs {
    /// 链接
    #[arg(required = true)]
    pub urls: Vec<String>,
    /// 输出目录
    #[arg(long)]
    pub dir: PathBuf,
    /// 身份：anon / normal / vip（normal、vip 读取 golden-export 录入的测试账号 Cookie）
    #[arg(long, default_value = "anon")]
    pub identity: String,
    /// 选择表达式（草案 01，例如 `all`、`target`、`1-20`）。默认 `auto`：链接指向某个条目时（稿件链接即使属于合集）
    /// 只下载它（`target`），列表类链接（空间、收藏夹）没有目标时下载全部
    #[arg(long, default_value = "auto")]
    pub select: String,
    /// 列表来源加载全部页（例如 UP 主空间），上限页数
    #[arg(long)]
    pub load_all: Option<u32>,
    /// 最多建多少个任务（按选择结果的顺序截取）
    #[arg(long)]
    pub limit: Option<usize>,
    /// 下载哪几路流：`av` / `video_only` / `audio_only` / `none`
    #[arg(long)]
    pub streams: Option<String>,
    /// 画质（qn），例如 16 表示 360P（长测用最低档）；不给时为"自动"
    #[arg(long)]
    pub qn: Option<u32>,
    /// 视频编码（codecid）：7 = AVC，12 = HEVC，13 = AV1；不给时为"自动"
    #[arg(long)]
    pub codec: Option<u32>,
    /// 同时下载的任务数
    #[arg(long, default_value_t = 3)]
    pub max_tasks: u8,
    /// 合并容器：`mp4` / `mkv`
    #[arg(long)]
    pub container: Option<String>,
    /// 手动 HTTP 代理，例如 `http://127.0.0.1:7890`
    #[arg(long)]
    pub proxy: Option<String>,
    /// 持久的数据目录（中断后用同一目录可以续传）；不给时用临时目录，结束后删除
    #[arg(long)]
    pub data_dir: Option<PathBuf>,
    /// 逐行输出事件封套（JSON Lines），供长测统计
    #[arg(long)]
    pub jsonl: bool,
    /// 每隔多少秒在标准错误输出一行汇总
    #[arg(long, default_value_t = 10)]
    pub report_secs: u64,
    /// 只列出将要下载的条目（标题与 SourceKey），不建任务
    #[arg(long)]
    pub dry_run: bool,
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("错误：{msg}");
    ExitCode::from(2)
}

fn config_text(a: &DownloadArgs) -> String {
    let mut cfg = format!(
        "schema_version = 1\n[download]\nmax_concurrent_tasks = {}\n",
        a.max_tasks.clamp(1, 10)
    );
    if let Some(s) = &a.streams {
        let _ = writeln!(cfg, "streams = \"{s}\"");
    }
    if let Some(c) = &a.container {
        let _ = write!(cfg, "[postprocess]\ncontainer = \"{c}\"\n");
    }
    if let Some(p) = &a.proxy {
        let _ = write!(cfg, "[network.proxy]\nmode = \"manual\"\nurl = \"{p}\"\n");
    }
    cfg
}

fn start(a: &DownloadArgs) -> Result<(App, PathBuf, bool), String> {
    let (dir, temp) = match &a.data_dir {
        Some(d) => (d.clone(), false),
        None => (
            std::env::temp_dir().join(format!("bili23-dev-download-{}", std::process::id())),
            true,
        ),
    };
    std::fs::create_dir_all(dir.join("config")).map_err(|e| e.to_string())?;
    let cfg_path = dir.join("config").join("config.toml");
    if temp || !cfg_path.exists() {
        std::fs::write(&cfg_path, config_text(a)).map_err(|e| e.to_string())?;
    }
    let app = App::start(AppOptions {
        data_dir: Some(dir.clone()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
        transport: None,
        program: "bili23 dev".into(),
        ..AppOptions::default()
    })
    .map_err(|e| e.to_string())?;
    Ok((app, dir, temp))
}

/// 运行 `dev download`。
#[allow(clippy::too_many_lines)] // 一条完整的驱动流程：登录 → 解析 → 选择 → 建任务 → 等待
pub async fn download(a: DownloadArgs) -> ExitCode {
    let (app, dir, temp) = match start(&a) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    match bili23_app::dev::identity_cookie(&a.identity) {
        Ok(Some(c)) => {
            if let Err(e) = app.dev_set_cookies(&c) {
                return fail(&e.to_string());
            }
        }
        Ok(None) if a.identity != "anon" => {
            return fail(&format!("凭据库中没有 {} 的测试账号 Cookie", a.identity));
        }
        Ok(None) => {}
        Err(e) => return fail(&e.to_string()),
    }
    let _ = app.bootstrap().await;
    // 同一个数据目录再次运行时，先让上次没完成的任务恢复
    if let Err(e) = app.ensure_tasks().await {
        return fail(&e.to_string());
    }
    let mut sub = app.subscribe(Filter::default(), None);

    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = match app.add_sources(s, a.urls.clone()).await {
        Ok(x) => x,
        Err(e) => return fail(&e.to_string()),
    };
    app.wait_operation(op).await;
    if let Some(cap) = a.load_all {
        let snap = app.session_snapshot(s, Projection::Items, Some(0..0)).await;
        if let Ok(snap) = snap {
            for src in &snap.sources {
                if let Ok(op) = app.load_all(s, src.source_id, cap).await {
                    app.wait_operation(op).await;
                }
            }
        }
    }
    let selection = if a.select == "auto" {
        match app.resolve_selection(s, "target").await {
            Ok(x) if !x.node_ids.is_empty() => Ok(x),
            _ => app.resolve_selection(s, "all").await,
        }
    } else {
        app.resolve_selection(s, &a.select).await
    };
    let selection = match selection {
        Ok(x) => x,
        Err(e) => return fail(&e.to_string()),
    };
    let mut nodes = selection.node_ids;
    if let Some(n) = a.limit {
        nodes.truncate(n);
    }
    if nodes.is_empty() {
        return fail("没有选中任何条目");
    }
    if a.dry_run {
        for n in &nodes {
            if let Ok((v, _)) = app.node_detail(s, *n).await
                && let Some(it) = v.item
            {
                println!(
                    "{}	{}",
                    it.source_key.map(|k| k.to_string()).unwrap_or_default(),
                    it.item.title
                );
            }
        }
        eprintln!("共 {} 个条目（--dry-run，未建任务）", nodes.len());
        app.shutdown(Duration::from_secs(2)).await;
        if temp {
            let _ = std::fs::remove_dir_all(dir);
        }
        return ExitCode::SUCCESS;
    }
    let preference = (a.qn.is_some() || a.codec.is_some()).then(|| {
        let mut p = app.stream_preference();
        p.video_quality = a.qn;
        p.video_codec = a.codec;
        p
    });
    let ids = match app
        .task_create(
            s,
            nodes,
            CreateOptions {
                output_dir: Some(a.dir.clone()),
                preference,
                ..CreateOptions::default()
            },
        )
        .await
    {
        Ok(ids) => ids,
        Err(e) => return fail(&e.to_string()),
    };
    eprintln!(
        "已建任务 {} 个，输出到 {}",
        ids.tasks.len(),
        a.dir.display()
    );

    let started = Instant::now();
    let mut last_report = Instant::now();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut bytes: BTreeMap<String, u64> = BTreeMap::new();
    let mut last_bytes = 0u64;
    loop {
        let e = match tokio::time::timeout(Duration::from_secs(1), sub.recv()).await {
            Ok(Some(e)) => Some(e),
            Ok(None) => break,
            Err(_) => None,
        };
        if let Some(e) = &e {
            if a.jsonl {
                println!("{}", serde_json::to_string(&**e).unwrap_or_default());
            }
            match e.kind {
                EventKind::TaskCountsChanged => {
                    counts =
                        serde_json::from_value(e.payload["counts"].clone()).unwrap_or_default();
                }
                EventKind::TaskProgress => {
                    for p in e.payload["items"].as_array().into_iter().flatten() {
                        bytes.insert(
                            p["id"].as_str().unwrap_or_default().to_owned(),
                            p["done"].as_u64().unwrap_or(0),
                        );
                    }
                }
                _ => {}
            }
        }
        if last_report.elapsed() >= Duration::from_secs(a.report_secs.max(1)) {
            let total: u64 = bytes.values().sum();
            #[allow(clippy::cast_precision_loss)]
            let rate = (total.saturating_sub(last_bytes)) as f64
                / last_report.elapsed().as_secs_f64()
                / 1024.0
                / 1024.0;
            eprintln!(
                "[{:>6.0}s] {} | {:.2} MiB/s",
                started.elapsed().as_secs_f64(),
                serde_json::to_string(&counts).unwrap_or_default(),
                rate
            );
            last_bytes = total;
            last_report = Instant::now();
        }
        let active = [
            "queued",
            "resolving",
            "downloading",
            "post_processing",
            "registering",
        ]
        .iter()
        .map(|k| counts.get(*k).copied().unwrap_or(0))
        .sum::<u64>();
        let done = counts.values().sum::<u64>();
        if e.as_ref()
            .is_some_and(|e| e.kind == EventKind::TaskQueueDrained)
            || (done >= ids.tasks.len() as u64 && active == 0 && !counts.is_empty())
        {
            break;
        }
    }
    let ok = counts.get("completed").copied().unwrap_or(0)
        + counts.get("completed_with_warnings").copied().unwrap_or(0);
    eprintln!(
        "结束：用时 {:.0}s，{}",
        started.elapsed().as_secs_f64(),
        serde_json::to_string(&counts).unwrap_or_default()
    );
    app.shutdown(Duration::from_secs(10)).await;
    if temp {
        let _ = std::fs::remove_dir_all(dir);
    }
    if ok == ids.tasks.len() as u64 {
        ExitCode::SUCCESS
    } else {
        // 批量中部分失败（ADR-006 §6 的退出码 6）
        ExitCode::from(6)
    }
}

/// 运行 `dev tasks`：列出数据目录中的任务（失败的带错误码）。
pub async fn tasks(data_dir: PathBuf, state: Option<String>) -> ExitCode {
    let app = match App::start(AppOptions {
        data_dir: Some(data_dir),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
        transport: None,
        program: "bili23 dev".into(),
        ..AppOptions::default()
    }) {
        Ok(a) => a,
        Err(e) => return fail(&e.to_string()),
    };
    if let Err(e) = app.ensure_tasks().await {
        return fail(&e.to_string());
    }
    let states = match state.as_deref().map(TaskState::from_code) {
        None => Vec::new(),
        Some(Some(s)) => vec![s],
        Some(None) => return fail("未知的任务状态"),
    };
    let mut q = TaskListQuery {
        states,
        limit: 1000,
        ..TaskListQuery::default()
    };
    loop {
        let page = match app.task_list(q.clone()).await {
            Ok(p) => p,
            Err(e) => return fail(&e.to_string()),
        };
        for t in &page.items {
            println!("{}", serde_json::to_string(t).unwrap_or_default());
        }
        match page.next {
            Some(n) => q.after = Some(n),
            None => break,
        }
    }
    if let Ok(c) = app.task_counts().await {
        eprintln!("{}", serde_json::to_string(&c).unwrap_or_default());
    }
    app.shutdown(Duration::from_secs(5)).await;
    ExitCode::SUCCESS
}
