//! Bili23 Downloader Next 的图形界面：Tauri 宿主。
//!
//! 宿主持有 core 的 [`App`]，每个用例一个 `#[tauri::command]` 薄封装（[`commands`]），core 的事件原样转发给前端
//! （[`events`]）。前端是 `apps/gui/web`（React + Fluent UI v9，ADR-008），不写业务逻辑。
//!
//! 进程级的初始化与 CLI 相同：日志（前缀 `bili23-gui`）、panic hook（本地崩溃报告，不联网上报）。
//! 启动后取引擎持有者锁并启动任务服务（P4 报告 §7）；CLI 同时运行时任务服务启动失败，前端据 `app_status` 提示。

// 发布版在 Windows 上不弹出控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod desktop;
mod events;
mod prefs;
mod protocol;
#[cfg(test)]
mod schema;
mod self_check;
mod state;

use std::path::Path;
use std::time::Duration;

use bili23_app::handoff::TAKE_OVER_WAIT;
use bili23_app::logging::{LogOptions, write_crash_report};
use bili23_app::{App, AppOptions};
use bili23_rpc::Endpoint;
use tauri::{Manager, RunEvent};

use crate::self_check::SelfCheck;
use crate::state::{Core, EngineState};

/// 程序名：日志文件前缀、引擎持有者锁的诊断信息。
const PROGRAM: &str = bili23_app::handoff::GUI_PROGRAM;
/// 退出时等待任务与会话收尾的时间（ADR-003 §1 退出协议）。
const SHUTDOWN_BUDGET: Duration = Duration::from_secs(10);
/// 后台展开条目（`parse.background_resolve`）的间隔，也就是它的速率上限：每次最多展开一个。
const BACKGROUND_RESOLVE_INTERVAL: Duration = Duration::from_secs(3);
/// 媒体库后台检查（`library.background_check`）的间隔，每次检查一小批文件。
const BACKGROUND_CHECK_INTERVAL: Duration = Duration::from_secs(10);
/// 检查长时间未访问的解析会话、让它们休眠的间隔（草案 01 §9，P5-20 的宿主部分）。
const DORMANT_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

fn main() {
    let check = SelfCheck::from_args();
    let data_dir = check.as_ref().map(|c| c.data_dir().to_path_buf());
    // 自检不写日志文件：结果都在报告里，退出时还要删掉它的数据目录
    let log_dir = match &check {
        Some(_) => None,
        None => bili23_app::logging::default_dir(None),
    };
    let _log = init_logging(log_dir.clone());
    install_panic_hook(log_dir);

    let mut context = tauri::generate_context!();
    let mut builder = tauri::Builder::default();
    for w in &mut context.config_mut().app.windows {
        // 位置、置顶等设好之后再由 `desktop::setup` 显示；自检时一直不显示
        w.visible = false;
        // 能不能透明在创建窗口时就定下了，所以只要系统支持云母就打开；没有启用云母时网页的底色不透明
        w.transparent = bili23_app::desktop::mica_supported();
    }
    if check.is_none() {
        // 要最先注册：再次启动时把已有的窗口带到前面，新进程随即退出（ADR-002 §1）。自检不受已打开的程序影响
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main_window(app);
        }));
    }
    let running_check = check.clone();
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .invoke_handler(all_commands!())
        .on_window_event(desktop::on_window_event)
        .setup(|tauri_app| {
            let started = tauri::async_runtime::block_on(async {
                App::start(AppOptions {
                    program: PROGRAM.into(),
                    data_dir,
                    ..AppOptions::default()
                })
            });
            if let Err(e) = &started {
                tracing::error!(code = %e.code, dev_message = %e.dev_message, "core failed to start");
            }
            let core_app = started.as_ref().ok().cloned();
            tauri_app.manage(Core::new(started));
            tauri_app.manage(commands::clipboard::ClipboardSeen::default());
            let handle = tauri_app.handle().clone();
            if let Some(check) = running_check {
                desktop::disable(&handle);
                tauri::async_runtime::spawn(check.run(handle));
                return Ok(());
            }
            let ui_file = core_app
                .as_ref()
                .map(|a| prefs::path(Path::new(&a.paths().data)));
            desktop::setup(&handle, ui_file);
            if let Some(core_app) = core_app {
                events::forward(&core_app, handle.clone());
                desktop::notify::watch(&core_app, handle.clone());
                // MCP 端点按设置打开（ADR-010）。先于任务服务启动，`bili23 mcp` 看到界面接管下载时就能转发过来
                let endpoint = Endpoint::new(core_app.clone());
                handle.manage(endpoint.clone());
                tauri::async_runtime::spawn(commands::mcp::watch(endpoint.clone(), handle.clone()));
                tauri::async_runtime::spawn(async move { endpoint.run().await });
                spawn_startup(core_app, handle);
            }
            Ok(())
        })
        .build(context);

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            tracing::error!(error = %e, "tauri failed to build");
            eprintln!("错误：界面无法启动：{e}");
            std::process::exit(1);
        }
    };

    app.run(move |handle, event| match event {
        RunEvent::Exit => {
            desktop::save_window(handle);
            if let Some(endpoint) = handle.try_state::<Endpoint>() {
                tauri::async_runtime::block_on(endpoint.close());
            }
            if let Ok(core_app) = handle.state::<Core>().app() {
                tauri::async_runtime::block_on(core_app.shutdown(SHUTDOWN_BUDGET));
            }
            if let Some(check) = &check {
                check.clean_up();
            }
        }
        // 窗口隐藏在托盘时点 Dock 图标
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => desktop::show_main_window(handle),
        _ => {}
    });
}

/// 启动后的后台工作：检查 FFmpeg 与保存位置、风控参数初始化、任务服务（取引擎锁）、恢复上次的会话、定时让闲置会话休眠。
fn spawn_startup(core_app: App, handle: tauri::AppHandle) {
    // 要在前端取第一份会话快照之前启用；它在运行时中启动后台任务，所以放在 block_on 里
    tauri::async_runtime::block_on(async { core_app.track_item_states() });
    tauri::async_runtime::spawn({
        let core_app = core_app.clone();
        async move { core_app.check_environment().await }
    });
    tauri::async_runtime::spawn({
        let core_app = core_app.clone();
        async move {
            let failed = core_app.bootstrap().await;
            if !failed.is_empty() {
                tracing::info!(?failed, "risk bootstrap incomplete; will retry on demand");
            }
        }
    });
    tauri::async_runtime::spawn({
        let core_app = core_app.clone();
        async move {
            // `bili23 mcp` 正在下载时请它让出，接着下载（ADR-010 方案 C）
            let state = match core_app.start_tasks_or_take_over(TAKE_OVER_WAIT).await {
                Ok(()) => EngineState::Running,
                Err(e) => {
                    tracing::warn!(code = %e.code, dev_message = %e.dev_message, "task service failed to start");
                    EngineState::Failed(e)
                }
            };
            let running = matches!(state, EngineState::Running);
            handle.state::<Core>().set_engine(state);
            // 从旧版本升级上来的媒体库：用任务记录补上封面、分组等
            if running {
                match core_app.library_backfill().await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(count = n, "library metadata backfilled"),
                    Err(e) => {
                        tracing::warn!(code = %e.code, dev_message = %e.dev_message, "library backfill failed");
                    }
                }
                if let Err(e) = core_app.library_check_roots().await {
                    tracing::warn!(code = %e.code, dev_message = %e.dev_message, "library folder check failed");
                }
                tokio::join!(core_app.library_watch(), async {
                    loop {
                        tokio::time::sleep(BACKGROUND_CHECK_INTERVAL).await;
                        core_app.library_background_check_step().await;
                    }
                });
            }
        }
    });
    tauri::async_runtime::spawn({
        let core_app = core_app.clone();
        async move {
            let restored = core_app.restore_sessions().await;
            if !restored.is_empty() {
                tracing::info!(count = restored.len(), "parse sessions restored");
            }
        }
    });
    tauri::async_runtime::spawn({
        let core_app = core_app.clone();
        async move {
            loop {
                // 上一个展开完再等，网络慢时不会堆积
                tokio::time::sleep(BACKGROUND_RESOLVE_INTERVAL).await;
                core_app.background_resolve_step().await;
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(DORMANT_SWEEP_INTERVAL);
        tick.tick().await;
        loop {
            tick.tick().await;
            let n = core_app.sweep_dormant().await;
            if n > 0 {
                tracing::debug!(count = n, "idle parse sessions made dormant");
            }
        }
    });
}

fn init_logging(dir: Option<std::path::PathBuf>) -> Option<bili23_app::logging::LogGuard> {
    let dir = dir?;
    match bili23_app::logging::init(&LogOptions {
        dir,
        file_prefix: PROGRAM.into(),
        stderr: cfg!(debug_assertions).then(|| "info".to_owned()),
        file: "info".into(),
        ansi: false,
    }) {
        Ok((guard, warning)) => {
            if let Some(w) = warning {
                tracing::warn!(code = %w.code, dev_message = %w.dev_message, "log directory unavailable");
            }
            Some(guard)
        }
        Err(_) => None,
    }
}

/// panic hook：写本地崩溃报告（Plan 10.3），不联网上报。
fn install_panic_hook(dir: Option<std::path::PathBuf>) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let message = format!("{info}\n\nbacktrace:\n{bt}");
        tracing::error!("panic: {info}");
        if dir
            .as_deref()
            .and_then(|d| write_crash_report(d, PROGRAM, &message))
            .is_none()
        {
            default_hook(info);
        }
    }));
}
