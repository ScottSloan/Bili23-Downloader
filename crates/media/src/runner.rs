//! FFmpeg 的运行：进度、看门狗、取消（P3 清单 Q7）。
//!
//! - 参数前加 `-hide_banner -nostats -progress pipe:1`，按 `-progress` 输出的 `out_time_us` 报告进度；
//! - **看门狗**：连续 `watchdog`（默认 300 秒，沿用 2.x 的阈值）没有收到任何 progress 输出，判
//!   `MEDIA_WATCHDOG` 并强杀；
//! - **取消**：先向 stdin 写 `q` 让 FFmpeg 正常收尾，`kill_grace`（默认 2 秒）内没退出就强杀。
//!   因为要靠 stdin 发 `q`，这里**不加** `-nostdin`（清单 Q7 原写法与"写 q"互相矛盾）：stdin 是我们持有的管道，
//!   FFmpeg 不会读到终端；
//! - stderr 只保留末尾 64 KB（`RunOutput::stderr_tail`），失败时 `dev_message` 带末尾 2 KB。

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use bili23_domain::{CoreError, ErrorCode};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// stderr 保留的字节数。
pub const STDERR_TAIL_BYTES: usize = 64 * 1024;

/// 运行参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    /// 连续多久没有 progress 输出判为卡死
    pub watchdog: Duration,
    /// 取消时写 `q` 之后等待正常退出的时间
    pub kill_grace: Duration,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            watchdog: Duration::from_secs(300),
            kill_grace: Duration::from_secs(2),
        }
    }
}

/// 一次进度报告（`-progress` 输出的一个块）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunProgress {
    /// 已处理的输出时长（微秒）
    pub out_time_us: Option<u64>,
    /// 已写出的字节数
    pub total_size: Option<u64>,
    /// 处理速度（相对实时的倍数）
    pub speed: Option<f64>,
    /// `progress=end`
    pub finished: bool,
}

/// 成功运行的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOutput {
    /// stderr 末尾（最多 64 KB）
    pub stderr_tail: String,
}

/// 运行失败。
#[derive(Debug, Clone, PartialEq)]
pub enum RunError {
    /// 被取消令牌取消
    Cancelled,
    /// 启动失败、退出码非 0 或看门狗
    Failed(CoreError),
}

impl From<CoreError> for RunError {
    fn from(e: CoreError) -> Self {
        Self::Failed(e)
    }
}

/// 解析 `-progress` 输出，一个块结束（`progress=…` 行）时返回完整的进度。
#[derive(Debug, Default)]
pub struct ProgressParser {
    cur: RunProgress,
}

impl ProgressParser {
    /// 输入一行。
    pub fn feed(&mut self, line: &str) -> Option<RunProgress> {
        let (k, v) = line.trim().split_once('=')?;
        let v = v.trim();
        match k {
            "out_time_us" | "out_time_ms" => self.cur.out_time_us = v.parse().ok(),
            "total_size" => self.cur.total_size = v.parse().ok(),
            "speed" => self.cur.speed = v.trim_end_matches('x').trim().parse().ok(),
            "progress" => {
                self.cur.finished = v == "end";
                return Some(std::mem::take(&mut self.cur));
            }
            _ => {}
        }
        None
    }
}

/// 只保留末尾若干字节的缓冲。
#[derive(Debug, Default)]
pub struct TailBuffer {
    buf: Vec<u8>,
    cap: usize,
}

impl TailBuffer {
    /// 新建。
    pub fn new(cap: usize) -> Self {
        Self {
            buf: Vec::new(),
            cap,
        }
    }

    /// 追加。
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
        if self.buf.len() > self.cap {
            let cut = self.buf.len() - self.cap;
            self.buf.drain(..cut);
        }
    }

    /// 按 UTF-8 宽松解码。
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.buf).into_owned()
    }
}

/// 取字符串末尾不超过 `max` 字节的部分（按字符边界）。
pub fn tail_chars(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut i = s.len() - max;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}

enum End {
    Exited(std::process::ExitStatus),
    Watchdog,
    Cancelled,
}

/// 运行 FFmpeg。`argv` 是 `crate::ffmpeg` 构造的参数（不含可执行文件）。
///
/// # Errors
///
/// - 无法启动：`MEDIA_FFMPEG_MISSING`（`context.program`）；
/// - 退出码非 0：`MEDIA_FFMPEG_FAILED`（`context.exit_code`）；
/// - 看门狗：`MEDIA_WATCHDOG`（`context.watchdog_secs`）；
/// - 取消：[`RunError::Cancelled`]。
///
/// # Panics
///
/// 不会 panic：stdout、stderr 在启动时都设为管道。
pub async fn run(
    ffmpeg: &Path,
    argv: &[OsString],
    opts: &RunOptions,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(&RunProgress),
) -> Result<RunOutput, RunError> {
    let mut child = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-progress", "pipe:1"])
        .args(argv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            CoreError::new(ErrorCode::MediaFfmpegMissing, format!("spawn ffmpeg: {e}"))
                .with("program", "ffmpeg")
        })?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take().expect("stdout 是管道");
    let mut stderr = child.stderr.take().expect("stderr 是管道");

    let stderr_task = tokio::spawn(async move {
        let mut tail = TailBuffer::new(STDERR_TAIL_BYTES);
        let mut chunk = vec![0u8; 8192];
        while let Ok(n) = stderr.read(&mut chunk).await {
            if n == 0 {
                break;
            }
            tail.push(&chunk[..n]);
        }
        tail.text()
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut parser = ProgressParser::default();
    let mut stdout_open = true;
    let watchdog = tokio::time::sleep(opts.watchdog);
    tokio::pin!(watchdog);

    let end = loop {
        tokio::select! {
            () = cancel.cancelled() => break End::Cancelled,
            () = &mut watchdog => break End::Watchdog,
            line = lines.next_line(), if stdout_open => match line {
                Ok(Some(l)) => {
                    watchdog.as_mut().reset(tokio::time::Instant::now() + opts.watchdog);
                    if let Some(p) = parser.feed(&l) {
                        on_progress(&p);
                    }
                }
                _ => stdout_open = false,
            },
            status = child.wait(), if !stdout_open => match status {
                Ok(s) => break End::Exited(s),
                Err(e) => {
                    return Err(CoreError::new(ErrorCode::MediaFfmpegFailed, format!("wait: {e}")).into());
                }
            },
        }
    };

    match end {
        End::Exited(status) => {
            let tail = stderr_task.await.unwrap_or_default();
            if status.success() {
                Ok(RunOutput { stderr_tail: tail })
            } else {
                Err(CoreError::new(
                    ErrorCode::MediaFfmpegFailed,
                    format!("ffmpeg exited with {status}: {}", tail_chars(&tail, 2048)),
                )
                .with("exit_code", status.code().unwrap_or(-1))
                .into())
            }
        }
        End::Watchdog => {
            let _ = child.kill().await;
            stderr_task.abort();
            Err(CoreError::new(
                ErrorCode::MediaWatchdog,
                "ffmpeg produced no progress within the watchdog window",
            )
            .with("watchdog_secs", opts.watchdog.as_secs())
            .into())
        }
        End::Cancelled => {
            if let Some(mut s) = stdin.take() {
                let _ = s.write_all(b"q").await;
                let _ = s.flush().await;
                drop(s);
            }
            if tokio::time::timeout(opts.kill_grace, child.wait())
                .await
                .is_err()
            {
                let _ = child.kill().await;
            }
            stderr_task.abort();
            Err(RunError::Cancelled)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_blocks() {
        let mut p = ProgressParser::default();
        assert!(p.feed("frame=10").is_none());
        assert!(p.feed("out_time_us=1500000").is_none());
        assert!(p.feed("total_size=2048").is_none());
        assert!(p.feed("speed= 12.5x").is_none());
        assert!(p.feed("garbage").is_none());
        let b = p.feed("progress=continue").unwrap();
        assert_eq!(b.out_time_us, Some(1_500_000));
        assert_eq!(b.total_size, Some(2048));
        assert_eq!(b.speed, Some(12.5));
        assert!(!b.finished);
        p.feed("out_time_us=N/A");
        p.feed("speed=N/A");
        let b = p.feed("progress=end").unwrap();
        assert!(b.finished);
        assert_eq!(b.out_time_us, None);
        assert_eq!(b.speed, None);
    }

    #[test]
    fn tail_buffer_and_chars() {
        let mut t = TailBuffer::new(4);
        t.push(b"ab");
        t.push(b"cdef");
        assert_eq!(t.text(), "cdef");
        assert_eq!(tail_chars("abc", 10), "abc");
        assert_eq!(tail_chars("中文字", 4), "字");
        assert_eq!(RunOptions::default().watchdog, Duration::from_secs(300));
    }

    #[tokio::test]
    async fn missing_program() {
        let r = run(
            Path::new("/definitely/not/ffmpeg"),
            &[],
            &RunOptions::default(),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        match r {
            Err(RunError::Failed(e)) => assert_eq!(e.code, ErrorCode::MediaFfmpegMissing),
            other => panic!("{other:?}"),
        }
    }
}
