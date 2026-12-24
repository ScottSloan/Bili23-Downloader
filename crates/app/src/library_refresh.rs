//! 刷新元数据（`library.refresh`；P6 清单第 5 项）。
//!
//! - 同一稿件、同一季只请求一次；一次请求带回的其他条目（同一季的各集）一并更新；
//! - 请求之间按 `parse.batch_interval_ms` 间隔，与批量解析相同；
//! - 触发风控立即停下；连续几次连不上网络也停下。每完成一次请求就写回，停下、取消时已经完成的保留；
//! - 只有第一个请求算用户的手动操作（ADR-006"风控的作用范围"）：暂停期间照常发出，成功后解除暂停。
//!   之后的都是自动请求，别处触发了风控时不再发出，也不解除暂停；
//! - 某个 NFO、JSON 写不进去时记进报告，继续其余的；磁盘已满时停下；
//! - 稿件失效等取不到的，保留原有信息；
//! - 磁盘上只重写本程序写出、之后没有改过的 NFO 与 JSON。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use bili23_domain::{
    CheckScope, CoreError, ErrorCode, FileRole, OperationId, RefreshProblem, RefreshReport,
};
use bili23_library::metadata::{Answer, MetadataProvider, RefreshItem};
use bili23_library::works::MetaPatch;
use tokio_util::sync::CancellationToken;

use crate::App;
use crate::bilibili_metadata::Bilibili;
use crate::parse_ops::is_risk;

/// 报告中最多列出多少条。
const LIST_MAX: usize = 200;

/// 连续多少次连不上网络就停下。
const NETWORK_FAILURES: u32 = 3;

const fn is_network(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::NetTimeout
            | ErrorCode::NetConnect
            | ErrorCode::NetDns
            | ErrorCode::NetTls
            | ErrorCode::NetProxyConnect
            | ErrorCode::NetProxyAuth
            | ErrorCode::NetProxyTunnel
    )
}

/// 别处触发了风控，自动请求暂停中。
fn paused() -> CoreError {
    CoreError::new(ErrorCode::Risk412, "refresh paused by risk control")
}

/// 一次刷新的过程。
struct Refresh {
    app: App,
    provider: Arc<dyn MetadataProvider>,
    report: RefreshReport,
    /// 已经处理过的文件：`tvshow.nfo` 由整季共用
    handled: BTreeSet<i64>,
}

impl Refresh {
    fn problem(&mut self, item: &RefreshItem, error: CoreError) {
        self.report.failed += 1;
        if self.report.problems.len() < LIST_MAX {
            self.report.problems.push(RefreshProblem {
                item_id: item.item_id,
                title: item.title.clone(),
                error,
            });
        }
    }

    /// 写回一次请求覆盖的条目。返回 `Err` 表示应当停下。
    async fn apply(
        &mut self,
        op: OperationId,
        answer: &dyn Answer,
        items: &[RefreshItem],
    ) -> Result<(), CoreError> {
        let mut patches = Vec::new();
        let mut updated = Vec::new();
        for item in items {
            match answer.get(item) {
                Some(f) => {
                    patches.push(MetaPatch {
                        item_id: item.item_id,
                        title: f.title,
                        meta: f.meta,
                        groups: f.groups,
                    });
                    updated.push(item);
                }
                None => self.problem(
                    item,
                    CoreError::new(ErrorCode::ResNotFound, "not in the response"),
                ),
            }
        }
        let library = self.app.inner.library.clone();
        let changes = library.backfill_meta(patches).await?;
        self.report.refreshed += u32::try_from(changes.items.len()).unwrap_or(u32::MAX);
        self.app.publish_library_changes(Some(op), &changes);

        let mut jobs = Vec::new();
        let mut unavailable = None;
        for item in updated {
            let docs: Vec<_> = item
                .documents
                .iter()
                .filter(|d| !self.handled.contains(&d.file_id))
                .collect();
            if docs.is_empty() || unavailable.is_some() {
                continue;
            }
            // 取标签也是一次请求
            if self.app.risk_paused() {
                unavailable = Some(paused());
                continue;
            }
            let rendered = match answer.render(item).await {
                Ok(r) => r,
                // 取不到标签时不动磁盘上的文件：写进去会丢掉原有的标签
                Err(e) => {
                    unavailable = Some(e);
                    continue;
                }
            };
            for d in docs {
                if let Some(text) = rendered.get(&d.role) {
                    self.handled.insert(d.file_id);
                    jobs.push((d.clone(), text.clone()));
                } else if d.role != FileRole::TvshowNfo {
                    self.handled.insert(d.file_id);
                }
            }
        }
        if !jobs.is_empty() {
            let (done, changes) = library.rewrite_documents(jobs).await?;
            self.report.files_written += done.written;
            for p in done.skipped {
                if self.report.files_skipped.len() < LIST_MAX {
                    self.report
                        .files_skipped
                        .push(p.to_string_lossy().into_owned());
                }
            }
            let room = LIST_MAX.saturating_sub(self.report.files_failed.len());
            self.report
                .files_failed
                .extend(done.failed.into_iter().take(room));
            self.app.publish_library_changes(Some(op), &changes);
            if let Some(e) = done.stopped {
                return Err(e);
            }
        }
        match unavailable {
            Some(e) if is_risk(e.code) => Err(e),
            Some(e) => {
                tracing::warn!(code = %e.code, "tags unavailable; NFO and JSON left as they are");
                Ok(())
            }
            None => Ok(()),
        }
    }

    async fn run(
        mut self,
        op: OperationId,
        items: Vec<RefreshItem>,
        interval: Duration,
        cancel: &CancellationToken,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> RefreshReport {
        let total = items.len() as u64;
        self.report.total = u32::try_from(items.len()).unwrap_or(u32::MAX);
        progress(0, total);
        // 按请求分组，保持条目原来的先后
        let mut order = Vec::new();
        let mut units: HashMap<String, Vec<RefreshItem>> = HashMap::new();
        let mut unit_of = BTreeMap::new();
        for item in items {
            match self.provider.unit(&item) {
                Ok(u) => {
                    if let Some(k) = &item.key {
                        unit_of.insert(k.clone(), u.clone());
                    }
                    let list = units.entry(u.clone()).or_default();
                    if list.is_empty() {
                        order.push(u);
                    }
                    list.push(item);
                }
                Err(e) => self.problem(&item, e),
            }
        }
        let mut done = u64::from(self.report.failed);
        progress(done, total);
        let mut offline = 0;
        let mut first = true;
        for unit in order {
            // 前面的请求已经把这一组带回来了
            let Some(mut list) = units.remove(&unit) else {
                continue;
            };
            if !first {
                tokio::select! {
                    () = cancel.cancelled() => {}
                    () = tokio::time::sleep(interval) => {}
                }
            }
            if cancel.is_cancelled() {
                break;
            }
            let manual = std::mem::replace(&mut first, false);
            if !manual && self.app.risk_paused() {
                self.report.stopped = Some(paused());
                break;
            }
            let fetched = tokio::select! {
                () = cancel.cancelled() => break,
                r = self.provider.fetch(list[0].clone()) => r,
            };
            match fetched {
                Ok(answer) => {
                    offline = 0;
                    if manual && self.app.risk_paused() {
                        self.app.clear_risk();
                        self.app.apply_hold();
                    }
                    for k in answer.keys() {
                        if let Some(u) = unit_of.get(&k)
                            && let Some(more) = units.remove(u)
                        {
                            list.extend(more);
                        }
                    }
                    done += list.len() as u64;
                    if let Err(e) = self.apply(op, &*answer, &list).await {
                        self.report.stopped = Some(e);
                        progress(done, total);
                        break;
                    }
                }
                Err(e) if is_risk(e.code) => {
                    self.report.stopped = Some(e);
                    break;
                }
                Err(e) => {
                    offline = if is_network(e.code) { offline + 1 } else { 0 };
                    done += list.len() as u64;
                    for item in &list {
                        self.problem(item, e.clone());
                    }
                    if offline >= NETWORK_FAILURES {
                        self.report.stopped = Some(e);
                        progress(done, total);
                        break;
                    }
                }
            }
            progress(done, total);
        }
        self.report.cancelled = cancel.is_cancelled();
        self.report
    }
}

impl App {
    /// 刷新元数据（`library.refresh`，长操作）：标题、封面、简介、UP 主、分组，以及磁盘上由本程序写出、
    /// 没有改过的 NFO 与 JSON。不改视频与文件名，也不新增文件。结果是 [`RefreshReport`]。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn library_refresh(&self, scope: CheckScope) -> Result<OperationId, CoreError> {
        self.acquire_engine()?;
        let cfg = self.config();
        let interval = Duration::from_millis(cfg.parse.batch_interval_ms);
        let refresh = Refresh {
            app: self.clone(),
            provider: Arc::new(Bilibili {
                api: self.inner.api.clone(),
                tz: crate::pipeline::time_zone(&cfg.naming.timezone),
            }),
            report: RefreshReport::default(),
            handled: BTreeSet::new(),
        };
        Ok(
            self.library_op_with_id(move |op, lib, cancel, progress| async move {
                let items = lib.refresh_items(scope).await?;
                let report = refresh.run(op, items, interval, &cancel, &*progress).await;
                Ok((
                    serde_json::to_value(report).unwrap_or_default(),
                    bili23_library::Changes::default(),
                ))
            }),
        )
    }
}
