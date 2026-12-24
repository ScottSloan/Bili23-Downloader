//! 状态文件（`data/state/`）：设备与风控状态、当前账号、解析会话（W6）。
//!
//! 文件损坏或读取失败不影响启动，按"没有状态"处理。
//!
//! 同一个数据目录可能有几个进程同时在用（界面、`bili23 mcp`、普通命令行），所以各自只写自己改过的部分（P7 清单 F1、F2）：
//! 当前账号只在登录、退出登录时改；别的进程刷新过的设备状态不用旧的盖掉；标签页只由恢复过它们的宿主（界面）保存。

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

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
    /// 上次登录或退出登录的时间（Unix 毫秒）。同一个账号重新登录时 uid 不变，别的进程靠它得知凭据换过了
    #[serde(default)]
    pub login_at_ms: i64,
}

impl DeviceFile {
    fn login(&self) -> Login {
        (self.active_uid.clone(), self.login_at_ms)
    }
}

/// 当前账号的 uid 与登录时间。
type Login = (Option<String>, i64);

/// 本进程上次从 `device.json` 读到或写进去的内容，用来分辨是不是别的进程改过。
#[derive(Debug, Default)]
pub struct Seen {
    login: Login,
    device: Option<DeviceState>,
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

fn seen(app: &App) -> std::sync::MutexGuard<'_, Seen> {
    app.inner
        .device_seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn current_uid(app: &App) -> Option<String> {
    app.inner
        .api
        .cookies()
        .credentials()
        .map(|c| c.dede_user_id)
        .filter(|u| !u.is_empty())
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
    *seen(app) = Seen {
        login: file.login(),
        device: Some(file.device),
    };
}

/// 保存设备状态，不改变文件中的当前账号。失败只忽略（下次启动重新初始化风控参数即可）。
pub fn save_device(app: &App) {
    write_device(app, |_| {});
}

/// 登录或退出登录之后保存当前账号。`before` 是退出之前的账号：别的进程已经换成另一个账号时，不动它。
pub fn save_login(app: &App, before: Option<&str>) {
    let uid = current_uid(app);
    write_device(app, |f| {
        if uid.is_none() && before.is_some() && f.active_uid.as_deref() != before {
            return;
        }
        // 一毫秒之内连续两次也要不同
        f.login_at_ms = jiff::Timestamp::now()
            .as_millisecond()
            .max(f.login_at_ms + 1);
        f.active_uid = uid;
    });
}

fn write_device(app: &App, login: impl FnOnce(&mut DeviceFile)) {
    let path = device_path(app);
    let mut seen = seen(app);
    let ours = app.inner.risk.snapshot(&app.inner.api);
    let on_disk = match bili23_store::state::load_json::<DeviceFile>(&path) {
        Ok(f) => f,
        // 内容损坏：重写一份
        Err(e) if e.code == bili23_domain::ErrorCode::CfgInvalid => None,
        // 暂时读不了（例如别的进程正在写）：不知道里面是哪个账号，不能覆盖
        Err(e) => {
            tracing::warn!(code = %e.code, dev_message = %e.dev_message, "device state not saved");
            return;
        }
    };
    let mut file = on_disk.clone().unwrap_or_else(|| DeviceFile {
        device: ours.clone(),
        active_uid: current_uid(app),
        login_at_ms: seen.login.1,
    });
    // 别的进程写过、并且不比本进程的旧：留着它的
    let keep = seen.device.as_ref() != Some(&file.device)
        && file.device.buvid_expires >= ours.buvid_expires;
    if !keep {
        file.device = ours;
    }
    let before = file.login();
    login(&mut file);
    if file.login() != before {
        seen.login = file.login();
    }
    if on_disk.as_ref() == Some(&file) {
        return;
    }
    if bili23_store::state::save_json(&path, &file).is_ok() && !keep {
        seen.device = Some(file.device);
    }
    bili23_platform::perm::harden_file(&path);
}

/// 别的进程登录、退出或换了账号时，换成同样的凭据。返回有没有变化。
///
/// # Errors
///
/// 读不了凭据库；这时保持原样，下次再试。
pub fn reload_login(app: &App) -> Result<bool, bili23_domain::CoreError> {
    let mut seen = seen(app);
    let Ok(Some(file)) = bili23_store::state::load_json::<DeviceFile>(&device_path(app)) else {
        return Ok(false);
    };
    if file.login() == seen.login {
        return Ok(false);
    }
    let creds = match &file.active_uid {
        Some(uid) => app.inner.vault.get_sync(uid)?,
        None => None,
    };
    match creds {
        Some(c) => app.inner.api.cookies().set_credentials(&c),
        None => app.inner.api.cookies().clear_credentials(),
    }
    seen.login = file.login();
    Ok(true)
}

/// 保存会话（只在打开了 `parse.restore_sessions`，并且本进程恢复过会话时）。
pub fn save_sessions(app: &App) {
    if !app.inner.owns_sessions.load(Ordering::SeqCst) || !app.config().parse.restore_sessions {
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
