//! `doctor`、`version`、`completions`（P4 清单第 3、6 项；P4-04）。

use bili23_domain::{CheckStatus, CoreError};
use clap::CommandFactory;
use serde_json::json;

use crate::cli::Cli;
use crate::ctx::Ctx;
use crate::{exit, msg};

fn mark(s: CheckStatus) -> &'static str {
    match s {
        CheckStatus::Ok => "正常",
        CheckStatus::Warn => "注意",
        CheckStatus::Fail => "故障",
        CheckStatus::Skipped => "跳过",
    }
}

fn check_name(id: &str) -> &str {
    match id {
        "ffmpeg" => "FFmpeg",
        "ffmpeg_components" => "FFmpeg 组件",
        "ffprobe" => "ffprobe",
        "dir_config" => "配置目录",
        "dir_data" => "数据目录",
        "dir_cache" => "缓存目录",
        "dir_logs" => "日志目录",
        "secret_store" => "凭据库",
        "engine_lock" => "数据目录占用",
        "proxy" => "代理",
        "network" => "网络连通",
        "update" => "检查更新",
        other => other,
    }
}

/// `doctor --bundle`：导出脱敏诊断包。
pub async fn doctor_bundle(
    ctx: &mut Ctx,
    path: std::path::PathBuf,
    offline: bool,
) -> Result<u8, CoreError> {
    let r = ctx.app()?.system_doctor_bundle(path, offline).await?;
    ctx.result(&r, |c| {
        c.out(&format!("诊断包已写到 {}", r.path));
        c.out("登录信息已去掉；日志里可能有视频标题和链接，公开发送前请先看一遍");
    });
    Ok(exit::OK)
}

pub async fn doctor(ctx: &mut Ctx, offline: bool) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    let r = app.system_doctor(offline).await;
    ctx.result(&r, |c| {
        c.out(&format!(
            "Bili23 Downloader {}（{} {}）",
            r.version.version, r.version.os, r.version.arch
        ));
        for ch in &r.checks {
            let mut line = format!("[{}] {}", mark(ch.status), check_name(&ch.id));
            let d = &ch.detail;
            let extra = match ch.id.as_str() {
                "ffmpeg" => d.get("path").map(|p| {
                    format!(
                        "{}（{}）{}",
                        p.as_str().unwrap_or_default(),
                        d.get("resolved")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default(),
                        d.get("version")
                            .and_then(|v| v.as_str())
                            .map(|v| format!(" {v}"))
                            .unwrap_or_default()
                    )
                }),
                "engine_lock" if d.get("held") == Some(&json!(true)) => Some(format!(
                    "{} PID {}",
                    d.get("program")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default(),
                    d.get("pid").cloned().unwrap_or_default()
                )),
                "proxy" => d
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                "update" if d.get("should_update") == Some(&json!(true)) => Some(format!(
                    "有新版本 {}：{}",
                    d.get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default(),
                    d.get("url").and_then(|v| v.as_str()).unwrap_or_default()
                )),
                id if id.starts_with("dir_") => d
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
                _ => None,
            };
            if let Some(x) = extra.filter(|x| !x.is_empty()) {
                line.push_str(&format!("  {x}"));
            }
            // 配置的来源找不到、退回了别的来源（例如 bili23 同目录没有随包的 FFmpeg，用了 PATH 上的）
            if ch.id == "ffmpeg" && ch.status == CheckStatus::Warn {
                let configured = d
                    .get("configured")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                line.push_str(&format!(
                    "\n      配置的来源（{configured}）找不到，用的是上面这个；随包的 FFmpeg 应与 bili23 放在同一目录"
                ));
            }
            if let Some(e) = &ch.error {
                line.push_str(&format!("  {}", msg::message(e)));
                if c.g.verbose > 0 {
                    line.push_str(&format!("\n      {}", msg::detail(e)));
                }
            }
            c.out(&line);
        }
    });
    Ok(if r.healthy() { exit::OK } else { exit::ERROR })
}

pub async fn version(ctx: &mut Ctx, check: bool) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    let v = app.system_version();
    if !check {
        ctx.result(&v, |c| {
            c.out(&format!(
                "Bili23 Downloader {}（{} {}）",
                v.version, v.os, v.arch
            ));
        });
        return Ok(exit::OK);
    }
    let u = app.system_check_update(true).await?;
    ctx.result(&u, |c| {
        if u.should_update {
            c.out(&format!(
                "有新版本 {}（{}当前 {}）",
                u.version,
                if u.prerelease { "预发布；" } else { "" },
                u.current_version
            ));
            if !u.notes.is_empty() {
                c.out(u.notes.trim());
            }
            if !u.url.is_empty() {
                c.out(&format!("下载：{}", u.url));
            }
        } else {
            c.out(&format!("已是最新版本（{}）", u.current_version));
        }
    });
    Ok(exit::OK)
}

#[allow(clippy::unnecessary_wraps)] // 与其他命令同一个签名，便于分派
pub fn completions(ctx: &mut Ctx, shell: clap_complete::Shell) -> Result<u8, CoreError> {
    let mut buf = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "bili23", &mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    ctx.result(&json!({"shell": shell.to_string(), "script": text}), |c| {
        c.out(text.trim_end());
    });
    Ok(exit::OK)
}
