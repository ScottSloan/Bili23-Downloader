//! `doctor`、`version`、`completions`（P4 清单第 3、6 项；P4-04）。

use bili23_domain::{CheckStatus, CoreError, Lang};
use serde_json::json;

use crate::ctx::Ctx;
use crate::{exit, help, msg, t};

fn mark(l: Lang, s: CheckStatus) -> &'static str {
    match s {
        CheckStatus::Ok => t!(l, "正常"),
        CheckStatus::Warn => t!(l, "注意"),
        CheckStatus::Fail => t!(l, "故障"),
        CheckStatus::Skipped => t!(l, "跳过"),
    }
}

fn check_name(l: Lang, id: &str) -> &str {
    match id {
        "ffmpeg" => "FFmpeg",
        "ffmpeg_components" => t!(l, "FFmpeg 组件"),
        "ffprobe" => "ffprobe",
        "dir_config" => t!(l, "配置目录"),
        "dir_data" => t!(l, "数据目录"),
        "dir_cache" => t!(l, "缓存目录"),
        "dir_logs" => t!(l, "日志目录"),
        "secret_store" => t!(l, "凭据库"),
        "engine_lock" => t!(l, "数据目录占用"),
        "proxy" => t!(l, "代理"),
        "network" => t!(l, "网络连通"),
        "update" => t!(l, "检查更新"),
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
        c.out(&t!(c.lang, "诊断包已写到 {0}", r.path));
        c.out(t!(
            c.lang,
            "登录信息已去掉；日志里可能有视频标题和链接，公开发送前请先看一遍"
        ));
    });
    Ok(exit::OK)
}

pub async fn doctor(ctx: &mut Ctx, offline: bool) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    let r = app.system_doctor(offline).await;
    ctx.result(&r, |c| {
        let l = c.lang;
        c.out(&t!(
            l,
            "Bili23 Downloader {0}（{1} {2}）",
            r.version.version,
            r.version.os,
            r.version.arch
        ));
        for ch in &r.checks {
            let mut line = format!("[{}] {}", mark(l, ch.status), check_name(l, &ch.id));
            let d = &ch.detail;
            let extra = match ch.id.as_str() {
                "ffmpeg" => d.get("path").map(|p| {
                    format!(
                        "{}{}",
                        t!(
                            l,
                            "{0}（{1}）",
                            p.as_str().unwrap_or_default(),
                            d.get("resolved")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                        ),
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
                "update" if d.get("should_update") == Some(&json!(true)) => Some(t!(
                    l,
                    "有新版本 {0}：{1}",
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
                line.push_str("\n      ");
                line.push_str(&t!(
                    l,
                    "配置的来源（{0}）找不到，用的是上面这个；随包的 FFmpeg 应与 bili23 放在同一目录",
                    configured
                ));
            }
            if let Some(e) = &ch.error {
                line.push_str(&format!("  {}", msg::message(l, e)));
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
            c.out(&t!(
                c.lang,
                "Bili23 Downloader {0}（{1} {2}）",
                v.version,
                v.os,
                v.arch
            ));
        });
        return Ok(exit::OK);
    }
    let u = app.system_check_update(true).await?;
    ctx.result(&u, |c| {
        if u.should_update {
            c.out(&if u.prerelease {
                t!(
                    c.lang,
                    "有新版本 {0}（预发布；当前 {1}）",
                    u.version,
                    u.current_version
                )
            } else {
                t!(
                    c.lang,
                    "有新版本 {0}（当前 {1}）",
                    u.version,
                    u.current_version
                )
            });
            if !u.notes.is_empty() {
                c.out(u.notes.trim());
            }
            if !u.url.is_empty() {
                c.out(&t!(c.lang, "下载：{0}", u.url));
            }
        } else {
            c.out(&t!(c.lang, "已是最新版本（{0}）", u.current_version));
        }
    });
    Ok(exit::OK)
}

#[allow(clippy::unnecessary_wraps)] // 与其他命令同一个签名，便于分派
pub fn completions(ctx: &mut Ctx, shell: clap_complete::Shell) -> Result<u8, CoreError> {
    let mut buf = Vec::new();
    clap_complete::generate(shell, &mut help::command(ctx.lang), "bili23", &mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    ctx.result(&json!({"shell": shell.to_string(), "script": text}), |c| {
        c.out(text.trim_end());
    });
    Ok(exit::OK)
}
