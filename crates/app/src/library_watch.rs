//! 媒体库的文件监听与后台检查（草案 03 §4；P6 清单第 3 项）。
//!
//! 由长期运行的宿主（GUI）启用：监听运行 [`App::library_watch`]，后台检查定时调用
//! [`App::library_background_check_step`]。命令行不启用。
//!
//! - 只更新库里已有文件的状态：不把新出现的文件加进来，也不自动跟随改名（用户可以用"查找移动过的文件"）；
//! - 只监听固定安装的本地磁盘上的文件夹，见 [`bili23_platform::volume::is_fixed_disk`]；
//! - 变化先攒一小段时间再成批检查；下载中的临时文件不理会；整个文件夹的检查限制频率。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bili23_domain::CheckScope;
use bili23_platform::watch::{Change, Target, Watch};
use tokio::sync::Notify;

use crate::App;
use crate::pipeline::TEMP_DIR;

/// 收到变化后等这么久再检查，把一次操作引起的多个事件合成一批。
const DEBOUNCE: Duration = Duration::from_millis(800);
/// 没有动静时，隔这么久核对一次文件夹还在不在。
const RESYNC: Duration = Duration::from_secs(30);
/// 不能监听的文件夹（网络盘、可移动盘、不存在）隔这么久再试一次。
const RETRY: Duration = Duration::from_mins(5);
/// 判断文件夹能不能监听的超时：离线的网络盘可能卡很久。
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// 整个文件夹重新检查的最短间隔。
const WHOLE_INTERVAL: Duration = Duration::from_secs(20);

/// 后台检查：这么久没有检查过的文件才检查。
const BACKGROUND_AGE: Duration = Duration::from_hours(6);
/// 后台检查每次的文件数。
const BACKGROUND_BATCH: u32 = 200;

/// 一个文件夹的监听状态。
enum Slot {
    /// 正在监听；丢弃时停止
    Active(Box<Watch>),
    /// 监听着的时候文件夹不见了：每次核对都看它回来没有
    Gone,
    /// 不能监听，到时间再试
    Waiting(Instant),
}

/// 还没有检查的变化：路径 → 是否连同里面的文件。
#[derive(Default)]
struct Pending {
    paths: Mutex<BTreeMap<PathBuf, bool>>,
    wake: Notify,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pending {
    fn add(&self, changes: Vec<Change>) {
        let mut paths = lock(&self.paths);
        let before = paths.len();
        for c in changes {
            if c.path.components().any(|p| p.as_os_str() == TEMP_DIR) {
                continue;
            }
            *paths.entry(c.path).or_default() |= c.tree;
        }
        if paths.len() > before {
            self.wake.notify_one();
        }
    }

    /// 取出可以检查的变化。涉及整个根目录、而它刚检查过的留到下次。
    fn take(
        &self,
        roots: &[PathBuf],
        whole: &mut HashMap<PathBuf, Instant>,
    ) -> Vec<(PathBuf, bool)> {
        let mut paths = lock(&self.paths);
        let (now_due, later): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut *paths)
            .into_iter()
            .partition(|(p, tree)| {
                let covers_root = *tree && roots.iter().any(|r| r.starts_with(p));
                !covers_root || whole.get(p).is_none_or(|t| t.elapsed() >= WHOLE_INTERVAL)
            });
        *paths = later;
        for (p, tree) in &now_due {
            if *tree && roots.iter().any(|r| r.starts_with(p)) {
                whole.insert(p.clone(), Instant::now());
            }
        }
        now_due.into_iter().collect()
    }

    fn is_empty(&self) -> bool {
        lock(&self.paths).is_empty()
    }
}

/// 开始监听一个文件夹；不适合监听时为 `None`。
async fn start(path: PathBuf, pending: Arc<Pending>) -> Option<Watch> {
    let task = tokio::task::spawn_blocking(move || {
        if !bili23_platform::volume::is_fixed_disk(&path) {
            return None;
        }
        bili23_platform::watch::watch(&path, move |c| pending.add(c))
            .inspect_err(|e| {
                tracing::debug!(code = %e.code, dev_message = %e.dev_message, "cannot watch folder");
            })
            .ok()
    });
    tokio::time::timeout(PROBE_TIMEOUT, task).await.ok()?.ok()?
}

/// 文件夹现在是哪一个；不存在时为 `Some(None)`，超时或读不了时为 `None`（不能断定）。
async fn probe(path: PathBuf) -> Option<Option<Target>> {
    let task = tokio::task::spawn_blocking(move || bili23_platform::watch::target(&path));
    tokio::time::timeout(PROBE_TIMEOUT, task)
        .await
        .ok()?
        .ok()?
        .ok()
}

impl App {
    /// 监听媒体库的文件夹，直到程序退出（配置 `library.watch`，可以随时开关）。
    pub async fn library_watch(&self) {
        let pending = Arc::new(Pending::default());
        let mut slots: HashMap<PathBuf, Slot> = HashMap::new();
        let mut whole = HashMap::new();
        loop {
            let roots = self.sync_watches(&mut slots, &pending).await;
            let wait = if pending.is_empty() {
                RESYNC
            } else {
                WHOLE_INTERVAL
            };
            tokio::select! {
                () = self.inner.shutdown.cancelled() => return,
                () = self.inner.library_wake.notified() => {}
                () = tokio::time::sleep(wait) => {}
                () = pending.wake.notified() => tokio::time::sleep(DEBOUNCE).await,
            }
            // 攒变化的这段时间里可能刚关掉；下一轮会停止监听并清空
            if !self.config().library.watch {
                continue;
            }
            let paths = pending.take(&roots, &mut whole);
            if !paths.is_empty() {
                self.check_changed_paths(paths).await;
            }
        }
    }

    /// 让监听与当前的根目录、配置一致，返回全部根目录的路径。
    async fn sync_watches(
        &self,
        slots: &mut HashMap<PathBuf, Slot>,
        pending: &Arc<Pending>,
    ) -> Vec<PathBuf> {
        if !self.config().library.watch {
            slots.clear();
            lock(&pending.paths).clear();
            return Vec::new();
        }
        let roots = match self.inner.library.root_paths().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "failed to read library folders");
                return slots.keys().cloned().collect();
            }
        };
        slots.retain(|p, _| roots.iter().any(|(_, r, _)| Path::new(r) == p));
        for (root_id, path, reachable) in &roots {
            let path = PathBuf::from(path);
            let scope = CheckScope::Root { root_id: *root_id };
            // 中断过的监听，这期间的变化没有收到
            let mut interrupted = *reachable == Some(false);
            match slots.get(&path) {
                // 监听打开的可能就是这个文件夹自己：它被删除、改名、换成另一个时，系统不一定通知，
                // 而且不会跟到新的文件夹上
                Some(Slot::Active(w)) => match probe(path.clone()).await {
                    None => continue,
                    Some(Some(t)) if t == *w.target() => continue,
                    Some(Some(_)) => interrupted = true,
                    Some(None) => {
                        slots.insert(path, Slot::Gone);
                        self.check_scope(scope).await;
                        continue;
                    }
                },
                Some(Slot::Gone) => match probe(path.clone()).await {
                    Some(Some(_)) => interrupted = true,
                    _ => continue,
                },
                Some(Slot::Waiting(until)) if Instant::now() < *until => continue,
                Some(Slot::Waiting(_)) | None => {}
            }
            let slot = match start(path.clone(), pending.clone()).await {
                Some(w) => {
                    if interrupted {
                        self.check_scope(scope).await;
                    }
                    Slot::Active(Box::new(w))
                }
                None => Slot::Waiting(Instant::now() + RETRY),
            };
            slots.insert(path, slot);
        }
        roots
            .into_iter()
            .map(|(_, p, _)| PathBuf::from(p))
            .collect()
    }

    async fn check_scope(&self, scope: CheckScope) {
        if self.acquire_engine().is_err() {
            return;
        }
        let cancel = self.inner.shutdown.child_token();
        self.publish_checked(
            self.inner
                .library
                .check(scope, true, &cancel, &|_, _| {})
                .await,
        );
    }

    async fn check_changed_paths(&self, paths: Vec<(PathBuf, bool)>) {
        if self.acquire_engine().is_err() {
            return;
        }
        let cancel = self.inner.shutdown.child_token();
        self.publish_checked(self.inner.library.check_paths(paths, &cancel).await);
    }

    fn publish_checked(&self, result: Result<bili23_library::Changes, bili23_domain::CoreError>) {
        match result {
            Ok(ch) if ch == bili23_library::Changes::default() => {}
            Ok(ch) => self.publish_library_changes(None, &ch),
            Err(e) => {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "library check failed");
            }
        }
    }

    /// 后台检查一批很久没有检查过的文件（配置 `library.background_check`，默认关闭），返回有没有做事。
    /// 每次只检查一个文件夹里的一小批，速率由调用间隔决定。
    pub async fn library_background_check_step(&self) -> bool {
        if !self.config().library.background_check || self.acquire_engine().is_err() {
            return false;
        }
        let cancel = self.inner.shutdown.child_token();
        let result = self
            .inner
            .library
            .check_stale(BACKGROUND_AGE, BACKGROUND_BATCH, &cancel)
            .await;
        let worked = matches!(result, Ok(Some(_)));
        self.publish_checked(result.map(Option::unwrap_or_default));
        worked
    }
}
