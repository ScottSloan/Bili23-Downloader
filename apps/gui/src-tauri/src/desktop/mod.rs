//! 桌面行为（2.x 的 Behavior 组）：系统托盘、关闭窗口时的处理、静默启动、记住窗口位置、置顶、云母效果；
//! 系统通知见 [`notify`]，窗口位置的校正见 [`geometry`]。
//!
//! 偏好由前端保存在 `ui.json`（`ui` store 的 `desktop` 字段）。启动时宿主自己读一次，显示窗口之前就生效；
//! 之后前端每次修改都经 `desktop_apply` 告诉宿主。窗口位置由宿主写入（`ui.json` 的 `window`，见 [`crate::prefs`]）。
//!
//! 自检（`--self-check`）时全部停用：不建托盘，不改窗口。

pub mod geometry;
pub mod notify;
mod text;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bili23_domain::Lang;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Window, WindowEvent};

use crate::prefs;
use crate::state::Core;
use geometry::{Area, WindowState};

/// 请前端询问"退出还是最小化到托盘"的事件。
pub const CLOSE_REQUESTED: &str = "desktop://close-requested";
/// 窗口移动、缩放之后等这么久再记位置：最大化的过程中会先收到新位置，后更新"已最大化"的状态。
const CAPTURE_DELAY: Duration = Duration::from_millis(400);

/// 关闭窗口时做什么。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    /// 每次询问
    #[default]
    Ask,
    /// 最小化到托盘
    Tray,
    /// 退出程序
    Exit,
}

/// 桌面偏好。默认值与 2.x 相同：除"每次询问"外全部关闭。
#[allow(clippy::struct_excessive_bools)] // 几个互相独立的开关
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DesktopPrefs {
    /// 关闭窗口时
    pub close_action: CloseAction,
    /// 启动时不显示窗口，只留托盘图标
    pub silent_start: bool,
    /// 记住窗口的位置、大小与最大化状态
    pub remember_window: bool,
    /// 窗口置顶
    pub always_on_top: bool,
    /// 下载完成或失败时发系统通知
    pub notify: bool,
    /// 云母效果（Windows 11）
    pub mica: bool,
}

/// 桌面环境支持什么，界面据此显示或停用设置项。
#[derive(Debug, Clone, Copy, Serialize, schemars::JsonSchema)]
pub struct DesktopStatus {
    /// 托盘图标可用；不可用时关闭窗口就是退出
    pub tray: bool,
    /// 支持云母效果
    pub mica: bool,
}

/// 从 `ui.json` 的内容取桌面偏好与明暗设置（`light` / `dark` / `system`）。缺少的键用默认值；
/// 内容不对时整份用默认值。
fn from_ui(ui: Option<&Value>) -> (DesktopPrefs, Option<bool>) {
    let state = ui.and_then(|v| v.pointer("/ui/state"));
    let mut merged = serde_json::to_value(DesktopPrefs::default()).unwrap_or_default();
    if let (Some(to), Some(from)) = (
        merged.as_object_mut(),
        state
            .and_then(|s| s.get("desktop"))
            .and_then(Value::as_object),
    ) {
        to.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    let desktop = serde_json::from_value(merged).unwrap_or_default();
    let dark = match state.and_then(|s| s.get("mode")).and_then(Value::as_str) {
        Some("dark") => Some(true),
        Some("light") => Some(false),
        _ => None,
    };
    (desktop, dark)
}

/// 点了关闭之后怎么办。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseStep {
    /// 隐藏窗口，留在托盘
    Hide,
    /// 由前端弹出对话框
    Ask,
    /// 退出
    Exit,
}

/// 没有托盘时一律退出，否则窗口隐藏后就找不回来了；页面没有加载成功时没法询问，也退出。
fn close_step(action: CloseAction, tray: bool, frontend: bool) -> CloseStep {
    match action {
        _ if !tray => CloseStep::Exit,
        CloseAction::Tray => CloseStep::Hide,
        CloseAction::Ask if frontend => CloseStep::Ask,
        CloseAction::Ask | CloseAction::Exit => CloseStep::Exit,
    }
}

/// Tauri 托管的桌面状态。
#[derive(Debug, Default)]
pub struct Desktop {
    /// 自检时为假：什么都不做
    enabled: bool,
    /// `ui.json`；core 启动失败时没有
    ui_file: Option<PathBuf>,
    prefs: Mutex<DesktopPrefs>,
    /// 界面当前是不是深色（云母的明暗跟着界面，而不是系统）
    dark: AtomicBool,
    tray: AtomicBool,
    focused: AtomicBool,
    mica_on: AtomicBool,
    /// 窗口最近一次普通状态的位置与大小
    window: Mutex<Option<WindowState>>,
    capturing: AtomicBool,
}

impl Desktop {
    fn prefs(&self) -> MutexGuard<'_, DesktopPrefs> {
        self.prefs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn window(&self) -> MutexGuard<'_, Option<WindowState>> {
        self.window.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tray(&self) -> bool {
        self.tray.load(Ordering::SeqCst)
    }
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// 窗口操作失败只记日志，不影响使用。
fn log_err(what: &str, r: tauri::Result<()>) {
    if let Err(e) = r {
        tracing::warn!(error = %e, what, "window operation failed");
    }
}

/// 自检：登记一个停用的状态，命令照常可以调用。
pub fn disable(app: &AppHandle) {
    app.manage(Desktop::default());
}

/// 启动时调用（窗口已创建、还没有显示）：建托盘，按 `ui.json` 设置窗口，然后显示窗口（静默启动时不显示）。
pub fn setup(app: &AppHandle, ui_file: Option<PathBuf>) {
    let ui = ui_file.as_deref().and_then(prefs::load);
    let (desktop, dark) = from_ui(ui.as_ref());
    let window = main_window(app);
    let dark = dark.unwrap_or_else(|| {
        window
            .as_ref()
            .and_then(|w| w.theme().ok())
            .is_some_and(|t| t == tauri::Theme::Dark)
    });
    let saved = ui
        .as_ref()
        .and_then(|v| v.get(prefs::WINDOW_KEY))
        .and_then(|v| serde_json::from_value::<WindowState>(v.clone()).ok());
    let tray = create_tray(app);
    let hidden = desktop.silent_start && tray;
    if let Some(w) = &window {
        if desktop.always_on_top {
            log_err("always_on_top", w.set_always_on_top(true));
        }
        if desktop.remember_window
            && let Some(s) = saved
        {
            restore(w, s);
        }
    }
    app.manage(Desktop {
        enabled: true,
        ui_file,
        prefs: Mutex::new(desktop),
        dark: AtomicBool::new(dark),
        tray: AtomicBool::new(tray),
        window: Mutex::new(saved),
        ..Desktop::default()
    });
    update_mica(app);
    if let Some(w) = window.filter(|_| !hidden) {
        log_err("show", w.show());
        // 与窗口配置里的 `focus` 一致（开发时可以关掉，不抢焦点）
        if app.config().app.windows.first().is_none_or(|c| c.focus) {
            log_err("set_focus", w.set_focus());
        }
        schedule_capture(app);
    }
}

/// 界面语言；core 没有启动时按系统语言。
fn language(app: &AppHandle) -> Lang {
    app.state::<Core>().app().map_or_else(
        |_| bili23_app::startup_language(None),
        bili23_app::App::language,
    )
}

fn create_tray(app: &AppHandle) -> bool {
    if !bili23_app::desktop::tray_host_available() {
        tracing::info!("no tray host on this desktop; closing the window will exit");
        return false;
    }
    match build_tray(app) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "cannot create the tray icon; closing the window will exit");
            false
        }
    }
}

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let lang = language(app);
    let show = MenuItem::with_id(app, "show", text::tray_show(lang), true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, "exit", text::tray_exit(lang), true, None::<&str>)?;
    Menu::with_items(app, &[&show, &separator, &exit])
}

/// 换了界面语言：托盘菜单跟着换（网页由前端重新载入）。
pub fn language_changed(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("main") {
        log_err(
            "tray_menu",
            tray_menu(app).and_then(|m| tray.set_menu(Some(m))),
        );
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip(text::TRAY_TOOLTIP)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => show_main_window(app),
            "exit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(drop)
}

/// 显示主窗口并带到前面（隐藏在托盘、最小化时都能恢复）。
pub fn show_main_window(app: &AppHandle) {
    let Some(w) = main_window(app) else {
        return;
    };
    log_err("unminimize", w.unminimize());
    log_err("show", w.show());
    log_err("set_focus", w.set_focus());
    schedule_capture(app);
}

/// 退出程序：先隐藏窗口（core 收尾最多要等几秒），再走正常的退出流程（`RunEvent::Exit` 调用 core 的 shutdown）。
pub fn quit(app: &AppHandle) {
    capture(app);
    if let Some(w) = main_window(app) {
        log_err("hide", w.hide());
    }
    app.exit(0);
}

fn hide_to_tray(app: &AppHandle) {
    capture(app);
    save_window(app);
    if let Some(w) = main_window(app) {
        log_err("hide", w.hide());
    }
}

/// 前端对话框里的选择。`ask` 没有意义，忽略。没有托盘时不隐藏，直接退出。
pub fn close(app: &AppHandle, action: CloseAction) {
    let desktop = app.state::<Desktop>();
    if !desktop.enabled || action == CloseAction::Ask {
        return;
    }
    match close_step(action, desktop.tray(), true) {
        CloseStep::Hide => hide_to_tray(app),
        CloseStep::Exit => quit(app),
        CloseStep::Ask => {}
    }
}

pub fn status(app: &AppHandle) -> DesktopStatus {
    DesktopStatus {
        tray: app.state::<Desktop>().tray(),
        mica: bili23_app::desktop::mica_supported(),
    }
}

/// 前端修改了偏好或明暗：立即生效。
pub fn apply(app: &AppHandle, next: DesktopPrefs, dark: bool) {
    let desktop = app.state::<Desktop>();
    if !desktop.enabled {
        return;
    }
    let on_top = next.always_on_top;
    let old = std::mem::replace(&mut *desktop.prefs(), next);
    desktop.dark.store(dark, Ordering::SeqCst);
    if on_top != old.always_on_top
        && let Some(w) = main_window(app)
    {
        log_err("always_on_top", w.set_always_on_top(on_top));
    }
    update_mica(app);
}

/// 按当前偏好设置云母效果与网页的底色：开启时网页透明，露出窗口材质；关闭时不透明。
/// 不支持云母的系统上窗口本身不透明（见 `main`），这里什么也不做。
fn update_mica(app: &AppHandle) {
    if !bili23_app::desktop::mica_supported() {
        return;
    }
    let (Some(w), desktop) = (main_window(app), app.state::<Desktop>()) else {
        return;
    };
    let on = desktop.prefs().mica;
    let dark = desktop.dark.load(Ordering::SeqCst);
    let was_on = desktop.mica_on.swap(on, Ordering::SeqCst);
    let background = match (on, dark) {
        (true, _) => Color(0, 0, 0, 0),
        (false, true) => Color(27, 29, 33, 255),
        (false, false) => Color(255, 255, 255, 255),
    };
    log_err("background", w.set_background_color(Some(background)));
    if on {
        let effect = if dark {
            Effect::MicaDark
        } else {
            Effect::MicaLight
        };
        let effects = EffectsBuilder::new().effect(effect).build();
        log_err("mica", w.set_effects(effects));
    } else if was_on {
        log_err("mica", w.set_effects(None));
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    // 窗口创建之后、状态登记之前也会有事件
    let Some(desktop) = app.try_state::<Desktop>().filter(|d| d.enabled) else {
        return;
    };
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let ready = app
                .try_state::<Core>()
                .is_some_and(|core| core.frontend_ready());
            let action = desktop.prefs().close_action;
            match close_step(action, desktop.tray(), ready) {
                CloseStep::Hide => hide_to_tray(app),
                CloseStep::Exit => quit(app),
                CloseStep::Ask => {
                    // 可能是从任务栏关闭最小化的窗口：先显示出来，才看得到对话框
                    show_main_window(app);
                    if let Err(e) = app.emit(CLOSE_REQUESTED, ()) {
                        tracing::warn!(error = %e, "cannot ask what to do on close");
                        quit(app);
                    }
                }
            }
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => schedule_capture(app),
        WindowEvent::Focused(on) => desktop.focused.store(*on, Ordering::SeqCst),
        // 系统切换明暗时窗口材质会被改成系统的明暗，改回界面的
        WindowEvent::ThemeChanged(_) if desktop.mica_on.load(Ordering::SeqCst) => update_mica(app),
        _ => {}
    }
}

/// 窗口是否就在用户面前（此时不发系统通知）。
fn in_foreground(app: &AppHandle) -> bool {
    app.state::<Desktop>().focused.load(Ordering::SeqCst)
        && main_window(app).is_some_and(|w| w.is_visible().unwrap_or(false))
}

// ---------------------------------------------------------------- 窗口位置

/// 稍后在主线程上记一次位置；连续拖动时合并。
fn schedule_capture(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    if !desktop.enabled || desktop.capturing.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CAPTURE_DELAY).await;
        app.state::<Desktop>()
            .capturing
            .store(false, Ordering::SeqCst);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || capture(&handle));
    });
}

/// 记下窗口当前的位置与大小。隐藏、最小化时的数值不可靠，不记；最大化、全屏时只记状态，保留之前的位置。
fn capture(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    let Some(w) = main_window(app).filter(|_| desktop.enabled) else {
        return;
    };
    let read = || -> tauri::Result<Option<WindowState>> {
        if !w.is_visible()? || w.is_minimized()? {
            return Ok(None);
        }
        if w.is_maximized()? || w.is_fullscreen()? {
            return Ok(desktop.window().map(|s| WindowState {
                maximized: true,
                ..s
            }));
        }
        let (p, s) = (w.outer_position()?, w.inner_size()?);
        Ok(Some(WindowState {
            x: p.x,
            y: p.y,
            width: s.width,
            height: s.height,
            maximized: false,
        }))
    };
    match read() {
        Ok(Some(s)) => *desktop.window() = Some(s),
        Ok(None) => {}
        Err(e) => tracing::debug!(error = %e, "cannot read the window position"),
    }
}

/// 把记下的位置写进 `ui.json`（打开了"记住窗口位置"时）。隐藏到托盘和退出时调用。
pub fn save_window(app: &AppHandle) {
    let desktop = app.state::<Desktop>();
    if !desktop.enabled || !desktop.prefs().remember_window {
        return;
    }
    let state = *desktop.window();
    if let (Some(file), Some(state)) = (&desktop.ui_file, state)
        && let Err(e) = prefs::save_window(file, &state)
    {
        tracing::warn!(code = %e.code, dev_message = %e.dev_message, "cannot save the window position");
    }
}

/// 恢复上次的位置与大小；显示器换过、放不下时由 [`geometry::fit`] 校正。
fn restore(w: &WebviewWindow, saved: WindowState) {
    let primary = w.primary_monitor().ok().flatten();
    let areas: Vec<Area> = primary
        .into_iter()
        .chain(w.available_monitors().unwrap_or_default())
        .map(|m| {
            let a = m.work_area();
            Area {
                x: a.position.x,
                y: a.position.y,
                width: a.size.width,
                height: a.size.height,
            }
        })
        .collect();
    let Some(s) = geometry::fit(saved, &areas) else {
        return;
    };
    log_err(
        "set_position",
        w.set_position(tauri::PhysicalPosition::new(s.x, s.y)),
    );
    log_err(
        "set_size",
        w.set_size(tauri::PhysicalSize::new(s.width, s.height)),
    );
    if s.maximized {
        log_err("maximize", w.maximize());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn closing_never_loses_the_window() {
        use CloseAction as A;
        use CloseStep as S;
        assert_eq!(close_step(A::Ask, true, true), S::Ask);
        assert_eq!(close_step(A::Tray, true, true), S::Hide);
        assert_eq!(close_step(A::Exit, true, true), S::Exit);
        // 页面没有加载：隐藏不受影响，询问改为退出
        assert_eq!(close_step(A::Tray, true, false), S::Hide);
        assert_eq!(close_step(A::Ask, true, false), S::Exit);
        for a in [A::Ask, A::Tray, A::Exit] {
            assert_eq!(close_step(a, false, true), S::Exit);
        }
    }

    #[test]
    fn prefs_from_ui_json() {
        assert_eq!(from_ui(None), (DesktopPrefs::default(), None));
        let ui = |state: Value| json!({"ui": {"state": state, "version": 1}});
        // 旧文件里没有 desktop；以后新增的键缺省时用默认值
        assert_eq!(
            from_ui(Some(&ui(json!({"mode": "dark"})))),
            (DesktopPrefs::default(), Some(true))
        );
        let v = ui(json!({"mode": "system", "desktop": {"close_action": "tray", "mica": true}}));
        let (p, dark) = from_ui(Some(&v));
        assert_eq!(
            (p.close_action, p.mica, p.notify),
            (CloseAction::Tray, true, false)
        );
        assert_eq!(dark, None);
        let bad = ui(json!({"desktop": {"close_action": "explode", "mica": true}}));
        assert_eq!(from_ui(Some(&bad)).0, DesktopPrefs::default());
    }
}
