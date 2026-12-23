//! 启动自检（P5-33；2.x #571 的 `--self-check`）：`bili23-gui --self-check <报告.json>`。
//!
//! 发布流程用它确认打包后的程序真的能运行：完整启动一次（窗口不显示），检查 `WebView` 能加载页面并调用宿主、数据库
//! 能打开、随包 FFmpeg、凭据库与目录可用，把结果写成 JSON 后退出。全部通过时退出码为 0，否则为 1。
//!
//! 数据放在临时目录中，不读写用户的配置与任务；不联网检查。发布版在 Windows 上没有控制台，所以结果写进文件。

use std::path::{Path, PathBuf};
use std::time::Duration;

use bili23_app::App;
use bili23_domain::{CheckStatus, DoctorReport};
use serde_json::json;
use tauri::Manager;

use crate::state::Core;

/// 命令行参数。
const FLAG: &str = "--self-check";
/// 等前端加载的时间。
const FRONTEND_TIMEOUT: Duration = Duration::from_secs(45);
/// 整个自检的时限：WebView 卡在创建阶段时事件循环不会运行，由单独的线程结束进程。
const OVERALL_TIMEOUT: Duration = Duration::from_secs(90);

/// 一次自检。
#[derive(Debug, Clone)]
pub struct SelfCheck {
    report: PathBuf,
    data_dir: PathBuf,
}

/// 从命令行参数中取自检的报告路径。
fn report_path(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    args.find(|a| a == FLAG)?;
    Some(
        args.next()
            .map_or_else(|| PathBuf::from("self-check.json"), PathBuf::from),
    )
}

/// 没有通过的诊断项。随包的组件要求 `ok`：退回系统 FFmpeg 在用户机器上可以接受，对安装包来说就是漏装。
fn failed_checks(r: &DoctorReport) -> Vec<String> {
    r.checks
        .iter()
        .filter(|c| match c.status {
            CheckStatus::Ok => false,
            CheckStatus::Fail => true,
            CheckStatus::Warn | CheckStatus::Skipped => c.id.starts_with("ff"),
        })
        .map(|c| c.id.clone())
        .collect()
}

/// core 计算的默认目录与 Tauri path API 不一致的项（ADR-002 §2：两套算法必须得到同样的根目录）。
fn path_mismatches(handle: &tauri::AppHandle) -> Vec<String> {
    let Some(core) = App::system_paths() else {
        return vec!["paths: no system directories".to_owned()];
    };
    let p = handle.path();
    [
        ("config", core.config, p.app_config_dir()),
        ("data", core.data, p.app_data_dir()),
        ("cache", core.cache, p.app_cache_dir()),
        ("logs", core.logs, p.app_log_dir()),
    ]
    .into_iter()
    .filter(|(_, core, tauri)| !tauri.as_ref().is_ok_and(|t| t == Path::new(core)))
    .map(|(name, core, tauri)| format!("path_{name}: core {core}, tauri {tauri:?}"))
    .collect()
}

impl SelfCheck {
    /// 命令行要求自检时返回，并开始计时。
    pub fn from_args() -> Option<Self> {
        let me = Self {
            report: report_path(std::env::args_os().skip(1))?,
            data_dir: std::env::temp_dir()
                .join(format!("bili23-self-check-{}", std::process::id())),
        };
        let watchdog = me.clone();
        std::thread::spawn(move || {
            std::thread::sleep(OVERALL_TIMEOUT);
            watchdog.finish(&["timeout".to_owned()], &json!(null));
            std::process::exit(1);
        });
        Some(me)
    }

    /// 自检用的数据目录。
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 逐项检查，写报告后退出程序。
    pub async fn run(self, handle: tauri::AppHandle) {
        let mut failed = Vec::new();
        let mut doctor = json!(null);
        match handle.state::<Core>().app().cloned() {
            Ok(app) => doctor = Self::check_core(&app, &mut failed).await,
            Err(e) => failed.push(format!("start: {}", e.code)),
        }
        failed.extend(path_mismatches(&handle));
        let waited = tokio::time::timeout(FRONTEND_TIMEOUT, async {
            while !handle.state::<Core>().frontend_ready() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
        if waited.await.is_err() {
            failed.push("webview".to_owned());
        }
        self.finish(&failed, &doctor);
        handle.exit(i32::from(!failed.is_empty()));
    }

    async fn check_core(app: &App, failed: &mut Vec<String>) -> serde_json::Value {
        if let Err(e) = app.library_roots().await {
            failed.push(format!("library_db: {}", e.code));
        }
        if let Err(e) = app.task_counts().await {
            failed.push(format!("task_db: {}", e.code));
        }
        let report = app.system_doctor(true).await;
        failed.extend(failed_checks(&report));
        serde_json::to_value(report).unwrap_or_default()
    }

    fn finish(&self, failed: &[String], doctor: &serde_json::Value) {
        let out = json!({"ok": failed.is_empty(), "failed": failed, "doctor": doctor});
        let text = serde_json::to_string_pretty(&out).unwrap_or_default();
        if let Err(e) = std::fs::write(&self.report, text) {
            eprintln!("错误：写不出自检报告 {}：{e}", self.report.display());
        }
    }

    /// 删除自检用的数据目录（退出时，数据库已关闭）。
    pub fn clean_up(&self) {
        let _ = std::fs::remove_dir_all(&self.data_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_and_default_path() {
        let of = |a: &[&str]| report_path(a.iter().map(Into::into));
        assert_eq!(of(&[]), None);
        assert_eq!(of(&["bilibili"]), None);
        assert_eq!(of(&[FLAG]), Some("self-check.json".into()));
        assert_eq!(of(&["x", FLAG, "r.json"]), Some("r.json".into()));
    }

    #[test]
    fn bundled_components_must_be_ok() {
        let report = |items: &[(&str, &str)]| -> DoctorReport {
            let checks: Vec<_> = items
                .iter()
                .map(|(id, st)| json!({"id": id, "status": st, "detail": {}, "error": null}))
                .collect();
            serde_json::from_value(json!({
                "version": {"version": "3", "os": "windows", "arch": "x86_64"},
                "checks": checks,
            }))
            .unwrap()
        };
        let r = report(&[
            ("ffmpeg", "warn"),
            ("ffprobe", "ok"),
            ("engine_lock", "warn"),
            ("network", "skipped"),
            ("secret_store", "fail"),
        ]);
        assert_eq!(failed_checks(&r), ["ffmpeg", "secret_store"]);
    }
}
