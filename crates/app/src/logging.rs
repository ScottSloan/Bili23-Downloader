//! 日志（Plan 10.3；P4 清单 Q4、第 5 项，P4-12）：`tracing` 输出到 stderr 与按天滚动的文件，写出前统一脱敏；
//! 崩溃报告（panic hook 调用 [`write_crash_report`]）。CLI 与 GUI（P5）共用这一份实现。
//!
//! | 项 | 做法 |
//! |---|---|
//! | 位置 | `AppPaths::logs`（ADR-002） |
//! | 文件 | `<前缀>.YYYY-MM-DD.log`，按天滚动，保留 [`RETENTION_DAYS`] 个文件 |
//! | 级别 | 文件默认 `info`；stderr 由调用方给（CLI 默认 `warn`）；环境变量 [`LOG_ENV`] 覆盖两者 |
//! | 脱敏 | 每条日志写出前经 [`redact`]：Cookie 头、`SESSDATA` 等凭据键值、带签名的查询参数、地址中的用户名密码 |
//! | 崩溃报告 | `crash-<时间>.txt`，最多保留 [`CRASH_REPORTS_KEPT`] 份，同样脱敏 |

use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use bili23_domain::{CoreError, ErrorCode};
use regex::Regex;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// 日志文件保留的天数（按天滚动，即保留的文件数）。
pub const RETENTION_DAYS: usize = 14;
/// 崩溃报告保留的份数。
pub const CRASH_REPORTS_KEPT: usize = 10;
/// 覆盖日志级别的环境变量（`tracing` 的过滤语法，例如 `debug`、`bili23_api=trace`）。
pub const LOG_ENV: &str = "BILI23_LOG";

/// 凭据类的键（Cookie、查询参数、JSON 字段中出现时都把值替换掉）。
const SECRET_KEYS: &[&str] = &[
    "SESSDATA",
    "bili_jct",
    "DedeUserID__ckMd5",
    "DedeUserID",
    "sid",
    "buvid3",
    "buvid4",
    "refresh_token",
    // compliance-allow(A3): 日志脱敏要识别并遮蔽这个参数名，本身不使用该参数
    "access_key",
    "access_token",
    "csrf",
    "csrf_token",
    "w_rid",
    "upsig",
    "uparams",
    "auth_key",
    "deadline",
    "qrcode_key",
    "password",
];

static PATTERNS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    let keys = SECRET_KEYS.join("|");
    vec![
        // Cookie / Set-Cookie / Authorization 头：整个值
        (
            Regex::new(
                r"(?i)\b((?:set-)?cookie|authorization|proxy-authorization)(\s*[:=]\s*)[^\r\n]+",
            )
            .expect("固定的正则"),
            "$1$2***",
        ),
        // key=value（Cookie 串、查询参数）
        (
            Regex::new(&format!(r"\b({keys})=([^;&\s\x22'}}]+)")).expect("固定的正则"),
            "$1=***",
        ),
        // "key": "value"（JSON）
        (
            Regex::new(&format!(r#""({keys})"(\s*:\s*)"[^"]*""#)).expect("固定的正则"),
            r#""$1"$2"***""#,
        ),
        // 地址中的用户名密码
        (
            Regex::new(r"(?i)\b(https?://)[^/\s:@]+:[^/\s@]+@").expect("固定的正则"),
            "$1***@",
        ),
    ]
});

/// 脱敏（Plan 10.3、ADR-006 §6 规则 3）：Cookie 头、凭据键值、带签名的查询参数、地址中的用户名密码。
pub fn redact(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for (re, rep) in PATTERNS.iter() {
        if re.is_match(&out) {
            out = Cow::Owned(re.replace_all(&out, *rep).into_owned());
        }
    }
    out
}

/// 写出前脱敏的写入器。`tracing-subscriber` 的 fmt 层把一条日志格式化完整后一次写出，所以按次脱敏即可。
struct Redacting<W>(W);

impl<W: Write> Write for Redacting<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        self.0.write_all(redact(&text).as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

#[derive(Clone)]
struct RedactingMake<M>(M);

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for RedactingMake<M> {
    type Writer = Redacting<M::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        Redacting(self.0.make_writer())
    }
}

/// 日志选项。
#[derive(Debug, Clone)]
pub struct LogOptions {
    /// 日志目录（`App::logs_dir`）
    pub dir: PathBuf,
    /// 文件名前缀（`bili23-cli`、`bili23-gui`）
    pub file_prefix: String,
    /// stderr 的级别过滤（`warn`、`info`、`debug`）；`None` 表示不输出到 stderr
    pub stderr: Option<String>,
    /// 文件的级别过滤（默认 `info`）
    pub file: String,
    /// stderr 是否带颜色（遵守 `NO_COLOR`，由调用方判断）
    pub ansi: bool,
}

/// 日志的生命周期：丢弃时把缓冲中的日志写完。
#[derive(Debug)]
pub struct LogGuard {
    _file: Option<tracing_appender::non_blocking::WorkerGuard>,
}

fn filter(default: &str) -> EnvFilter {
    std::env::var(LOG_ENV)
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(default))
}

/// 初始化全局日志（每个进程一次）。日志目录建不了时只输出到 stderr，并返回警告错误（不影响程序运行）。
///
/// # Errors
///
/// 全局日志已经初始化过（`INTERNAL`）。日志目录不可写时不返回错误，而是在结果的第二项给出（`IO_*`）。
pub fn init(opts: &LogOptions) -> Result<(LogGuard, Option<CoreError>), CoreError> {
    let mut warning = None;
    let file_layer = match std::fs::create_dir_all(&opts.dir).and_then(|()| {
        tracing_appender::rolling::RollingFileAppender::builder()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix(&opts.file_prefix)
            .filename_suffix("log")
            .max_log_files(RETENTION_DAYS)
            .build(&opts.dir)
            .map_err(std::io::Error::other)
    }) {
        Ok(appender) => {
            bili23_platform::perm::harden_dir(&opts.dir);
            let (nb, guard) = tracing_appender::non_blocking(appender);
            Some((
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(RedactingMake(nb))
                    .with_filter(filter(&opts.file)),
                guard,
            ))
        }
        Err(e) => {
            warning = Some(
                CoreError::new(ErrorCode::IoOther, e.to_string())
                    .with("path", opts.dir.to_string_lossy().into_owned()),
            );
            None
        }
    };
    let (file_layer, guard) = match file_layer {
        Some((l, g)) => (Some(l), Some(g)),
        None => (None, None),
    };
    let stderr_layer = opts.stderr.as_ref().map(|level| {
        tracing_subscriber::fmt::layer()
            .with_ansi(opts.ansi)
            .with_target(false)
            .without_time()
            .with_writer(RedactingMake(std::io::stderr))
            .with_filter(filter(level))
    });
    tracing_subscriber::registry()
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?;
    Ok((LogGuard { _file: guard }, warning))
}

use tracing_subscriber::Layer as _;

/// 日志目录：与 `App::start` 相同的规则（`--data-dir`、`BILI23_DATA_DIR`、便携模式、系统目录），在 App 启动之前就能取得
/// （日志与 panic hook 要先于其他初始化）。取不到用户目录时为 `None`。
pub fn default_dir(data_dir: Option<PathBuf>) -> Option<PathBuf> {
    bili23_platform::paths::resolve(data_dir)
        .ok()
        .map(|p| p.logs)
}

/// 写一份崩溃报告（panic hook 调用）：版本、平台、panic 信息与位置、backtrace，脱敏后写到 `dir/crash-<时间>.txt`，
/// 只保留最近 [`CRASH_REPORTS_KEPT`] 份。返回报告路径；写不了时为 `None`。
pub fn write_crash_report(dir: &Path, program: &str, message: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let tz = bili23_platform::tz::local_time_zone().unwrap_or_else(|f| f);
    let now = tz.to_datetime(jiff::Timestamp::now());
    let name = format!("crash-{}.txt", now.strftime("%Y%m%d-%H%M%S"));
    let path = dir.join(name);
    let body = format!(
        "{program} {}\nos: {} {}\ntime: {now}\n\n{message}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    std::fs::write(&path, redact(&body).as_bytes()).ok()?;
    bili23_platform::perm::harden_file(&path);
    prune(dir, "crash-", ".txt", CRASH_REPORTS_KEPT);
    Some(path)
}

/// 只保留按文件名排序最新的 `keep` 个 `prefix*suffix` 文件。
fn prune(dir: &Path, prefix: &str, suffix: &str, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix))
        })
        .collect();
    files.sort();
    let n = files.len().saturating_sub(keep);
    for f in files.into_iter().take(n) {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets() {
        let cases = [
            (
                "Cookie: SESSDATA=abc%2C123; bili_jct=deadbeef",
                "Cookie: ***",
            ),
            (
                "GET https://api.bilibili.com/x/nav?w_rid=0123abcd&wts=1700000000&foo=1",
                "GET https://api.bilibili.com/x/nav?w_rid=***&wts=1700000000&foo=1",
            ),
            (
                "url=https://upos-sz.bilivideo.com/a.m4s?deadline=1&upsig=ffee&uparams=e,deadline&x=1",
                "url=https://upos-sz.bilivideo.com/a.m4s?deadline=***&upsig=***&uparams=***&x=1",
            ),
            (
                r#"{"SESSDATA": "abc", "uname": "u", "refresh_token":"r"}"#,
                r#"{"SESSDATA": "***", "uname": "u", "refresh_token":"***"}"#,
            ),
            (
                "proxy http://alice:secret@127.0.0.1:7890 failed",
                "proxy http://***@127.0.0.1:7890 failed",
            ),
            ("nothing to hide", "nothing to hide"),
        ];
        for (input, want) in cases {
            assert_eq!(redact(input), want, "{input}");
        }
        assert!(matches!(redact("plain"), Cow::Borrowed(_)));
    }

    #[test]
    fn crash_report_redacted_and_pruned() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..12 {
            std::fs::write(
                dir.path().join(format!("crash-2000010{i:02}-000000.txt")),
                "x",
            )
            .unwrap();
        }
        let p = write_crash_report(dir.path(), "bili23", "panicked: SESSDATA=topsecret").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.contains("SESSDATA=***") && !text.contains("topsecret"),
            "{text}"
        );
        let left = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(left, CRASH_REPORTS_KEPT);
        assert!(p.exists());
    }
}
