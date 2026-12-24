//! Tauri command：每个 core 用例一个薄封装（ADR-006 §1、ADR-008）。
//!
//! 约定：
//! - 命令名是用例名把 `.` 换成 `_`，例如 `parse.session_snapshot` → `parse_session_snapshot`；
//! - 参数名与 core 的 DTO 一样用 `snake_case`（`rename_all = "snake_case"`），前端不做大小写转换；
//! - 错误一律是 core 的 [`CoreError`]（序列化为 `{code, category, retryable, context, dev_message}`），
//!   文案由前端按错误码给出（ADR-006 §6）；
//! - 这里不写业务逻辑：参数原样转给 `App`，返回值原样交给前端。core 返回元组的用例在这里换成具名结构，
//!   以免前端按下标取值。

// Tauri 从 IPC 反序列化出参数后按值传给命令，`State` 也只能按值接收
#![allow(clippy::needless_pass_by_value)]

pub mod clipboard;
pub mod config;
pub mod desktop;
pub mod library;
pub mod login;
pub mod mcp;
pub mod media;
pub mod naming;
pub mod notice;
pub mod parse;
pub mod system;
pub mod task;

use bili23_domain::CoreError;

/// 命令的返回类型。
pub type CmdResult<T> = Result<T, CoreError>;

/// 注册全部命令（`tauri::Builder::invoke_handler`）。
#[macro_export]
macro_rules! all_commands {
    () => {
        tauri::generate_handler![
            $crate::commands::system::app_status,
            $crate::commands::system::task_service_start,
            $crate::commands::system::system_version,
            $crate::commands::system::system_paths,
            $crate::commands::system::open_folder,
            $crate::commands::system::system_check_update,
            $crate::commands::system::system_doctor,
            $crate::commands::system::system_doctor_bundle,
            $crate::commands::system::ui_prefs_load,
            $crate::commands::system::ui_prefs_save,
            $crate::commands::system::qr_svg,
            $crate::commands::desktop::desktop_status,
            $crate::commands::desktop::desktop_apply,
            $crate::commands::desktop::desktop_close,
            $crate::commands::desktop::system_legacy_install,
            $crate::commands::desktop::system_legacy_trash,
            $crate::commands::clipboard::clipboard_take_link,
            $crate::commands::clipboard::clipboard_mark_seen,
            $crate::commands::config::config_get,
            $crate::commands::config::config_set,
            $crate::commands::config::config_reset,
            $crate::commands::config::config_schema,
            $crate::commands::config::config_export,
            $crate::commands::config::config_import,
            $crate::commands::config::proxy_password_saved,
            $crate::commands::config::proxy_password_set,
            $crate::commands::mcp::mcp_status,
            $crate::commands::mcp::mcp_retry,
            $crate::commands::mcp::mcp_reset_token,
            $crate::commands::mcp::mcp_copy,
            $crate::commands::login::login_status,
            $crate::commands::login::account_folders,
            $crate::commands::login::account_follows,
            $crate::commands::login::login_qr_start,
            $crate::commands::login::login_qr_cancel,
            $crate::commands::login::login_captcha_start,
            $crate::commands::login::login_sms_send,
            $crate::commands::login::login_sms_verify,
            $crate::commands::login::login_cookie_import,
            $crate::commands::login::logout,
            $crate::commands::parse::parse_open_session,
            $crate::commands::parse::parse_close_session,
            $crate::commands::parse::parse_list_sessions,
            $crate::commands::parse::parse_cancel_operation,
            $crate::commands::parse::parse_add_sources,
            $crate::commands::parse::parse_find_links,
            $crate::commands::parse::parse_search_url,
            $crate::commands::parse::parse_load_page,
            $crate::commands::parse::parse_load_more,
            $crate::commands::parse::parse_load_range,
            $crate::commands::parse::parse_load_all,
            $crate::commands::parse::parse_refresh,
            $crate::commands::parse::parse_make_dormant,
            $crate::commands::parse::parse_session_snapshot,
            $crate::commands::parse::parse_node_detail,
            $crate::commands::parse::parse_node_tags,
            $crate::commands::parse::parse_resolve_nodes,
            $crate::commands::parse::parse_source_ids,
            $crate::commands::parse::parse_explore_interactive,
            $crate::commands::parse::selection_prepare,
            $crate::commands::parse::selection_resolve,
            $crate::commands::media::media_stream_options,
            $crate::commands::media::media_stream_preference,
            $crate::commands::media::media_subtitle_options,
            $crate::commands::media::cover_save,
            $crate::commands::naming::naming_variables,
            $crate::commands::naming::naming_rules,
            $crate::commands::naming::naming_rule_save,
            $crate::commands::naming::naming_rule_delete,
            $crate::commands::naming::naming_bind,
            $crate::commands::naming::naming_parse_text,
            $crate::commands::naming::naming_import_v2,
            $crate::commands::naming::naming_preview,
            $crate::commands::naming::naming_preview_nodes,
            $crate::commands::notice::notice_pending,
            $crate::commands::notice::notice_dismiss,
            $crate::commands::task::task_run,
            $crate::commands::task::task_create,
            $crate::commands::task::task_list,
            $crate::commands::task::task_get,
            $crate::commands::task::task_counts,
            $crate::commands::task::task_pause,
            $crate::commands::task::task_resume,
            $crate::commands::task::task_cancel,
            $crate::commands::task::task_retry,
            $crate::commands::task::task_keep_streams,
            $crate::commands::task::task_remove,
            $crate::commands::task::task_resolve_conflicts,
            $crate::commands::task::task_default_output_dir,
            $crate::commands::library::library_lookup,
            $crate::commands::library::library_dedup_cases,
            $crate::commands::library::library_item,
            $crate::commands::library::library_list,
            $crate::commands::library::library_works,
            $crate::commands::library::library_work,
            $crate::commands::library::library_select,
            $crate::commands::library::library_still_listed,
            $crate::commands::library::library_refresh,
            $crate::commands::library::library_media_info,
            $crate::commands::library::library_check,
            $crate::commands::library::library_check_roots,
            $crate::commands::library::library_verify_full,
            $crate::commands::library::library_roots,
            $crate::commands::library::library_rename_root,
            $crate::commands::library::library_remove_root,
            $crate::commands::library::library_relocate_preview,
            $crate::commands::library::library_relocate_commit,
            $crate::commands::library::library_undo_relocate,
            $crate::commands::library::library_find_moved,
            $crate::commands::library::library_accept_changed,
            $crate::commands::library::library_remove_preview,
            $crate::commands::library::library_remove_records,
            $crate::commands::library::library_reveal,
            $crate::commands::library::library_adopt,
        ]
    };
}
