//! 状态文件（`data/state/`）：设备与风控状态、当前账号、解析会话（W6）。
//!
//! 文件损坏或读取失败不影响启动，按"没有状态"处理。

use bili23_api::risk::DeviceState;
use bili23_domain::ExpandPolicy;
use serde::{Deserialize, Serialize};

use crate::App;

/// `device.json`：非凭据类 Cookie 与当前登录的 uid（凭据本身在凭据库，P2 清单 Q1）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceFile {
    /// 设备与风控状态
    pub device: DeviceState,
    /// 当前登录账号的 uid（单活跃账号，P2 清单 Q2）
    pub active_uid: Option<String>,
}

/// `sessions.json`：只保存查询、已加载页码与标签顺序，不保存节点数据（W6）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionsFile {
    /// 各会话，按标签顺序
    pub sessions: Vec<SavedSession>,
}

/// 一个保存的会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    /// 标题
    pub title: String,
    /// 展开策略
    pub policy: ExpandPolicy,
    /// 各来源
    pub sources: Vec<SavedSource>,
}

/// 一个保存的来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSource {
    /// 输入的链接
    pub input: String,
    /// 已加载的页码
    pub pages: Vec<u32>,
}

fn device_path(app: &App) -> std::path::PathBuf {
    app.inner.paths.data.join("state").join("device.json")
}

fn sessions_path(app: &App) -> std::path::PathBuf {
    app.inner.paths.data.join("state").join("sessions.json")
}

/// 读设备状态，并按 `active_uid` 从凭据库取回登录凭据。
pub fn restore_device(app: &App) {
    let Ok(Some(file)) = bili23_store::state::load_json::<DeviceFile>(&device_path(app)) else {
        return;
    };
    app.inner.risk.restore(&app.inner.api, &file.device);
    if let Some(uid) = &file.active_uid
        && let Ok(Some(creds)) = app.inner.vault.get_sync(uid)
    {
        app.inner.api.cookies().set_credentials(&creds);
    }
}

/// 保存设备状态与当前账号。失败只忽略（下次启动重新初始化风控参数即可）。
pub fn save_device(app: &App) {
    let file = DeviceFile {
        device: app.inner.risk.snapshot(&app.inner.api),
        active_uid: app
            .inner
            .api
            .cookies()
            .credentials()
            .map(|c| c.dede_user_id)
            .filter(|u| !u.is_empty()),
    };
    let path = device_path(app);
    let _ = bili23_store::state::save_json(&path, &file);
    bili23_platform::perm::harden_file(&path);
}

/// 保存会话（只在打开了 `parse.restore_sessions` 时）。
pub fn save_sessions(app: &App) {
    if !app.config().parse.restore_sessions {
        return;
    }
    let file = SessionsFile {
        sessions: app.saved_sessions(),
    };
    let path = sessions_path(app);
    let _ = bili23_store::state::save_json(&path, &file);
    bili23_platform::perm::harden_file(&path);
}

/// 读取保存的会话（只在打开了 `parse.restore_sessions` 时）。
pub fn load_sessions(app: &App) -> Vec<SavedSession> {
    if !app.config().parse.restore_sessions {
        return Vec::new();
    }
    bili23_store::state::load_json::<SessionsFile>(&sessions_path(app))
        .ok()
        .flatten()
        .map(|f| f.sessions)
        .unwrap_or_default()
}
