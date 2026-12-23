//! `bili23 dev download` / `bili23 dev tasks`：长测、吞吐对照与真实产物比对用的下载驱动（P3 清单 Q15；P4 清单 Q13）。
//!
//! P4 起编排与正式的 `bili23 download` 是**同一份代码**（`cmd::download`），这里只加上开发用的部分：测试身份
//! （golden-export 录入的测试账号 Cookie，只放在内存凭据库中）、临时数据目录、写进该目录配置文件的并发数 / 容器 / 代理。
//! `--data-dir` 指定一个持久目录时，可以在中断后用同一目录续传（启动恢复）。用法见 `tools/perf-baseline/README.md`。

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bili23_app::{App, AppOptions};
use bili23_domain::{TaskListQuery, TaskState};
use clap::Args;
use tokio_util::sync::CancellationToken;

use crate::cli::{DownloadArgs as FormalArgs, Global, StreamsArg};
use crate::ctx::{Ctx, Env};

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
    /// 选择表达式（草案 01，例如 `all`、`target`、`1-20`）。默认 `auto`：链接指向某个条目时只下载它，列表类链接下载全部
    #[arg(long, default_value = "auto")]
    pub select: String,
    /// 列表来源至多加载多少页（例如 UP 主空间）
    #[arg(long)]
    pub load_all: Option<u32>,
    /// 最多建多少个任务（按选择结果的顺序截取）
    #[arg(long)]
    pub limit: Option<usize>,
    /// 下载哪几路流
    #[arg(long, value_enum)]
    pub streams: Option<StreamsArg>,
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
    if let Some(c) = &a.container {
        let _ = write!(cfg, "[postprocess]\ncontainer = \"{c}\"\n");
    }
    if let Some(p) = &a.proxy {
        let _ = write!(cfg, "[network.proxy]\nmode = \"manual\"\nurl = \"{p}\"\n");
    }
    cfg
}

fn real_env(options: AppOptions, interrupt: CancellationToken) -> Env {
    Env {
        options,
        // 开发命令只有中文
        lang: bili23_domain::Lang::ZhCn,
        stdout: Env::shared(std::io::stdout()),
        stderr: Env::shared(std::io::stderr()),
        stdin: Arc::new(std::sync::Mutex::new(Box::new(std::io::BufReader::new(
            std::io::stdin(),
        )))),
        interactive: false,
        progress: false,
        interrupt,
    }
}

/// 运行 `dev download`。
pub async fn download(a: DownloadArgs) -> ExitCode {
    let (dir, temp) = match &a.data_dir {
        Some(d) => (d.clone(), false),
        None => (
            std::env::temp_dir().join(format!("bili23-dev-download-{}", std::process::id())),
            true,
        ),
    };
    if let Err(e) = std::fs::create_dir_all(dir.join("config")) {
        return fail(&e.to_string());
    }
    let cfg_path = dir.join("config").join("config.toml");
    if (temp || !cfg_path.exists())
        && let Err(e) = std::fs::write(&cfg_path, config_text(&a))
    {
        return fail(&e.to_string());
    }
    let options = AppOptions {
        data_dir: Some(dir.clone()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
        program: "bili23 dev".into(),
        ..AppOptions::default()
    };
    let interrupt = CancellationToken::new();
    let token = interrupt.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            token.cancel();
        }
    });
    let global = Global {
        jsonl: a.jsonl,
        non_interactive: true,
        ..Global::default()
    };
    let mut ctx = Ctx::new(global, real_env(options, interrupt.clone()));
    let app = match ctx.app() {
        Ok(app) => app,
        Err(e) => return fail(&e.to_string()),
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
    let formal = FormalArgs {
        urls: a.urls,
        dir: Some(a.dir),
        select: a.select,
        max_pages: a.load_all.unwrap_or(100),
        limit: a.limit,
        quality: a.qn.map(|q| q.to_string()),
        codec: a.codec.map(|c| c.to_string()),
        audio: None,
        streams: a.streams,
        on_exists: None,
        jobs: None,
        dry_run: a.dry_run,
        // 附加内容沿用临时配置（`dev download` 自己写入）
        danmaku: None,
        subtitles: None,
        subtitle_langs: Vec::new(),
        cover: None,
        nfo: false,
        metadata: false,
        chapters: false,
        no_merge: false,
    };
    let code = tokio::select! {
        r = crate::cmd::download::run(&mut ctx, formal) => match r {
            Ok(c) => c,
            Err(e) => ctx.fail(&e),
        },
        () = interrupt.cancelled() => crate::exit::INTERRUPTED,
    };
    ctx.shutdown().await;
    if temp {
        let _ = std::fs::remove_dir_all(dir);
    }
    ExitCode::from(code)
}

/// 运行 `dev tasks`：列出数据目录中的任务（失败的带错误码）。
pub async fn tasks(data_dir: PathBuf, state: Option<String>) -> ExitCode {
    let app = match App::start(AppOptions {
        data_dir: Some(data_dir),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
        program: "bili23 dev".into(),
        ..AppOptions::default()
    }) {
        Ok(a) => a,
        Err(e) => return fail(&e.to_string()),
    };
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
