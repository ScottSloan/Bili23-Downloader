//! 桌面行为与旧版检测（[`crate::desktop`]）。

use bili23_domain::LegacyInstall;
use tauri::{AppHandle, State};

use super::CmdResult;
use crate::desktop::{self, CloseAction, DesktopPrefs, DesktopStatus};
use crate::state::Core;

/// 托盘、云母效果是否可用。
#[tauri::command(rename_all = "snake_case")]
pub fn desktop_status(app: AppHandle) -> DesktopStatus {
    desktop::status(&app)
}

/// 偏好改变后立即生效；保存到 `ui.json` 由前端完成。`dark`：界面当前是不是深色。
#[tauri::command(rename_all = "snake_case")]
pub fn desktop_apply(app: AppHandle, prefs: DesktopPrefs, dark: bool) {
    desktop::apply(&app, prefs, dark);
}

/// 关闭窗口的对话框里选了"退出"或"最小化到托盘"。
#[tauri::command(rename_all = "snake_case")]
pub fn desktop_close(app: AppHandle, action: CloseAction) {
    desktop::close(&app, action);
}

/// 检测 1.x / 2.x（macOS、Linux；Windows 由安装程序检测）。
#[tauri::command(rename_all = "snake_case")]
pub async fn system_legacy_install(core: State<'_, Core>) -> CmdResult<Option<LegacyInstall>> {
    Ok(core.app()?.system_legacy_install().await)
}

/// 用户确认后把旧版的应用移到废纸篓（macOS）。
#[tauri::command(rename_all = "snake_case")]
pub async fn system_legacy_trash(core: State<'_, Core>) -> CmdResult<()> {
    core.app()?.system_legacy_trash().await
}
