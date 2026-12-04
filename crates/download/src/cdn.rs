//! CDN 候选、失败分类与节点健康度（#486；R6 §2.5 第 1、3 条；P3 清单 Q5）。
//!
//! - **候选**由 `bili23-api` 的 CDN 表生成（过滤黑名单、用镜像表改写），分两层：B 站下发的原始地址在前，
//!   镜像改写的地址兜底（2.x #569 起同样默认信任 B 站按出口地区分配的节点，不再区分地区，有意差异 D22）；
//! - **失败分三类**：节点级（DNS / 连接 / TLS / 超时 / 代理，原始地址的 408 / 429 / 5xx）、对象级（403 / 404 / 410 /
//!   416、大小无效、区间或内容不符、HTML 劫持页，以及镜像地址收到的任何错误状态码）、无结论。**只有节点级失败计入
//!   健康度**；对象级失败只在当前文件内跳过该候选。镜像地址是改写过主机的签名地址，节点回了错误码只说明它不收这条
//!   改写的地址，不说明节点有问题（2.x #569，见 [`answered_failure`]）；
//! - **健康度**：连续 2 次节点级失败后冷却 180 秒。冷却只降低优先级（排到所在层的末尾），不剔除。
//!   健康度只放在内存中，进程内各任务共享。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bili23_api::net::{TransportError, TransportErrorKind};
use serde::{Deserialize, Serialize};

/// 候选所在的层。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// 接口下发的原始地址（过滤后）
    Original,
    /// 用镜像表改写主机后的地址（兜底层）
    Mirror,
}

/// 一个候选地址。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// 完整地址（含鉴权参数，不写进日志与错误）
    pub url: String,
    /// 所在层
    pub tier: Tier,
}

impl Candidate {
    /// 新建。
    pub fn new(url: impl Into<String>, tier: Tier) -> Self {
        Self {
            url: url.into(),
            tier,
        }
    }

    /// `host[:port]`（健康度的键，也是诊断中唯一出现的地址部分）。
    pub fn host(&self) -> String {
        host_of(&self.url)
    }
}

/// 从地址中取出 `host[:port]`，不含用户信息、路径与查询串。
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, h)| h)
        .to_ascii_lowercase()
}

/// 失败的类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// 节点级：节点本身不通，计入健康度
    Node,
    /// 对象级：节点通，但这个文件在它上面不可用
    Object,
    /// 无结论（被取消等）
    Inconclusive,
}

/// 一次失败的诊断记录（不含完整地址）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeFailure {
    /// `host[:port]`
    pub host: String,
    /// 所在层
    pub tier: Tier,
    /// 类别
    pub class: FailureClass,
    /// 原因（例如 `http 403`、`timeout`、`range mismatch`）
    pub reason: String,
}

/// 传输层错误的类别。
pub fn classify_transport(e: &TransportError) -> FailureClass {
    match e.kind {
        TransportErrorKind::RedirectBlocked => FailureClass::Object,
        _ => FailureClass::Node,
    }
}

/// 传输层错误的简短原因。
pub fn transport_reason(e: &TransportError) -> String {
    let k = match e.kind {
        TransportErrorKind::Timeout => "timeout",
        TransportErrorKind::Connect => "connect",
        TransportErrorKind::Dns => "dns",
        TransportErrorKind::Tls => "tls",
        TransportErrorKind::ProxyConnect => "proxy_connect",
        TransportErrorKind::ProxyAuth => "proxy_auth",
        TransportErrorKind::ProxyTunnel => "proxy_tunnel",
        TransportErrorKind::RedirectBlocked => "redirect_blocked",
        TransportErrorKind::Decode => "decode",
        TransportErrorKind::Other => "other",
    };
    k.to_owned()
}

/// HTTP 状态码对应的处理：可以在同一节点上重试的（408 / 429 / 5xx）、对象级的，或者正常。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    /// 2xx
    Ok,
    /// 稍后在同一节点重试，多次仍失败按节点级处理
    RetrySame,
    /// 对象级失败
    Object,
}

/// 按状态码分类（2.x `ChunkWorker.retryable_status_codes`）。
pub fn status_action(status: u16) -> StatusAction {
    match status {
        200..=299 => StatusAction::Ok,
        408 | 429 | 500..=599 => StatusAction::RetrySame,
        _ => StatusAction::Object,
    }
}

/// 节点回了 HTTP 错误码（408 / 429 / 5xx）时的类别：原始地址按节点级（计入健康度）；镜像地址按对象级，
/// 只排除这一个候选。2.x #569：upos-sz-mirrorcosov 对 HEAD 回 567、对 GET 回 206，改写到它的地址被拒，
/// 也不能连带让节点进入冷却，否则同节点上可用的原始地址会被挪到末尾。
pub fn answered_failure(tier: Tier) -> FailureClass {
    match tier {
        Tier::Original => FailureClass::Node,
        Tier::Mirror => FailureClass::Object,
    }
}

/// Content-Type 是否明确表示"不是媒体数据"（R6 §2.5 第 4 条：缺失不算失败）。
pub fn content_type_rejected(ct: Option<&str>) -> bool {
    ct.is_some_and(|c| {
        let c = c.to_ascii_lowercase();
        c.contains("text/html") || c.contains("json")
    })
}

#[derive(Debug, Clone, Copy, Default)]
struct HostState {
    consecutive: u32,
    cooldown_until: Option<Instant>,
}

type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

/// 节点健康度（进程内共享）。
pub struct HostHealth {
    hosts: Mutex<HashMap<String, HostState>>,
    threshold: u32,
    cooldown: Duration,
    clock: Clock,
}

impl std::fmt::Debug for HostHealth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostHealth")
            .field("threshold", &self.threshold)
            .field("cooldown", &self.cooldown)
            .finish_non_exhaustive()
    }
}

impl Default for HostHealth {
    fn default() -> Self {
        Self::new(2, Duration::from_secs(180))
    }
}

impl HostHealth {
    /// 新建：连续 `threshold` 次节点级失败后冷却 `cooldown`。
    pub fn new(threshold: u32, cooldown: Duration) -> Self {
        Self {
            hosts: Mutex::new(HashMap::new()),
            threshold: threshold.max(1),
            cooldown,
            clock: Arc::new(Instant::now),
        }
    }

    /// 替换时钟（测试用）。
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, HostState>> {
        self.hosts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 记一次成功：连续失败计数清零、解除冷却。
    pub fn record_success(&self, host: &str) {
        self.lock().remove(host);
    }

    /// 记一次节点级失败（对象级失败不要调用它）。
    pub fn record_node_failure(&self, host: &str) {
        let now = (self.clock)();
        let mut hosts = self.lock();
        let st = hosts.entry(host.to_owned()).or_default();
        st.consecutive += 1;
        if st.consecutive >= self.threshold {
            st.cooldown_until = Some(now + self.cooldown);
        }
    }

    /// 是否在冷却中。
    pub fn is_cooling(&self, host: &str) -> bool {
        let now = (self.clock)();
        self.lock()
            .get(host)
            .and_then(|s| s.cooldown_until)
            .is_some_and(|until| until > now)
    }

    /// 排序：层的顺序不变；每层内冷却中的候选移到该层末尾，其余保持原有顺序。
    pub fn order(&self, candidates: &[Candidate]) -> Vec<Candidate> {
        let mut out: Vec<(usize, Candidate)> = candidates.iter().cloned().enumerate().collect();
        out.sort_by_key(|(i, c)| (c.tier, self.is_cooling(&c.host()), *i));
        out.into_iter().map(|(_, c)| c).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_classification() {
        assert_eq!(
            host_of("https://User:pw@Upos-SZ.example.com:8443/a/b?x=1"),
            "upos-sz.example.com:8443"
        );
        assert_eq!(host_of("http://127.0.0.1:5000?q"), "127.0.0.1:5000");
        assert_eq!(host_of("no-scheme.example/x"), "no-scheme.example");
        assert_eq!(status_action(206), StatusAction::Ok);
        assert_eq!(status_action(503), StatusAction::RetrySame);
        assert_eq!(status_action(429), StatusAction::RetrySame);
        assert_eq!(status_action(403), StatusAction::Object);
        assert_eq!(status_action(416), StatusAction::Object);
        assert!(content_type_rejected(Some("text/html; charset=utf-8")));
        assert!(content_type_rejected(Some("application/json")));
        assert!(!content_type_rejected(Some("video/mp4")));
        assert!(!content_type_rejected(None));
        let e = TransportError::new(TransportErrorKind::RedirectBlocked, false, "x");
        assert_eq!(classify_transport(&e), FailureClass::Object);
        let e = TransportError::new(TransportErrorKind::Timeout, true, "x");
        assert_eq!(classify_transport(&e), FailureClass::Node);
        assert_eq!(transport_reason(&e), "timeout");
        assert_eq!(answered_failure(Tier::Original), FailureClass::Node);
        assert_eq!(answered_failure(Tier::Mirror), FailureClass::Object);
    }

    #[test]
    fn cooldown_reorders_within_tier() {
        let now = Arc::new(Mutex::new(Instant::now()));
        let n2 = now.clone();
        let h = HostHealth::default().with_clock(move || *n2.lock().unwrap());
        let c = |u: &str, t| Candidate::new(format!("https://{u}/f"), t);
        let list = vec![
            c("a", Tier::Original),
            c("b", Tier::Mirror),
            c("c", Tier::Mirror),
            c("e", Tier::Original),
        ];
        h.record_node_failure("b");
        assert!(!h.is_cooling("b"));
        h.record_node_failure("b");
        assert!(h.is_cooling("b"));
        let hosts: Vec<String> = h.order(&list).iter().map(Candidate::host).collect();
        // 层的顺序不变（原始地址 e 仍在镜像之前），冷却中的 b 只挪到本层末尾
        assert_eq!(hosts, ["a", "e", "c", "b"]);
        // 冷却到期后恢复原有顺序
        *now.lock().unwrap() += Duration::from_secs(181);
        assert!(!h.is_cooling("b"));
        let hosts: Vec<String> = h.order(&list).iter().map(Candidate::host).collect();
        assert_eq!(hosts, ["a", "e", "b", "c"]);
        h.record_success("b");
        h.record_node_failure("b");
        assert!(!h.is_cooling("b"));
        assert!(format!("{h:?}").contains("HostHealth"));
    }
}
