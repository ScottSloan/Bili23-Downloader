//! 媒体库用例（ADR-006 §2 `library.*`；草案 03 §10；P3 清单第 9 项）。
//!
//! - 用 `bili23-platform` 实现 `bili23-library` 的端口（卷识别、回收站、在文件管理器中显示），见 [`platform_ports`]；
//! - 检查、完整校验、查找移动过的文件、接管已有文件是**长操作**：立即返回 `OperationId`，
//!   通过 `operation.progress` / `operation.finished` 报告进度与结果，可以用 `operation.cancel` 取消；
//! - 任何变化都发事件：`library.item_changed`（条目 ID）、`library.file_state_changed`（文件 ID 与新状态）、
//!   `library.root_reachability_changed`（根目录与可达性）。
//!
//! 解析会话的条目带库内状态、随媒体库变化更新，见 [`crate::item_states`]。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bili23_domain::{
    CheckScope, CoreError, EventKind, ItemDetail, LibraryListQuery, LibraryPage, LibraryWorkDetail,
    LibraryWorksPage, LibraryWorksQuery, LookupEntry, MediaInfoEntry, MediaItemId, OperationId,
    RelocateReport, RemoveFiles, RemovePreview, RemoveReport, RevealOutcome, RevealTarget,
    RootView, Scope, WorkSelection,
};
use bili23_library::ports::{MediaProbe, Probing};
use bili23_library::{Changes, Library, Ports, VolumeId};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::App;
use crate::parse_ops::OpHandle;

struct PlatformVolumes;

impl bili23_library::VolumeProbe for PlatformVolumes {
    fn volume_of(&self, path: &Path) -> Option<VolumeId> {
        bili23_platform::volume::volume_of(path).map(|v| VolumeId {
            id: v.id,
            mount: v.mount,
        })
    }

    fn mounted(&self) -> Vec<VolumeId> {
        bili23_platform::volume::mounted()
            .into_iter()
            .map(|v| VolumeId {
                id: v.id,
                mount: v.mount,
            })
            .collect()
    }
}

struct PlatformTrash;

impl bili23_library::Trash for PlatformTrash {
    fn trash(&self, path: &Path) -> Result<(), CoreError> {
        bili23_platform::trash::trash(path)
    }
}

struct PlatformReveal;

impl bili23_library::Reveal for PlatformReveal {
    fn reveal_file(&self, path: &Path) -> Result<(), CoreError> {
        bili23_platform::reveal::reveal_file(path)
    }

    fn open_dir(&self, path: &Path) -> Result<(), CoreError> {
        bili23_platform::reveal::open_dir(path)
    }
}

/// 用 `bili23-platform` 实现的端口。
pub fn platform_ports() -> Ports {
    Ports {
        volume: Arc::new(PlatformVolumes),
        trash: Arc::new(PlatformTrash),
        reveal: Arc::new(PlatformReveal),
    }
}

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 用 ffprobe 读媒体信息。
struct Ffprobe(PathBuf);

impl MediaProbe for Ffprobe {
    fn inspect(&self, path: PathBuf) -> Probing {
        let ffprobe = self.0.clone();
        Box::pin(async move { bili23_media::media_info::inspect(&ffprobe, &path).await })
    }
}

/// BV → av 换算（接管已有文件时用；算法在 `bili23-api`）。
fn bvid_to_aid(s: &str) -> Option<u64> {
    bili23_api::bvid::bvid_to_aid(s)
}

impl App {
    /// 媒体库句柄（任务侧的预留、登记、查重在 crate 内调用；`dev` 与测试可以直接访问）。
    #[cfg(feature = "dev")]
    pub fn library(&self) -> &Library {
        &self.inner.library
    }

    pub(crate) fn publish_library_changes(&self, op: Option<OperationId>, ch: &Changes) {
        self.inner.library_wake.notify_one();
        let scope = Scope {
            operation_id: op,
            ..Scope::default()
        };
        if !ch.items.is_empty() {
            self.inner.events.publish(
                scope,
                EventKind::LibraryItemChanged,
                json!({"item_ids": ch.items}),
            );
        }
        let mut by_state: BTreeMap<&'static str, Vec<i64>> = BTreeMap::new();
        for (id, s) in &ch.files {
            by_state.entry(s.as_str()).or_default().push(*id);
        }
        for (state, ids) in by_state {
            self.inner.events.publish(
                scope,
                EventKind::FileStateChanged,
                json!({"file_ids": ids, "state": state}),
            );
        }
        for (root_id, reachable) in &ch.roots {
            self.inner.events.publish(
                scope,
                EventKind::RootReachabilityChanged,
                json!({"root_id": root_id, "reachable": reachable}),
            );
        }
    }

    /// 启动一个媒体库长操作：`run` 返回 `(结果, 变化)`。
    fn library_op<F, Fut>(&self, run: F) -> OperationId
    where
        F: FnOnce(Library, CancellationToken, Arc<dyn Fn(u64, u64) + Send + Sync>) -> Fut
            + Send
            + 'static,
        Fut: std::future::Future<Output = Result<(Value, Changes), CoreError>> + Send + 'static,
    {
        self.library_op_with_id(|_, lib, cancel, progress| run(lib, cancel, progress))
    }

    /// 同 [`Self::library_op`]，`run` 还得到操作的 ID（中途就要发布变化的操作用）。
    pub(crate) fn library_op_with_id<F, Fut>(&self, run: F) -> OperationId
    where
        F: FnOnce(
                OperationId,
                Library,
                CancellationToken,
                Arc<dyn Fn(u64, u64) + Send + Sync>,
            ) -> Fut
            + Send
            + 'static,
        Fut: std::future::Future<Output = Result<(Value, Changes), CoreError>> + Send + 'static,
    {
        let op = crate::ids::operation();
        let cancel = self.inner.shutdown.child_token();
        let (tx, rx) = watch::channel(false);
        lock(&self.inner.ops).insert(
            op,
            OpHandle {
                session: None,
                cancel: cancel.clone(),
                done: rx,
            },
        );
        let app = self.clone();
        let lib = self.inner.library.clone();
        let progress_app = self.clone();
        let progress: Arc<dyn Fn(u64, u64) + Send + Sync> = Arc::new(move |done, total| {
            progress_app.inner.events.publish(
                Scope {
                    operation_id: Some(op),
                    ..Scope::default()
                },
                EventKind::OperationProgress,
                json!({"done": done, "total": total, "unit": "file", "stage": "library"}),
            );
        });
        self.spawn(async move {
            let result = run(op, lib, cancel, progress).await;
            let payload = match &result {
                Ok((value, ch)) => {
                    app.publish_library_changes(Some(op), ch);
                    json!({"operation_id": op, "ok": true, "result": value})
                }
                Err(e) => json!({"operation_id": op, "ok": false, "error": e}),
            };
            app.inner.events.publish(
                Scope {
                    operation_id: Some(op),
                    ..Scope::default()
                },
                EventKind::OperationFinished,
                payload,
            );
            lock(&app.inner.ops).remove(&op);
            let _ = tx.send(true);
        });
        op
    }

    /// 批量查询来源键的库内状态（`library.lookup`）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn library_lookup(
        &self,
        source_keys: Vec<String>,
    ) -> Result<Vec<LookupEntry>, CoreError> {
        self.inner.library.lookup(source_keys).await
    }

    /// 条目详情（`library.item`），按条目 ID 或来源键。
    ///
    /// # Errors
    ///
    /// 没有这个条目（`LIB_NOT_FOUND`）、读库失败。
    pub async fn library_item(&self, id_or_key: &str) -> Result<ItemDetail, CoreError> {
        self.inner.library.item(id_or_key).await
    }

    /// 条目列表（`library.list`）。
    ///
    /// # Errors
    ///
    /// 参数无效、读库失败。
    pub async fn library_list(&self, query: LibraryListQuery) -> Result<LibraryPage, CoreError> {
        self.inner.library.list(query).await
    }

    /// 按作品查询（`library.works`）：归并、搜索、筛选、排序与分页都在这里完成。
    ///
    /// # Errors
    ///
    /// 参数无效、读写库失败。
    pub async fn library_works(
        &self,
        query: LibraryWorksQuery,
    ) -> Result<LibraryWorksPage, CoreError> {
        self.inner.library.works(query).await
    }

    /// 作品详情（`library.work`）。
    ///
    /// # Errors
    ///
    /// 没有这部作品（`LIB_NOT_FOUND`）、作品 ID 无效、读写库失败。
    pub async fn library_work(&self, work_id: &str) -> Result<LibraryWorkDetail, CoreError> {
        self.inner.library.work(work_id).await
    }

    /// 检查文件状态（`library.check`，长操作）。`force` 时忽略按需检查的有效期。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`，P4 清单 Q1；媒体库的写操作都要持有引擎持有者锁）。
    pub async fn library_check(
        &self,
        scope: CheckScope,
        force: bool,
    ) -> Result<OperationId, CoreError> {
        self.acquire_engine()?;
        Ok(self.library_op(move |lib, cancel, progress| async move {
            let ch = lib.check(scope, force, &cancel, &*progress).await?;
            Ok((json!({"changed_files": ch.files.len()}), ch))
        }))
    }

    /// 看各文件夹是否接入（`library.check_roots`）：程序启动后、打开媒体库时用，变化由事件发出。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）、读写库失败。
    pub async fn library_check_roots(&self) -> Result<(), CoreError> {
        self.acquire_engine()?;
        let cancel = self.inner.shutdown.child_token();
        let ch = self.inner.library.check_roots(&cancel).await?;
        if ch != bili23_library::Changes::default() {
            self.publish_library_changes(None, &ch);
        }
        Ok(())
    }

    /// 完整校验（`library.verify_full`，长操作，BLAKE3）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn library_verify_full(&self, scope: CheckScope) -> Result<OperationId, CoreError> {
        self.acquire_engine()?;
        Ok(self.library_op(move |lib, cancel, progress| async move {
            let ch = lib.verify_full(scope, &cancel, &*progress).await?;
            Ok((json!({"changed_files": ch.files.len()}), ch))
        }))
    }

    /// 全部根目录（`library.roots.list`）。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn library_roots(&self) -> Result<Vec<RootView>, CoreError> {
        self.inner.library.roots().await
    }

    /// 给根目录起名（`library.roots.rename`）。
    ///
    /// # Errors
    ///
    /// 没有这个根目录、写库失败。
    pub async fn library_rename_root(
        &self,
        root_id: i64,
        label: Option<String>,
    ) -> Result<(), CoreError> {
        self.acquire_engine()?;
        self.inner.library.rename_root(root_id, label).await
    }

    /// 移除没有文件记录的根目录（`library.roots.remove`）。不碰磁盘上的文件夹。
    ///
    /// # Errors
    ///
    /// 见 `Library::remove_root`。
    pub async fn library_remove_root(&self, root_id: i64) -> Result<(), CoreError> {
        self.acquire_engine()?;
        self.inner.library.remove_root(root_id).await?;
        // 不再监听它
        self.inner.library_wake.notify_one();
        Ok(())
    }

    /// 重定位第一阶段（`library.relocate_root`）：抽样验证报告，不修改记录。
    ///
    /// # Errors
    ///
    /// 没有这个根目录、读库失败。
    pub async fn library_relocate_preview(
        &self,
        root_id: i64,
        new_path: PathBuf,
    ) -> Result<RelocateReport, CoreError> {
        self.inner
            .library
            .relocate_preview(root_id, &new_path)
            .await
    }

    /// 重定位第二阶段：提交（验证不通过时报 `LIB_RELOCATE_MISMATCH`，除非 `force`）。
    ///
    /// # Errors
    ///
    /// 见 `Library::relocate_commit`。
    pub async fn library_relocate_commit(
        &self,
        root_id: i64,
        new_path: PathBuf,
        force: bool,
    ) -> Result<(), CoreError> {
        self.acquire_engine()?;
        let ch = self
            .inner
            .library
            .relocate_commit(root_id, &new_path, force)
            .await?;
        self.publish_library_changes(None, &ch);
        Ok(())
    }

    /// 撤销上一次重定位（`library.undo_relocate`）。
    ///
    /// # Errors
    ///
    /// 没有可以撤销的记录、写库失败。
    pub async fn library_undo_relocate(&self, root_id: i64) -> Result<(), CoreError> {
        self.acquire_engine()?;
        let ch = self.inner.library.undo_relocate(root_id).await?;
        self.publish_library_changes(None, &ch);
        Ok(())
    }

    /// 在 `search_dir` 中查找缺失的文件（`library.find_moved`，长操作）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn library_find_moved(
        &self,
        scope: CheckScope,
        search_dir: PathBuf,
    ) -> Result<OperationId, CoreError> {
        self.acquire_engine()?;
        Ok(self.library_op(move |lib, cancel, progress| async move {
            let (report, ch) = lib
                .find_moved(scope, &search_dir, &cancel, &*progress)
                .await?;
            Ok((serde_json::to_value(report).unwrap_or_default(), ch))
        }))
    }

    /// 查重策略 `find_first`：在 `dir` 中查找这个条目缺失的文件，返回查找之后的各变体（草案 03 §6.2）。
    ///
    /// # Errors
    ///
    /// 读写库失败。
    #[doc(hidden)]
    pub async fn find_missing_files(
        &self,
        source_key: &str,
        dir: &Path,
    ) -> Result<Vec<(bili23_domain::VariantProfile, bili23_domain::ItemStatus)>, CoreError> {
        let lib = &self.inner.library;
        let item_ids: Vec<_> = lib
            .lookup(vec![source_key.to_owned()])
            .await?
            .into_iter()
            .filter_map(|e| e.item_id)
            .collect();
        if !item_ids.is_empty() {
            let cancel = self.inner.shutdown.child_token();
            let (report, ch) = lib
                .find_moved(CheckScope::Items { item_ids }, dir, &cancel, &|_, _| {})
                .await?;
            tracing::info!(
                source_key,
                ?report,
                "searched missing files before download"
            );
            self.publish_library_changes(None, &ch);
        }
        lib.dedup_variants(source_key).await
    }

    /// 接受"已变更"文件的新状态（`library.accept_changed`）。
    ///
    /// # Errors
    ///
    /// 文件不在库中、读不了文件、写库失败。
    pub async fn library_accept_changed(&self, file_ids: Vec<i64>) -> Result<(), CoreError> {
        self.acquire_engine()?;
        let ch = self.inner.library.accept_changed(file_ids).await?;
        self.publish_library_changes(None, &ch);
        Ok(())
    }

    /// 删除条目记录（`library.remove_records`）。默认只删记录；删文件默认进回收站，失败不降级。
    /// 删文件之前核对磁盘与文件，见 `Library::remove_records`。
    ///
    /// # Errors
    ///
    /// 读写库失败；单个条目没有移除的原因在结果的 `failed` 中。
    pub async fn library_remove_records(
        &self,
        item_ids: Vec<bili23_domain::MediaItemId>,
        files: RemoveFiles,
    ) -> Result<RemoveReport, CoreError> {
        self.acquire_engine()?;
        let (report, ch) = self.inner.library.remove_records(item_ids, files).await?;
        self.publish_library_changes(None, &ch);
        Ok(report)
    }

    /// 打开文件位置（`library.reveal`，#507）。
    ///
    /// # Errors
    ///
    /// 见 `Library::reveal`。
    pub async fn library_reveal(&self, target: RevealTarget) -> Result<RevealOutcome, CoreError> {
        self.inner.library.reveal(target).await
    }

    /// `work_ids` 中仍然符合条件的作品（`library.still_listed`）：列表变化之后核对勾选。
    ///
    /// # Errors
    ///
    /// 参数无效（`ARG_INVALID`）、读写库失败。
    pub async fn library_still_listed(
        &self,
        query: LibraryWorksQuery,
        work_ids: Vec<String>,
    ) -> Result<Vec<String>, CoreError> {
        self.inner.library.still_listed(query, work_ids).await
    }

    /// 移除之前的统计（`library.remove_preview`）：作品数、条目数，以及有多少文件是完好的。
    ///
    /// # Errors
    ///
    /// 读库失败。
    pub async fn library_remove_preview(
        &self,
        item_ids: Vec<MediaItemId>,
    ) -> Result<RemovePreview, CoreError> {
        self.inner.library.remove_preview(item_ids).await
    }

    /// 选中的作品中的全部条目（`library.select`）：批量检查、刷新、移除之前先用它换成条目。
    /// 已经不在库中的作品跳过。
    ///
    /// # Errors
    ///
    /// 参数无效（`ARG_INVALID`）、读写库失败。
    pub async fn library_select(
        &self,
        selection: WorkSelection,
    ) -> Result<Vec<MediaItemId>, CoreError> {
        self.inner.library.select(selection).await
    }

    /// 读媒体信息用的 ffprobe；没有时返回 `None`，相关的功能降级。
    fn media_probe(&self) -> Option<Arc<dyn MediaProbe>> {
        let ffprobe = self.locate_ffmpeg().ok()?.ffprobe?;
        Some(Arc::new(Ffprobe(ffprobe)))
    }

    /// 若干主文件的媒体信息（`library.media_info`）：分辨率、编码、动态范围、音轨等，有缓存时不重新读取。
    ///
    /// # Errors
    ///
    /// 读写库失败。单个文件读不到时记在它自己的 `error` 里（没有 ffprobe 时为 `MEDIA_FFMPEG_MISSING`）。
    pub async fn library_media_info(
        &self,
        file_ids: Vec<i64>,
    ) -> Result<Vec<MediaInfoEntry>, CoreError> {
        self.inner
            .library
            .media_info(file_ids, self.media_probe())
            .await
    }

    /// 接管已有文件（`library.adopt`，长操作；只读扫描）。
    ///
    /// # Errors
    ///
    /// 数据目录被另一个进程占用（`IO_ENGINE_BUSY`）。
    pub async fn library_adopt(&self, dir: PathBuf) -> Result<OperationId, CoreError> {
        self.acquire_engine()?;
        let probe = self.media_probe();
        Ok(self.library_op(move |lib, cancel, progress| async move {
            let (report, ch) = lib
                .adopt(&dir, bvid_to_aid, probe, &cancel, &*progress)
                .await?;
            Ok((serde_json::to_value(report).unwrap_or_default(), ch))
        }))
    }
}

/// 打开媒体库并做每周滚动备份（W8-3）。备份失败只记录，不阻止启动。
pub(crate) fn open_library(
    data_dir: &Path,
    ports: Ports,
) -> Result<(Library, Option<CoreError>), CoreError> {
    let (lib, _report) = Library::open(
        &data_dir.join(bili23_library::DB_NAME),
        ports,
        bili23_library::LibraryConfig::default(),
    )?;
    bili23_platform::perm::harden_db(&data_dir.join(bili23_library::DB_NAME));
    let backup_err = lib.rolling_backup(&data_dir.join("backups")).err();
    Ok((lib, backup_err))
}
