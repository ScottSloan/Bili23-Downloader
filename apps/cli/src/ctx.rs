//! 命令运行的上下文：应用实例、输出、交互（P4 清单第 4 项）。

use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_app::{App, AppOptions, Event};
use bili23_domain::{CoreError, Lang};
use serde::Serialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::cli::Global;
use crate::{CLI_SCHEMA_VERSION, msg, t};

/// 共享的输出流。
pub type Shared = Arc<Mutex<Box<dyn Write + Send>>>;

/// 一次运行的环境（`main.rs` 用真实的终端；测试注入内存缓冲与回放传输层）。
pub struct Env {
    /// 启动 App 的选项（`--data-dir`、`--proxy` 会覆盖其中的对应项）
    pub options: AppOptions,
    /// 界面语言（`main.rs` 由 [`crate::i18n::detect`] 定下）
    pub lang: Lang,
    /// 标准输出
    pub stdout: Shared,
    /// 标准错误
    pub stderr: Shared,
    /// 标准输入
    pub stdin: Arc<Mutex<Box<dyn BufRead + Send>>>,
    /// 标准输入与标准错误都是终端（可以询问用户）
    pub interactive: bool,
    /// 标准错误是终端（可以画进度条）
    pub progress: bool,
    /// 中断令牌（Ctrl-C）
    pub interrupt: CancellationToken,
}

impl Env {
    /// 把写入器包成共享的输出流。
    pub fn shared(w: impl Write + Send + 'static) -> Shared {
        Arc::new(Mutex::new(Box::new(w)))
    }
}

fn lock<T: ?Sized>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct Ctx {
    pub g: Global,
    pub lang: Lang,
    pub env: Env,
    app: Option<App>,
}

impl Ctx {
    pub fn new(g: Global, env: Env) -> Self {
        Self {
            g,
            lang: env.lang,
            env,
            app: None,
        }
    }

    /// 这次运行同时下载的任务数（`--jobs`）：只在内存中覆盖配置。要在第一次 [`Ctx::app`] 之前调用。
    pub fn set_jobs(&mut self, jobs: Option<u8>) {
        if jobs.is_some() {
            self.env.options.max_concurrent_tasks = jobs;
        }
    }

    /// 应用实例（第一次用到时启动）。
    pub fn app(&mut self) -> Result<App, CoreError> {
        if let Some(a) = &self.app {
            return Ok(a.clone());
        }
        let mut opts = std::mem::take(&mut self.env.options);
        if let Some(d) = &self.g.data_dir {
            opts.data_dir = Some(d.clone());
        }
        if let Some(p) = &self.g.proxy {
            opts.proxy_override = Some(p.clone());
        }
        if opts.program.is_empty() {
            opts.program = "bili23".into();
        }
        let app = App::start(opts)?;
        self.app = Some(app.clone());
        Ok(app)
    }

    /// 退出协议：落盘、释放引擎持有者锁（ADR-003 §1）。
    pub async fn shutdown(&mut self) {
        if let Some(a) = self.app.take() {
            a.shutdown(Duration::from_secs(10)).await;
        }
    }

    /// 是否可以询问用户：终端、没有 `--non-interactive`、不是机器可读的输出。
    pub fn interactive(&self) -> bool {
        self.env.interactive && !self.g.non_interactive && !self.g.machine()
    }

    /// 是否画进度条。
    pub fn progress(&self) -> bool {
        self.env.progress && !self.g.machine() && !self.g.quiet
    }

    /// 人类可读模式下写一行到标准输出。
    pub fn out(&self, line: &str) {
        if !self.g.machine() {
            let _ = writeln!(lock(&self.env.stdout), "{line}");
        }
    }

    /// 写一行提示到标准错误（`-q` 时不写）。
    pub fn note(&self, line: &str) {
        if !self.g.quiet {
            let _ = writeln!(lock(&self.env.stderr), "{line}");
        }
    }

    /// 输出最终结果：`--json` / `--jsonl` 时是 `{"schema_version": 1, "result": …}`，否则调用 `human`。
    pub fn result<T: Serialize>(&self, v: &T, human: impl FnOnce(&Self)) {
        if self.g.machine() {
            let doc = json!({"schema_version": CLI_SCHEMA_VERSION, "result": v});
            let _ = writeln!(lock(&self.env.stdout), "{doc}");
        } else {
            human(self);
        }
    }

    /// `--jsonl` 时逐行输出一个事件封套。
    pub fn event(&self, e: &Event) {
        if self.g.jsonl {
            let _ = writeln!(
                lock(&self.env.stdout),
                "{}",
                serde_json::to_string(&**e).unwrap_or_default()
            );
        }
    }

    /// 输出错误并返回它的退出码。
    pub fn fail(&self, e: &CoreError) -> u8 {
        tracing::info!(code = %e.code, dev_message = %e.dev_message, "command failed");
        if self.g.machine() {
            let doc = json!({"schema_version": CLI_SCHEMA_VERSION, "error": e});
            let _ = writeln!(lock(&self.env.stdout), "{doc}");
        } else {
            let mut line = t!(self.lang, "错误：{0}", msg::message(self.lang, e));
            if self.g.verbose > 0 {
                line.push_str(&format!("\n  {}", msg::detail(e)));
            }
            let _ = writeln!(lock(&self.env.stderr), "{line}");
        }
        crate::exit::for_error(e)
    }

    /// 问用户一个问题（写到标准错误），读一行回答；读不到时为 `None`。
    pub fn ask(&self, question: &str) -> Option<String> {
        {
            let mut err = lock(&self.env.stderr);
            let _ = write!(err, "{question}");
            let _ = err.flush();
        }
        let mut line = String::new();
        match lock(&self.env.stdin).read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim().to_owned()),
        }
    }

    /// 读标准输入的全部行（`-` 参数）。
    pub fn stdin_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stdin = lock(&self.env.stdin);
        let mut line = String::new();
        while matches!(stdin.read_line(&mut line), Ok(n) if n > 0) {
            let t = line.trim();
            if !t.is_empty() {
                out.push(t.to_owned());
            }
            line.clear();
        }
        out
    }

    /// 读标准输入的全部内容。
    pub fn stdin_text(&self) -> String {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut *lock(&self.env.stdin), &mut s);
        s
    }

    /// 链接参数：`-` 展开为标准输入的各行。
    pub fn urls(&self, args: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for a in args {
            if a == "-" {
                out.extend(self.stdin_lines());
            } else {
                out.push(a.clone());
            }
        }
        out
    }
}
