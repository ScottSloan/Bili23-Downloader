//! `system.*`、宿主状态、界面偏好与二维码。

use bili23_domain::{
    CoreError, DiagnosticsBundle, DoctorReport, ErrorCode, PathsView, UpdateInfo, VersionInfo,
};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt as _;

use super::CmdResult;
use crate::prefs;
use crate::state::{Core, EngineState, internal};

/// 引擎持有者（另一个进程持有数据目录的引擎锁时，`IO_ENGINE_BUSY` 的提示用）。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct EngineHolder {
    pub pid: u32,
    pub program: String,
    pub since_ms: i64,
}

/// 任务服务的状态。
#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EngineStatus {
    /// 还在启动
    Starting,
    /// 已运行
    Running,
    /// 启动失败（见 `engine_error`）
    Failed,
}

/// 宿主状态：启动是否成功、任务服务是否在运行、是否处于风控暂停。
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppStatus {
    /// 界面语言：`zh-CN`、`zh-TW` 或 `en-US`（core 没有启动时按系统语言）
    pub language: String,
    /// `App::start` 失败时的错误；有值时其余命令都不可用
    pub start_error: Option<CoreError>,
    /// 任务服务
    pub engine: EngineStatus,
    /// 任务服务启动失败的错误
    pub engine_error: Option<CoreError>,
    /// 风控暂停中（解析的自动加载与下载派发都已停止，`task_run` 解除）
    pub risk_paused: bool,
    /// 引擎锁的持有者
    pub engine_holder: Option<EngineHolder>,
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_status(core: State<'_, Core>) -> AppStatus {
    core.mark_frontend_ready();
    let (engine, engine_error) = match core.engine() {
        EngineState::Starting => (EngineStatus::Starting, None),
        EngineState::Running => (EngineStatus::Running, None),
        EngineState::Failed(e) => (EngineStatus::Failed, Some(e)),
    };
    let app = core.app().ok();
    let language = app.map_or_else(
        || bili23_app::startup_language(None),
        bili23_app::App::language,
    );
    AppStatus {
        language: language.tag().to_owned(),
        start_error: core.start_error(),
        engine,
        engine_error,
        risk_paused: app.is_some_and(bili23_app::App::risk_paused),
        engine_holder: app.and_then(bili23_app::App::engine_holder).map(
            |(pid, program, since_ms)| EngineHolder {
                pid,
                program,
                since_ms,
            },
        ),
    }
}

/// 重新启动任务服务（启动时没取到引擎锁，例如当时 CLI 正在下载；对方退出后从状态横幅重试）。
/// 已经在运行或还在启动时什么也不做；返回之后的宿主状态。
#[tauri::command(rename_all = "snake_case")]
pub async fn task_service_start(core: State<'_, Core>) -> CmdResult<AppStatus> {
    if matches!(core.engine(), EngineState::Failed(_)) {
        core.set_engine(EngineState::Starting);
        let state = match core
            .app()?
            .start_tasks_or_take_over(bili23_app::handoff::TAKE_OVER_WAIT)
            .await
        {
            Ok(()) => EngineState::Running,
            Err(e) => EngineState::Failed(e),
        };
        core.set_engine(state);
    }
    Ok(app_status(core))
}

#[tauri::command(rename_all = "snake_case")]
pub fn system_version(core: State<'_, Core>) -> CmdResult<VersionInfo> {
    Ok(core.app()?.system_version())
}

#[tauri::command(rename_all = "snake_case")]
pub fn system_paths(core: State<'_, Core>) -> CmdResult<PathsView> {
    Ok(core.app()?.paths())
}

/// 可以从界面打开的文件夹。
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    /// 默认保存位置
    Downloads,
    /// 日志目录
    Logs,
    /// 配置目录
    Config,
}

/// 用系统的文件管理器打开文件夹。路径由 core 给出，不接受前端传来的路径，
/// 因此不必给网页放开 `opener:allow-open-path`（它按路径范围放行，放开就等于能运行任意文件）。
#[tauri::command(rename_all = "snake_case")]
pub fn open_folder(app: AppHandle, core: State<'_, Core>, folder: Folder) -> CmdResult<()> {
    let app_core = core.app()?;
    let path = match folder {
        Folder::Downloads => app_core
            .default_output_dir()
            .ok_or_else(|| internal("no default output directory"))?,
        Folder::Logs => app_core.paths().logs.into(),
        Folder::Config => app_core.paths().config.into(),
    };
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| {
            CoreError::new(ErrorCode::IoNotFound, e.to_string())
                .with("path", path.display().to_string())
        })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn system_check_update(core: State<'_, Core>, manual: bool) -> CmdResult<UpdateInfo> {
    core.app()?.system_check_update(manual).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn system_doctor(core: State<'_, Core>, offline: bool) -> CmdResult<DoctorReport> {
    Ok(core.app()?.system_doctor(offline).await)
}

/// 导出脱敏诊断包到 `path`（zip）；保存到哪里由前端经文件对话框决定。
#[tauri::command(rename_all = "snake_case")]
pub async fn system_doctor_bundle(
    core: State<'_, Core>,
    path: std::path::PathBuf,
) -> CmdResult<DiagnosticsBundle> {
    core.app()?.system_doctor_bundle(path, false).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn ui_prefs_load(core: State<'_, Core>) -> CmdResult<Option<Value>> {
    let paths = core.app()?.paths();
    Ok(prefs::load(&prefs::path(std::path::Path::new(&paths.data))))
}

#[tauri::command(rename_all = "snake_case")]
pub fn ui_prefs_save(core: State<'_, Core>, prefs_value: Value) -> CmdResult<()> {
    let paths = core.app()?.paths();
    prefs::save(
        &prefs::path(std::path::Path::new(&paths.data)),
        &prefs_value,
    )
}

/// 把文本（扫码登录的链接）画成二维码 SVG。前端不另引二维码库。
#[tauri::command(rename_all = "snake_case")]
pub fn qr_svg(text: String) -> CmdResult<String> {
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|e| internal(e.to_string()))?;
    Ok(code
        .render::<qrcode::render::svg::Color<'_>>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .build())
}
