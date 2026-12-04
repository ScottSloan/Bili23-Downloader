//! CDN 探测（R6 §2.5 第 4、6 条；对应 2.x `network/download_url.py`，2.x #569 之后的版本）。
//!
//! - **单个候选只发一次 `Range: bytes=0-0` 的 GET**，与下载时的请求同形。不发 HEAD：CDN 对 HEAD 与 GET 的处理并不一致，
//!   2.x #569 实测 upos-sz-mirrorcosov 对 HEAD 回 567、对同一地址的 Range GET 回 206，先 HEAD 会把可用的节点判为失败；
//! - **分层**：原始地址这一层全部出了结论（且都失败）之后，才探测镜像层；窗口不跨层（2.x #569 的"层间闸门"），
//!   免得一个不回包的镜像拖住已经成功的原始地址，也不白发兜底层的请求；
//! - 层内按候选顺序分窗口探测（默认每窗 4 个并发），取窗口内**顺序最靠前**的成功者；窗口内全部失败才看下一窗；
//! - **同节点跳过**：一次探测内，节点不通（节点级失败）时，同一节点上的其余候选都跳过；节点回了错误码或给的
//!   内容不对（对象级失败）时，只跳过同一节点上同一层的候选（改写地址被拒不说明原始地址也不行，2.x #569）；
//! - 判定放宽：200 / 206 且能得到正的文件大小即可；只有明确是 `text/html`、`json` 时才拒绝，Content-Type 缺失不算失败。
//!   节点无视 Range 回 200 时只读响应头，丢弃响应即断开连接，不会读完整个文件。

use std::collections::HashSet;
use std::sync::Arc;

use bili23_api::net::{StreamClient, StreamRequest};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::cdn::{
    Candidate, FailureClass, HostHealth, NodeFailure, StatusAction, Tier, answered_failure,
    classify_transport, content_type_rejected, status_action, transport_reason,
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

/// 一次探测失败：类别、原因，以及节点是否回了 HTTP 响应（回了响应说明节点是通的）。
struct Failed {
    class: FailureClass,
    reason: String,
    answered: bool,
}

type InnerResult = Result<(u64, Option<String>), Failed>;

async fn probe_inner(
    client: &StreamClient,
    url: &str,
    headers: &[(String, String)],
) -> InnerResult {
    let mut req = StreamRequest::range(url, 0, Some(0));
    req.headers.extend(headers.iter().cloned());
    let resp = client.open(&req).await.map_err(|e| Failed {
        class: classify_transport(&e),
        reason: transport_reason(&e),
        answered: false,
    })?;
    let rejected = |class, reason: String| Failed {
        class,
        reason,
        answered: true,
    };
    match status_action(resp.status) {
        StatusAction::Ok => {}
        StatusAction::RetrySame => {
            return Err(rejected(
                FailureClass::Node,
                format!("http {}", resp.status),
            ));
        }
        StatusAction::Object => {
            return Err(rejected(
                FailureClass::Object,
                format!("http {}", resp.status),
            ));
        }
    }
    if content_type_rejected(resp.header("content-type")) {
        return Err(rejected(FailureClass::Object, "content-type".into()));
    }
    let size = if resp.status == 206 {
        resp.header("content-range")
            .and_then(parse_content_range)
            .and_then(|r| r.total)
    } else {
        // 无视 Range 的节点回 200 与整个文件的长度
        resp.header("content-length")
            .and_then(|v| v.trim().parse().ok())
    }
    .filter(|n| *n > 0)
    .ok_or_else(|| rejected(FailureClass::Object, "size invalid".to_owned()))?;
    let etag = resp
        .header("etag")
        .map(normalize_etag)
        .filter(|e| !e.is_empty());
    Ok((size, etag))
}

/// 探测一个地址（一次 `Range: bytes=0-0` 的 GET）。
///
/// # Errors
///
/// 不可用时返回失败类别与简短原因（例如 `http 403`、`size invalid`）。这里不区分原始地址与镜像地址：
/// 408 / 429 / 5xx 一律报节点级，[`probe`] 再按候选所在的层调整（[`answered_failure`]）。
pub async fn probe_one(
    client: &StreamClient,
    url: &str,
    headers: &[(String, String)],
) -> ProbeResult {
    probe_inner(client, url, headers)
        .await
        .map_err(|f| (f.class, f.reason))
}

/// 分层、分窗口探测候选列表。节点级失败计入健康度，成功者解除冷却。
///
/// `candidates` 应当按层排好（原始地址在前，见 [`HostHealth::order`]）；相邻的同层候选算作一层。
pub async fn probe(
    client: &StreamClient,
    candidates: &[Candidate],
    headers: &[(String, String)],
    health: &HostHealth,
    window: usize,
    cancel: &CancellationToken,
) -> ProbeOutcome {
    let window = window.max(1);
    let mut failures = Vec::new();
    // 本次探测中已经失败的（节点, 层）：同一节点上同一层的其余候选不再请求
    let mut skip: HashSet<(String, Tier)> = HashSet::new();
    let headers: Arc<[(String, String)]> = headers.into();
    let mut layer_start = 0;
    while layer_start < candidates.len() {
        let tier = candidates[layer_start].tier;
        let layer_end = candidates[layer_start..]
            .iter()
            .position(|c| c.tier != tier)
            .map_or(candidates.len(), |n| layer_start + n);
        let mut next = layer_start;
        while next < layer_end {
            let mut batch: Vec<usize> = Vec::with_capacity(window);
            while batch.len() < window && next < layer_end {
                let c = &candidates[next];
                if !skip.contains(&(c.host(), c.tier)) {
                    batch.push(next);
                }
                next += 1;
            }
            if batch.is_empty() {
                break;
            }
            let mut set = JoinSet::new();
            for (j, &i) in batch.iter().enumerate() {
                let client = client.clone();
                let url = candidates[i].url.clone();
                let headers = headers.clone();
                set.spawn(async move { (j, probe_inner(&client, &url, &headers).await) });
            }
            let mut results: Vec<Option<InnerResult>> = (0..batch.len()).map(|_| None).collect();
            loop {
                tokio::select! {
                    () = cancel.cancelled() => {
                        set.abort_all();
                        return ProbeOutcome::Cancelled;
                    }
                    joined = set.join_next() => match joined {
                        Some(Ok((j, r))) => results[j] = Some(r),
                        Some(Err(_)) => {}
                        None => break,
                    }
                }
            }
            let mut found = None;
            for (j, r) in results.into_iter().enumerate() {
                let index = batch[j];
                let c = &candidates[index];
                let host = c.host();
                match r {
                    Some(Ok((size, etag))) => {
                        health.record_success(&host);
                        if found.is_none() {
                            found = Some(ProbeOk { index, size, etag });
                        }
                    }
                    Some(Err(f)) => {
                        let class = if f.answered && f.class == FailureClass::Node {
                            answered_failure(c.tier)
                        } else {
                            f.class
                        };
                        if class == FailureClass::Node {
                            health.record_node_failure(&host);
                        }
                        if f.answered {
                            skip.insert((host.clone(), c.tier));
                        } else if class == FailureClass::Node {
                            // 节点不通：两层都不必再试
                            skip.insert((host.clone(), Tier::Original));
                            skip.insert((host.clone(), Tier::Mirror));
                        }
                        failures.push(NodeFailure {
                            host,
                            tier: c.tier,
                            class,
                            reason: f.reason,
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
        layer_start = layer_end;
    }
    ProbeOutcome::AllFailed(failures)
}
