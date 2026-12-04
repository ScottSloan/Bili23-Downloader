//! 分片下载一个文件（P3 清单 Q3、Q5；对应 2.x `downloader/downloader.py` 的 `ChunkWorker` 与 `Downloader`）。
//!
//! - 先探测候选，得到文件大小与 `ETag`，胜出者作为首选节点；
//! - 文件按 4 MiB 分片，`connections` 个工作者从同一个队列取分片，各自持有独立的文件句柄，按偏移写入 `.part`；
//! - 每片的已写字节数在内存中维护，定期（默认 2 秒）与每片完成时交给 [`ProgressSink::persist`] 落盘；
//!   续传时按已写字节发 Range；
//! - 每个响应都核对状态码、Content-Range（起止与总长）、`ETag`、Content-Type，不符的响应一个字节都不写；
//! - 节点级失败换下一个候选并计入健康度；对象级失败只在本文件内排除该候选；408 / 429 / 5xx 先在同一节点
//!   退避重试；正文读到一半断开时保留已写的部分，从断点继续；
//! - 全部完成后若 `ETag` 形如 MD5 就流式校验；不符时整文件重下一次，仍不符报 `DL_INTEGRITY`；
//! - 所有候选都不可用时报 `DL_ALL_CDN_FAILED`，`context.nodes` 列出**全部**节点与原因（不截断，R6 §2.5 第 5 条）。

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_api::net::{BoxFuture, StreamClient, StreamRequest};
use bili23_domain::{CoreError, ErrorCode};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::cdn::{
    Candidate, FailureClass, HostHealth, NodeFailure, StatusAction, Tier, answered_failure,
    classify_transport, content_type_rejected, status_action, transport_reason,
};
use crate::integrity::{file_md5, is_md5, normalize_etag, parse_content_range};
use crate::limiter::RateLimiter;
use crate::probe::{ProbeOutcome, probe};

/// 下载参数。
#[derive(Debug, Clone)]
pub struct FetchConfig {
    /// 单个文件的并发连接数（`download.connections_per_task`，默认 4）
    pub connections: usize,
    /// 分片大小（默认 4 MiB，沿用 2.x）
    pub chunk_size: u64,
    /// 408 / 429 / 5xx 在同一节点上的重试次数
    pub same_node_retries: u32,
    /// 同一节点重试的基础退避（之后每次翻倍）
    pub retry_backoff: Duration,
    /// 进度落盘的间隔
    pub persist_interval: Duration,
    /// 探测窗口
    pub probe_window: usize,
    /// 写盘前在内存中累积的字节数
    pub write_buffer: usize,
}

impl Default for FetchConfig {
    fn default() -> Self {
        Self {
            connections: 4,
            chunk_size: 4 * 1024 * 1024,
            same_node_retries: 3,
            retry_backoff: Duration::from_millis(500),
            persist_interval: Duration::from_secs(2),
            probe_window: 4,
            write_buffer: 256 * 1024,
        }
    }
}

/// 一个要下载的文件（一路流）。
#[derive(Debug, Clone)]
pub struct FileSpec {
    /// 文件键（`video` / `audio` / `flv.0` …），在任务内唯一
    pub key: String,
    /// `.part` 文件路径
    pub part_path: PathBuf,
    /// 有序的候选地址
    pub candidates: Vec<Candidate>,
    /// 额外的请求头（`Referer` 等）
    pub headers: Vec<(String, String)>,
}

/// 续传状态（落盘到 `tasks.db` 的 `task_files` / `task_chunks`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeState {
    /// 文件大小
    pub size: u64,
    /// 规范化后的 `ETag`
    pub etag: Option<String>,
    /// 分片大小
    pub chunk_size: u64,
    /// 每片已写的字节数
    pub written: Vec<u64>,
}

impl ResumeState {
    /// 已写的总字节数。
    pub fn done(&self) -> u64 {
        self.written.iter().sum()
    }
}

/// 进度的去处（第 B6 批由任务库实现）。
pub trait ProgressSink: Send + Sync {
    /// 已下载字节数变化（高频；调用方自己节流）。
    fn progress(&self, key: &str, done: u64, total: u64);
    /// 落盘续传状态。
    fn persist<'a>(
        &'a self,
        key: &'a str,
        state: &'a ResumeState,
    ) -> BoxFuture<'a, Result<(), CoreError>>;
}

/// 下载完成的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOutcome {
    /// 文件大小
    pub size: u64,
    /// 规范化后的 `ETag`
    pub etag: Option<String>,
    /// 最后一个成功提供数据的节点
    pub winner_host: String,
    /// 它所在的层
    pub winner_tier: Tier,
    /// 是否做过 MD5 校验
    pub md5_verified: bool,
    /// 过程中记录到的失败（诊断用）
    pub failures: Vec<NodeFailure>,
}

/// 下载失败。
#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    /// 被取消（续传状态已落盘）
    Cancelled,
    /// 失败
    Failed(CoreError),
}

impl From<CoreError> for FetchError {
    fn from(e: CoreError) -> Self {
        Self::Failed(e)
    }
}

/// 本地 IO 错误 → 对外错误（磁盘满单独成码）。
pub fn io_error(e: &std::io::Error, path: &Path) -> CoreError {
    let code = match e.kind() {
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
            ErrorCode::DlDiskFull
        }
        std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
        std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        _ => ErrorCode::IoOther,
    };
    CoreError::new(code, e.to_string()).with("path", path.to_string_lossy().into_owned())
}

/// 全部候选不可用。
pub fn all_failed(key: &str, failures: &[NodeFailure]) -> CoreError {
    CoreError::new(ErrorCode::DlAllCdnFailed, "no usable candidate")
        .with("file", key)
        .with(
            "nodes",
            serde_json::to_value(failures).unwrap_or(serde_json::Value::Null),
        )
        .retryable(true)
}

/// 下载器：持有下载与探测两个客户端（连接池隔离）、共享的节点健康度与全局限速。
#[derive(Debug, Clone)]
pub struct Fetcher {
    download: StreamClient,
    probe: StreamClient,
    health: Arc<HostHealth>,
    limiter: Arc<RateLimiter>,
}

struct Shared {
    queue: VecDeque<usize>,
    written: Vec<u64>,
    excluded: HashSet<usize>,
    preferred: usize,
    failures: Vec<NodeFailure>,
    fatal: Option<CoreError>,
}

struct Job {
    key: String,
    part: PathBuf,
    candidates: Vec<Candidate>,
    headers: Vec<(String, String)>,
    size: u64,
    etag: Option<String>,
    chunk_size: u64,
    cfg: FetchConfig,
    shared: Mutex<Shared>,
    done: AtomicU64,
}

impl Job {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn chunk_range(&self, idx: usize) -> (u64, u64) {
        let start = idx as u64 * self.chunk_size;
        let end = (start + self.chunk_size).min(self.size) - 1;
        (start, end)
    }

    fn snapshot(&self) -> ResumeState {
        ResumeState {
            size: self.size,
            etag: self.etag.clone(),
            chunk_size: self.chunk_size,
            written: self.lock().written.clone(),
        }
    }

    fn fail(&self, c: &Candidate, class: FailureClass, reason: String) {
        self.lock().failures.push(NodeFailure {
            host: c.host(),
            tier: c.tier,
            class,
            reason,
        });
    }
}

enum Attempt {
    /// 这一片完成
    Done,
    /// 有进展但断开了，可以继续用同一节点
    Progress,
    /// 换节点
    Next,
}

impl Fetcher {
    /// 新建。
    pub fn new(
        download: StreamClient,
        probe: StreamClient,
        health: Arc<HostHealth>,
        limiter: Arc<RateLimiter>,
    ) -> Self {
        Self {
            download,
            probe,
            health,
            limiter,
        }
    }

    /// 共享的节点健康度。
    pub fn health(&self) -> &Arc<HostHealth> {
        &self.health
    }

    /// 下载一个文件到 `spec.part_path`。`resume` 与探测结果一致（大小、`ETag`、分片大小）且 `.part` 存在时续传。
    ///
    /// # Errors
    ///
    /// 见模块说明。
    #[allow(clippy::too_many_lines)] // 探测、续传判定、分片、校验与重下是一条顺序流程，拆开反而难读
    pub async fn fetch_file(
        &self,
        spec: &FileSpec,
        resume: Option<ResumeState>,
        sink: Arc<dyn ProgressSink>,
        cfg: &FetchConfig,
        cancel: &CancellationToken,
    ) -> Result<FileOutcome, FetchError> {
        let mut resume = resume;
        let mut integrity_retry = false;
        let mut history = Vec::new();
        loop {
            let ordered = self.health.order(&spec.candidates);
            let (ok, probe_failures) = match probe(
                &self.probe,
                &ordered,
                &spec.headers,
                &self.health,
                cfg.probe_window,
                cancel,
            )
            .await
            {
                ProbeOutcome::Found(ok, f) => (ok, f),
                ProbeOutcome::AllFailed(f) => {
                    history.extend(f);
                    return Err(all_failed(&spec.key, &history).into());
                }
                ProbeOutcome::Cancelled => return Err(FetchError::Cancelled),
            };
            history.extend(probe_failures);
            let chunk_size = cfg.chunk_size.max(1);
            let chunks = usize::try_from(ok.size.div_ceil(chunk_size)).unwrap_or(usize::MAX);
            let part_len = tokio::fs::metadata(&spec.part_path)
                .await
                .ok()
                .map(|m| m.len());
            let written = match resume.take() {
                Some(r)
                    if r.size == ok.size
                        && r.chunk_size == chunk_size
                        && r.written.len() == chunks
                        && etag_compatible(r.etag.as_deref(), ok.etag.as_deref())
                        && part_len == Some(ok.size) =>
                {
                    r.written
                }
                _ => vec![0; chunks],
            };
            prepare_part(&spec.part_path, ok.size).await?;
            let job = Arc::new(Job {
                key: spec.key.clone(),
                part: spec.part_path.clone(),
                candidates: ordered,
                headers: spec.headers.clone(),
                size: ok.size,
                etag: ok.etag.clone(),
                chunk_size,
                cfg: cfg.clone(),
                done: AtomicU64::new(written.iter().sum()),
                shared: Mutex::new(Shared {
                    queue: (0..chunks).collect(),
                    written,
                    excluded: HashSet::new(),
                    preferred: ok.index,
                    failures: Vec::new(),
                    fatal: None,
                }),
            });
            let result = self.run_job(&job, &sink, cancel).await;
            history.extend(std::mem::take(&mut job.lock().failures));
            let preferred = job.lock().preferred;
            result?;

            let mut md5_verified = false;
            if let Some(etag) = job.etag.as_deref().filter(|e| is_md5(e)) {
                let path = spec.part_path.clone();
                let tok = cancel.clone();
                let digest = tokio::task::spawn_blocking(move || file_md5(&path, &tok))
                    .await
                    .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?
                    .map_err(|e| io_error(&e, &spec.part_path))?;
                match digest {
                    None => return Err(FetchError::Cancelled),
                    Some(d) if d == etag => md5_verified = true,
                    Some(_) if !integrity_retry => {
                        // 整文件重下一次（2.x 也是删掉重来）
                        integrity_retry = true;
                        let _ = tokio::fs::remove_file(&spec.part_path).await;
                        continue;
                    }
                    Some(d) => {
                        return Err(CoreError::new(ErrorCode::DlIntegrity, "md5 mismatch")
                            .with("file", spec.key.clone())
                            .with("expected", etag)
                            .with("actual", d)
                            .into());
                    }
                }
            }
            let winner = &job.candidates[preferred];
            return Ok(FileOutcome {
                size: job.size,
                etag: job.etag.clone(),
                winner_host: winner.host(),
                winner_tier: winner.tier,
                md5_verified,
                failures: history,
            });
        }
    }

    async fn run_job(
        &self,
        job: &Arc<Job>,
        sink: &Arc<dyn ProgressSink>,
        cancel: &CancellationToken,
    ) -> Result<(), FetchError> {
        let stop = cancel.child_token();
        let mut set = JoinSet::new();
        for _ in 0..job.cfg.connections.max(1) {
            let this = self.clone();
            let job = job.clone();
            let sink = sink.clone();
            let stop = stop.clone();
            set.spawn(async move { this.worker(&job, &sink, &stop).await });
        }
        let mut ticker = tokio::time::interval(job.cfg.persist_interval);
        ticker.tick().await;
        loop {
            tokio::select! {
                next = set.join_next() => match next {
                    Some(_) => {}
                    None => break,
                },
                _ = ticker.tick() => {
                    sink.persist(&job.key, &job.snapshot()).await?;
                }
            }
        }
        sink.persist(&job.key, &job.snapshot()).await?;
        if let Some(e) = job.lock().fatal.take() {
            return Err(FetchError::Failed(e));
        }
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }
        Ok(())
    }

    async fn worker(&self, job: &Arc<Job>, sink: &Arc<dyn ProgressSink>, stop: &CancellationToken) {
        let mut file = match tokio::fs::OpenOptions::new()
            .write(true)
            .open(&job.part)
            .await
        {
            Ok(f) => f,
            Err(e) => {
                job.lock().fatal = Some(io_error(&e, &job.part));
                stop.cancel();
                return;
            }
        };
        loop {
            if stop.is_cancelled() {
                return;
            }
            let Some(idx) = job.lock().queue.pop_front() else {
                return;
            };
            if let Err(e) = self.chunk(job, idx, &mut file, sink, stop).await {
                let mut sh = job.lock();
                if sh.fatal.is_none() {
                    sh.fatal = Some(e);
                }
                drop(sh);
                stop.cancel();
                return;
            }
        }
    }

    /// 下载一片。返回 `Err` 表示整个文件失败。被取消时返回 `Ok`（由调用方判断）。
    async fn chunk(
        &self,
        job: &Arc<Job>,
        idx: usize,
        file: &mut tokio::fs::File,
        sink: &Arc<dyn ProgressSink>,
        stop: &CancellationToken,
    ) -> Result<(), CoreError> {
        let mut tried: HashSet<usize> = HashSet::new();
        loop {
            if stop.is_cancelled() {
                return Ok(());
            }
            let (start, end) = job.chunk_range(idx);
            let off = start + job.lock().written[idx];
            if off > end {
                return Ok(());
            }
            let Some(ci) = pick(job, &tried) else {
                let failures = job.lock().failures.clone();
                return Err(all_failed(&job.key, &failures));
            };
            match self
                .attempt(job, idx, ci, off, end, file, sink, stop)
                .await?
            {
                Attempt::Done => {
                    self.health.record_success(&job.candidates[ci].host());
                    job.lock().preferred = ci;
                    sink.persist(&job.key, &job.snapshot()).await?;
                    return Ok(());
                }
                // 有进展但断开了：这个节点基本可用，本片从断点继续，所有节点都可以再试
                Attempt::Progress => tried.clear(),
                Attempt::Next => {
                    tried.insert(ci);
                }
            }
        }
    }

    /// 对一个节点发一次请求（含同一节点上对 408 / 429 / 5xx 的退避重试），把收到的数据写盘。
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)] // 一次请求从发出到写盘的完整处理
    async fn attempt(
        &self,
        job: &Arc<Job>,
        idx: usize,
        ci: usize,
        off: u64,
        end: u64,
        file: &mut tokio::fs::File,
        sink: &Arc<dyn ProgressSink>,
        stop: &CancellationToken,
    ) -> Result<Attempt, CoreError> {
        let c = &job.candidates[ci];
        let mut retries = 0;
        let resp = loop {
            let mut req = StreamRequest::range(&c.url, off, Some(end));
            req.headers.extend(job.headers.iter().cloned());
            let resp = tokio::select! {
                () = stop.cancelled() => return Ok(Attempt::Next),
                r = self.download.open(&req) => r,
            };
            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    let class = classify_transport(&e);
                    if class == FailureClass::Node {
                        self.health.record_node_failure(&c.host());
                    } else {
                        job.lock().excluded.insert(ci);
                    }
                    job.fail(c, class, transport_reason(&e));
                    return Ok(Attempt::Next);
                }
            };
            match status_action(resp.status) {
                StatusAction::Ok => break resp,
                StatusAction::RetrySame if retries < job.cfg.same_node_retries => {
                    retries += 1;
                    let wait = job.cfg.retry_backoff * 2u32.saturating_pow(retries - 1);
                    tokio::select! {
                        () = stop.cancelled() => return Ok(Attempt::Next),
                        () = tokio::time::sleep(wait) => {}
                    }
                }
                StatusAction::RetrySame => {
                    // 原始地址按节点级计入健康度；镜像地址只排除这一个候选（#569，见 `answered_failure`）
                    let class = answered_failure(c.tier);
                    if class == FailureClass::Node {
                        self.health.record_node_failure(&c.host());
                    } else {
                        job.lock().excluded.insert(ci);
                    }
                    job.fail(c, class, format!("http {}", resp.status));
                    return Ok(Attempt::Next);
                }
                StatusAction::Object => {
                    job.lock().excluded.insert(ci);
                    job.fail(c, FailureClass::Object, format!("http {}", resp.status));
                    return Ok(Attempt::Next);
                }
            }
        };
        if let Some(reason) = validate(job, &resp, off, end) {
            job.lock().excluded.insert(ci);
            job.fail(c, FailureClass::Object, reason.to_owned());
            return Ok(Attempt::Next);
        }
        let mut resp = resp;
        let expected = end - off + 1;
        let mut received: u64 = 0;
        let mut buf: Vec<u8> = Vec::with_capacity(job.cfg.write_buffer);
        let mut buf_start = off;
        let outcome = loop {
            let next = tokio::select! {
                () = stop.cancelled() => break Ok(None),
                n = resp.chunk() => n,
            };
            match next {
                Ok(Some(data)) => {
                    let take =
                        usize::try_from((expected - received).min(data.len() as u64)).unwrap_or(0);
                    self.limiter.acquire(take).await;
                    buf.extend_from_slice(&data[..take]);
                    received += take as u64;
                    if buf.len() >= job.cfg.write_buffer || received == expected {
                        flush(job, idx, file, &mut buf, &mut buf_start, sink).await?;
                    }
                    if received == expected {
                        break Ok(Some(true));
                    }
                }
                Ok(None) => break Ok(Some(false)),
                Err(e) => break Err(e),
            }
        };
        flush(job, idx, file, &mut buf, &mut buf_start, sink).await?;
        match outcome {
            Ok(Some(true)) => Ok(Attempt::Done),
            Ok(None) => Ok(Attempt::Next),
            Ok(Some(false)) => {
                // 正文提前结束
                self.health.record_node_failure(&c.host());
                job.fail(c, FailureClass::Node, "short read".into());
                Ok(if received > 0 {
                    Attempt::Progress
                } else {
                    Attempt::Next
                })
            }
            Err(e) => {
                let class = classify_transport(&e);
                if class == FailureClass::Node {
                    self.health.record_node_failure(&c.host());
                }
                job.fail(c, class, transport_reason(&e));
                Ok(if received > 0 {
                    Attempt::Progress
                } else {
                    Attempt::Next
                })
            }
        }
    }
}

/// 选节点：上次成功的节点优先，其余按候选顺序；跳过对象级排除的与本片已经试过的。
fn pick(job: &Job, tried: &HashSet<usize>) -> Option<usize> {
    let sh = job.lock();
    std::iter::once(sh.preferred)
        .chain(0..job.candidates.len())
        .find(|i| !sh.excluded.contains(i) && !tried.contains(i))
}

fn etag_compatible(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

/// 核对响应头；不符时返回原因。
fn validate(
    job: &Job,
    resp: &bili23_api::net::StreamResponse,
    off: u64,
    end: u64,
) -> Option<&'static str> {
    if content_type_rejected(resp.header("content-type")) {
        return Some("content-type");
    }
    if resp.status == 206 {
        let r = resp.header("content-range").and_then(parse_content_range)?;
        if r.start != off || r.end != end || r.total.is_some_and(|t| t != job.size) {
            return Some("range mismatch");
        }
    } else if off != 0 || end + 1 != job.size {
        // 200：节点忽略了 Range，只有恰好请求的是整个文件时才能用
        return Some("range ignored");
    }
    if let Some(expected) = job.etag.as_deref().filter(|e| is_md5(e))
        && let Some(got) = resp.header("etag").map(normalize_etag)
        && is_md5(&got)
        && got != expected
    {
        return Some("etag mismatch");
    }
    None
}

async fn flush(
    job: &Job,
    idx: usize,
    file: &mut tokio::fs::File,
    buf: &mut Vec<u8>,
    at: &mut u64,
    sink: &Arc<dyn ProgressSink>,
) -> Result<(), CoreError> {
    if buf.is_empty() {
        return Ok(());
    }
    let io = |e: std::io::Error| io_error(&e, &job.part);
    file.seek(std::io::SeekFrom::Start(*at)).await.map_err(io)?;
    file.write_all(buf).await.map_err(io)?;
    file.flush().await.map_err(io)?;
    let n = buf.len() as u64;
    *at += n;
    buf.clear();
    job.lock().written[idx] += n;
    let done = job.done.fetch_add(n, Ordering::SeqCst) + n;
    sink.progress(&job.key, done, job.size);
    Ok(())
}

async fn prepare_part(path: &Path, size: u64) -> Result<(), CoreError> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| io_error(&e, dir))?;
    }
    let f = tokio::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .await
        .map_err(|e| io_error(&e, path))?;
    f.set_len(size).await.map_err(|e| io_error(&e, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_and_etags() {
        let p = Path::new("x");
        let e = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(io_error(&e, p).code, ErrorCode::DlDiskFull);
        let e = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(io_error(&e, p).code, ErrorCode::IoPermission);
        let e = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(io_error(&e, p).code, ErrorCode::IoNotFound);
        let e = std::io::Error::other("x");
        assert_eq!(io_error(&e, p).code, ErrorCode::IoOther);
        assert!(etag_compatible(Some("a"), Some("a")));
        assert!(!etag_compatible(Some("a"), Some("b")));
        assert!(etag_compatible(None, Some("b")));
        let err = all_failed("video", &[]);
        assert_eq!(err.code, ErrorCode::DlAllCdnFailed);
        assert!(err.retryable);
    }
}
