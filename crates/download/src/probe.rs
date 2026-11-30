//! CDN 探测（R6 §2.5 第 4、6 条；对应 2.x `network/download_url.py:88-229`）。
//!
//! 按候选顺序分窗口探测（默认每窗 4 个并发），取窗口内**顺序最靠前**的成功者；窗口内全部失败才看下一窗。
//! 单个候选：先 HEAD；405 或拿不到大小时改用 `Range: bytes=0-0` 的 GET。
//! 判定放宽：200 / 206 且能得到正的文件大小即可；只有明确是 `text/html`、`json` 时才拒绝，Content-Type 缺失不算失败。

use std::sync::Arc;

use bili23_api::net::{StreamClient, StreamRequest};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::cdn::{
    Candidate, FailureClass, HostHealth, NodeFailure, StatusAction, classify_transport,
    content_type_rejected, status_action, transport_reason,
};
use crate::integrity::{normalize_etag, parse_content_range};

/// 探测成功的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeOk {
    /// 胜出的候选在输入列表中的下标
    pub index: usize,
    /// 文件大小
    pub size: u64,
    /// 规范化后的 `ETag`
    pub etag: Option<String>,
}

/// 探测的结果：成功时附带这一轮记录到的失败（诊断用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// 找到可用的候选
    Found(ProbeOk, Vec<NodeFailure>),
    /// 全部失败
    AllFailed(Vec<NodeFailure>),
    /// 被取消
    Cancelled,
}

type ProbeResult = Result<(u64, Option<String>), (FailureClass, String)>;

/// 探测一个地址。
///
/// # Errors
///
/// 不可用时返回失败类别与简短原因（例如 `http 403`、`size invalid`）。
pub async fn probe_one(
    client: &StreamClient,
    url: &str,
    headers: &[(String, String)],
) -> ProbeResult {
    let with_headers = |mut r: StreamRequest| {
        r.headers.extend(headers.iter().cloned());
        r
    };
    let head = client
        .open(&with_headers(StreamRequest::head(url)))
        .await
        .map_err(|e| (classify_transport(&e), transport_reason(&e)))?;
    let head_size = head
        .header("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n > 0);
    let use_get = head.status == 405
        || (status_action(head.status) == StatusAction::Ok && head_size.is_none());
    let resp = if use_get {
        client
            .open(&with_headers(StreamRequest::range(url, 0, Some(0))))
            .await
            .map_err(|e| (classify_transport(&e), transport_reason(&e)))?
    } else {
        head
    };
    match status_action(resp.status) {
        StatusAction::Ok => {}
        StatusAction::RetrySame => {
            return Err((FailureClass::Node, format!("http {}", resp.status)));
        }
        StatusAction::Object => {
            return Err((FailureClass::Object, format!("http {}", resp.status)));
        }
    }
    if content_type_rejected(resp.header("content-type")) {
        return Err((FailureClass::Object, "content-type".into()));
    }
    let size = if resp.status == 206 {
        resp.header("content-range")
            .and_then(parse_content_range)
            .and_then(|r| r.total)
    } else {
        resp.header("content-length")
            .and_then(|v| v.trim().parse().ok())
    }
    .filter(|n| *n > 0)
    .ok_or((FailureClass::Object, "size invalid".to_owned()))?;
    let etag = resp
        .header("etag")
        .map(normalize_etag)
        .filter(|e| !e.is_empty());
    Ok((size, etag))
}

/// 分窗口探测候选列表。节点级失败计入健康度，成功者解除冷却。
pub async fn probe(
    client: &StreamClient,
    candidates: &[Candidate],
    headers: &[(String, String)],
    health: &HostHealth,
    window: usize,
    cancel: &CancellationToken,
) -> ProbeOutcome {
    let mut failures = Vec::new();
    let headers: Arc<[(String, String)]> = headers.into();
    for (w, batch) in candidates.chunks(window.max(1)).enumerate() {
        let mut set = JoinSet::new();
        for (j, c) in batch.iter().enumerate() {
            let client = client.clone();
            let url = c.url.clone();
            let headers = headers.clone();
            set.spawn(async move { (j, probe_one(&client, &url, &headers).await) });
        }
        let mut results: Vec<Option<ProbeResult>> = vec![None; batch.len()];
        loop {
            tokio::select! {
                () = cancel.cancelled() => {
                    set.abort_all();
                    return ProbeOutcome::Cancelled;
                }
                next = set.join_next() => match next {
                    Some(Ok((j, r))) => results[j] = Some(r),
                    Some(Err(_)) => {}
                    None => break,
                }
            }
        }
        let mut found = None;
        for (j, r) in results.into_iter().enumerate() {
            let c = &batch[j];
            let host = c.host();
            match r {
                Some(Ok((size, etag))) => {
                    health.record_success(&host);
                    if found.is_none() {
                        found = Some(ProbeOk {
                            index: w * window.max(1) + j,
                            size,
                            etag,
                        });
                    }
                }
                Some(Err((class, reason))) => {
                    if class == FailureClass::Node {
                        health.record_node_failure(&host);
                    }
                    failures.push(NodeFailure {
                        host,
                        tier: c.tier,
                        class,
                        reason,
                    });
                }
                None => failures.push(NodeFailure {
                    host,
                    tier: c.tier,
                    class: FailureClass::Inconclusive,
                    reason: "aborted".into(),
                }),
            }
        }
        if let Some(ok) = found {
            return ProbeOutcome::Found(ok, failures);
        }
    }
    ProbeOutcome::AllFailed(failures)
}
