//! 通知收件箱（`notice.pending / dismiss`，ADR-006 §2、§4）。
//!
//! - sticky 通知留在收件箱中，前端启动、重连时用 [`App::notices_pending`] 取回，不会漏掉；
//! - 同一个 `group_key` 的通知合并成一条，累加次数；
//! - 原因消除时由 core 撤回（风控暂停解除、FFmpeg 重新可用），用户也可以自己关闭；两种情况都发 `notice.dismissed`。
//!
//! 收件箱只在内存中：通知说的都是当前运行中的状况，下次启动会重新检查。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use bili23_domain::{CoreError, ErrorCode, EventKind, Notice, NoticeId, NoticeSeverity, Scope};
use serde_json::{Map, Value, json};

use crate::{App, Inner, ids};

/// 收件箱的容量，超出时丢掉最早的。
const CAPACITY: usize = 50;

/// 风控暂停。
pub(crate) const GROUP_RISK: &str = "risk";
/// 媒体库备份失败。
pub(crate) const GROUP_LIBRARY_BACKUP: &str = "library_backup";
/// 找不到 FFmpeg。
const GROUP_FFMPEG: &str = "ffmpeg";
/// 默认保存位置不可用。
const GROUP_OUTPUT_DIR: &str = "output_dir";

/// 收件箱（最新的在最后）。
#[derive(Debug, Default)]
pub(crate) struct Inbox(Mutex<VecDeque<Notice>>);

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, VecDeque<Notice>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 放入一条 sticky 通知；已有同组的通知时合并。返回合并后的通知。
    fn push(&self, mut n: Notice) -> Notice {
        let mut q = self.lock();
        if n.group_key.is_some()
            && let Some(i) = q.iter().position(|x| x.group_key == n.group_key)
            && let Some(old) = q.remove(i)
        {
            n.notice_id = old.notice_id;
            n.count = old.count.saturating_add(1);
        }
        if q.len() == CAPACITY {
            q.pop_front();
        }
        q.push_back(n.clone());
        n
    }

    /// 移除符合条件的通知，返回它们的 ID。
    fn remove(&self, hit: impl Fn(&Notice) -> bool) -> Vec<NoticeId> {
        let mut gone = Vec::new();
        self.lock().retain(|n| {
            let hit = hit(n);
            if hit {
                gone.push(n.notice_id);
            }
            !hit
        });
        gone
    }
}

impl Inner {
    /// 发布一条通知：sticky 的先进收件箱，再发 `notice` 事件。
    pub(crate) fn notify(
        &self,
        severity: NoticeSeverity,
        code: ErrorCode,
        context: Map<String, Value>,
        scope: Scope,
        sticky_group: Option<&str>,
    ) {
        let mut n = Notice {
            notice_id: ids::notice(),
            severity,
            code,
            context,
            scope,
            group_key: sticky_group.map(str::to_owned),
            count: 1,
            at_ms: jiff::Timestamp::now().as_millisecond(),
            sticky: sticky_group.is_some(),
        };
        if n.sticky {
            n = self.notices.push(n);
        }
        self.events
            .publish(scope, EventKind::Notice, serde_json::json!(n));
    }

    /// 原因已经消除：撤回这一组通知。
    pub(crate) fn withdraw(&self, group: &str) {
        let gone = self
            .notices
            .remove(|n| n.group_key.as_deref() == Some(group));
        self.publish_dismissed(&gone);
    }

    fn publish_dismissed(&self, gone: &[NoticeId]) {
        if !gone.is_empty() {
            self.events.publish(
                Scope::default(),
                EventKind::NoticeDismissed,
                json!({"notice_ids": gone}),
            );
        }
    }
}

/// 默认保存位置是否可用。目录还不存在时，只要已存在的最近一级上级是目录就算可用（下载时会建）；不在这里建目录。
fn output_dir_usable(dir: &Path) -> Result<(), CoreError> {
    if dir.is_dir() {
        crate::system_ops::dir_writable(dir)
    } else if std::path::absolute(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .ancestors()
        .find(|p| p.exists())
        .is_some_and(Path::is_dir)
    {
        Ok(())
    } else {
        Err(CoreError::new(
            ErrorCode::IoNotFound,
            "output dir cannot be created: no existing parent directory",
        )
        .with("path", dir.to_string_lossy().into_owned()))
    }
}

impl App {
    /// `notice.pending`：还没有处理的 sticky 通知，最新的在前。
    pub fn notices_pending(&self) -> Vec<Notice> {
        self.inner.notices.lock().iter().rev().cloned().collect()
    }

    /// `notice.dismiss`：关闭通知。已经不在收件箱中的 ID 忽略。
    pub fn notices_dismiss(&self, ids: &[NoticeId]) {
        let gone = self.inner.notices.remove(|n| ids.contains(&n.notice_id));
        self.inner.publish_dismissed(&gone);
    }

    /// 清除风控暂停，并撤回对应的通知。
    pub(crate) fn clear_risk(&self) {
        self.inner.risk_paused.store(false, Ordering::SeqCst);
        self.inner.withdraw(GROUP_RISK);
    }

    /// 检查下载所需的环境：FFmpeg、默认保存位置。有问题时发 sticky 通知，恢复正常时撤回（R2 §2.1.2：
    /// 2.x 主窗口启动时的两条提示）。长期运行的宿主在启动后调用一次，之后修改相关配置时会自动再查对应的一项。
    pub async fn check_environment(&self) {
        self.inner.environment_checked.store(true, Ordering::SeqCst);
        self.check_ffmpeg().await;
        self.check_output_dir().await;
    }

    /// 修改了与环境检查有关的配置之后再查对应的一项（`None` 是整份重置）；宿主没有启用环境检查（CLI）时什么也不做。
    pub(crate) async fn recheck_environment(&self, key: Option<&str>) {
        if !self.inner.environment_checked.load(Ordering::SeqCst) {
            return;
        }
        if key.is_none_or(|k| k.starts_with("postprocess.ffmpeg_")) {
            self.check_ffmpeg().await;
        }
        if key.is_none_or(|k| k == "download.default_dir") {
            self.check_output_dir().await;
        }
    }

    async fn check_ffmpeg(&self) {
        let app = self.clone();
        if let Ok(r) = tokio::task::spawn_blocking(move || app.ffmpeg()).await {
            self.report(GROUP_FFMPEG, r.map(|_| ()));
        }
    }

    async fn check_output_dir(&self) {
        let dir: Option<PathBuf> = self.default_output_dir();
        let check = move || dir.map_or(Ok(()), |d| output_dir_usable(&d));
        if let Ok(r) = tokio::task::spawn_blocking(check).await {
            self.report(
                GROUP_OUTPUT_DIR,
                r.map_err(|e| e.with("field", "output_dir")),
            );
        }
    }

    /// 环境问题是持续的状态，不是反复发生的事件：结果与收件箱中的一致时什么也不做，不累加次数。
    fn report(&self, group: &str, r: Result<(), CoreError>) {
        let Err(e) = r else {
            return self.inner.withdraw(group);
        };
        let known = self.inner.notices.lock().iter().any(|n| {
            n.group_key.as_deref() == Some(group) && n.code == e.code && n.context == e.context
        });
        if known {
            return;
        }
        // 问题变了（例如换了另一个不可用的目录）：换成新的一条
        self.inner.withdraw(group);
        tracing::warn!(group, code = %e.code, dev_message = %e.dev_message, "environment check failed");
        self.inner.notify(
            NoticeSeverity::Error,
            e.code,
            e.context,
            Scope::default(),
            Some(group),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(group: Option<&str>) -> Notice {
        Notice {
            notice_id: ids::notice(),
            severity: NoticeSeverity::Warning,
            code: ErrorCode::IoOther,
            context: Map::new(),
            scope: Scope::default(),
            group_key: group.map(str::to_owned),
            count: 1,
            at_ms: 0,
            sticky: true,
        }
    }

    #[test]
    fn merges_same_group_and_drops_oldest() {
        let b = Inbox::default();
        let first = b.push(notice(Some("a")));
        b.push(notice(Some("b")));
        let again = b.push(notice(Some("a")));
        assert_eq!((again.notice_id, again.count), (first.notice_id, 2));
        assert_eq!(b.lock().len(), 2);
        assert_eq!(b.lock().back().unwrap().notice_id, first.notice_id);
        for _ in 0..CAPACITY {
            b.push(notice(None));
        }
        assert_eq!(b.lock().len(), CAPACITY);
        assert!(b.remove(|n| n.group_key.is_some()).is_empty());
    }

    #[test]
    fn output_dir_rules() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(output_dir_usable(tmp.path()).is_ok());
        let missing = tmp.path().join("a/b");
        assert!(output_dir_usable(&missing).is_ok());
        assert!(!missing.exists(), "检查时不建目录");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        let file = tmp.path().join("file");
        std::fs::write(&file, "x").unwrap();
        for bad in [file.clone(), file.join("a/b")] {
            let e = output_dir_usable(&bad).unwrap_err();
            assert_eq!(e.code, ErrorCode::IoNotFound);
        }
    }
}
