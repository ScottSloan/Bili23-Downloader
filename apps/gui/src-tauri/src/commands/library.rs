//! `library.*`（媒体库 L1，草案 03）：查询、文件状态检查、根目录重定位、找回移动的文件、接管已有文件。
//! 检查、查找、接管是长操作，返回 `OperationId`，结果经 `library.*` 与 `parse.operation_finished` 事件推送。

use std::path::PathBuf;

use bili23_domain::{
    CheckScope, DedupCase, DedupChoice, ItemDetail, LibraryListQuery, LibraryPage,
    LibraryWorkDetail, LibraryWorksPage, LibraryWorksQuery, LookupEntry, MediaInfoEntry,
    MediaItemId, OperationId, RelocateReport, RemoveFiles, RemovePreview, RemoveReport,
    RevealOutcome, RevealTarget, RootView, WorkSelection,
};
use tauri::State;

use super::CmdResult;
use crate::state::Core;

#[tauri::command(rename_all = "snake_case")]
pub async fn library_lookup(
    core: State<'_, Core>,
    source_keys: Vec<String>,
) -> CmdResult<Vec<LookupEntry>> {
    core.app()?.library_lookup(source_keys).await
}

/// 查重各情形允许的动作（固定的表，不需要 core 已启动）。
#[tauri::command(rename_all = "snake_case")]
pub fn library_dedup_cases() -> Vec<DedupChoice> {
    DedupCase::choices()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_item(core: State<'_, Core>, id_or_key: String) -> CmdResult<ItemDetail> {
    core.app()?.library_item(&id_or_key).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_list(
    core: State<'_, Core>,
    query: LibraryListQuery,
) -> CmdResult<LibraryPage> {
    core.app()?.library_list(query).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_works(
    core: State<'_, Core>,
    query: LibraryWorksQuery,
) -> CmdResult<LibraryWorksPage> {
    core.app()?.library_works(query).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_work(core: State<'_, Core>, work_id: String) -> CmdResult<LibraryWorkDetail> {
    core.app()?.library_work(&work_id).await
}

/// 作品或筛选结果中的全部条目：批量检查、刷新、移除用。
#[tauri::command(rename_all = "snake_case")]
pub async fn library_select(
    core: State<'_, Core>,
    selection: WorkSelection,
) -> CmdResult<Vec<MediaItemId>> {
    core.app()?.library_select(selection).await
}

/// 列表变化之后核对勾选：这些作品中哪些还符合条件。
#[tauri::command(rename_all = "snake_case")]
pub async fn library_still_listed(
    core: State<'_, Core>,
    query: LibraryWorksQuery,
    work_ids: Vec<String>,
) -> CmdResult<Vec<String>> {
    core.app()?.library_still_listed(query, work_ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_refresh(core: State<'_, Core>, scope: CheckScope) -> CmdResult<OperationId> {
    core.app()?.library_refresh(scope).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_media_info(
    core: State<'_, Core>,
    file_ids: Vec<i64>,
) -> CmdResult<Vec<MediaInfoEntry>> {
    core.app()?.library_media_info(file_ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_check(
    core: State<'_, Core>,
    scope: CheckScope,
    force: bool,
) -> CmdResult<OperationId> {
    core.app()?.library_check(scope, force).await
}

/// 看各文件夹是否接入。
#[tauri::command]
pub async fn library_check_roots(core: State<'_, Core>) -> CmdResult<()> {
    core.app()?.library_check_roots().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_verify_full(
    core: State<'_, Core>,
    scope: CheckScope,
) -> CmdResult<OperationId> {
    core.app()?.library_verify_full(scope).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_roots(core: State<'_, Core>) -> CmdResult<Vec<RootView>> {
    core.app()?.library_roots().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_rename_root(
    core: State<'_, Core>,
    root_id: i64,
    label: Option<String>,
) -> CmdResult<()> {
    core.app()?.library_rename_root(root_id, label).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_remove_root(core: State<'_, Core>, root_id: i64) -> CmdResult<()> {
    core.app()?.library_remove_root(root_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_relocate_preview(
    core: State<'_, Core>,
    root_id: i64,
    new_path: PathBuf,
) -> CmdResult<RelocateReport> {
    core.app()?
        .library_relocate_preview(root_id, new_path)
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_relocate_commit(
    core: State<'_, Core>,
    root_id: i64,
    new_path: PathBuf,
    force: bool,
) -> CmdResult<()> {
    core.app()?
        .library_relocate_commit(root_id, new_path, force)
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_undo_relocate(core: State<'_, Core>, root_id: i64) -> CmdResult<()> {
    core.app()?.library_undo_relocate(root_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_find_moved(
    core: State<'_, Core>,
    scope: CheckScope,
    search_dir: PathBuf,
) -> CmdResult<OperationId> {
    core.app()?.library_find_moved(scope, search_dir).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_accept_changed(core: State<'_, Core>, file_ids: Vec<i64>) -> CmdResult<()> {
    core.app()?.library_accept_changed(file_ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_remove_preview(
    core: State<'_, Core>,
    item_ids: Vec<MediaItemId>,
) -> CmdResult<RemovePreview> {
    core.app()?.library_remove_preview(item_ids).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_remove_records(
    core: State<'_, Core>,
    item_ids: Vec<MediaItemId>,
    files: RemoveFiles,
) -> CmdResult<RemoveReport> {
    core.app()?.library_remove_records(item_ids, files).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_reveal(
    core: State<'_, Core>,
    target: RevealTarget,
) -> CmdResult<RevealOutcome> {
    core.app()?.library_reveal(target).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn library_adopt(core: State<'_, Core>, dir: PathBuf) -> CmdResult<OperationId> {
    core.app()?.library_adopt(dir).await
}
