//! 系统用例（ADR-006 §2 `system.*`；P4 清单第 3 项，P4-08）：版本、诊断（`bili23 doctor`）、检查更新（ADR-005 §4）。
//!
//! 诊断的组件核对经这里调用 `bili23_media::components`（CLI 不能直接依赖 media，D4）。各项互不依赖，
//! 阻塞的部分放进 `spawn_blocking`，联网的两项（连通性、检查更新）在 `offline` 时跳过，各自有超时。

use std::path::{Path, PathBuf};
use std::time::Duration;

use bili23_domain::{
    CheckStatus, CoreError, DoctorCheck, DoctorReport, ErrorCode, LegacyInstall, PathsView,
    UpdateInfo, VersionInfo,
};
use serde_json::{Map, Value, json};

use crate::App;

/// 联网诊断项的超时。
const NET_TIMEOUT: Duration = Duration::from_secs(5);

fn check(id: &str, status: CheckStatus, detail: Value, error: Option<CoreError>) -> DoctorCheck {
    DoctorCheck {
        id: id.to_owned(),
        status,
        detail: match detail {
            Value::Object(m) => m,
            _ => Map::new(),
        },
        error,
    }
}

/// 目录可写：建目录，写入并删除一个探测文件。
pub(crate) fn dir_writable(dir: &Path) -> Result<(), CoreError> {
    let io = |e: &std::io::Error, p: &Path| {
        let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
            ErrorCode::IoPermission
        } else {
            ErrorCode::IoOther
        };
        CoreError::new(code, e.to_string()).with("path", p.to_string_lossy().into_owned())
    };
    std::fs::create_dir_all(dir).map_err(|e| io(&e, dir))?;
    let probe = dir.join(format!(".bili23-doctor-{}", std::process::id()));
    std::fs::write(&probe, b"ok").map_err(|e| io(&e, &probe))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

fn mode_name(m: bili23_platform::paths::Mode) -> &'static str {
    use bili23_platform::paths::Mode;
    match m {
        Mode::Standard => "system",
        Mode::Portable => "portable",
        Mode::Override => "override",
    }
}

fn paths_view(p: &bili23_platform::paths::AppPaths) -> PathsView {
    let s = |x: &PathBuf| x.to_string_lossy().into_owned();
    PathsView {
        config: s(&p.config),
        data: s(&p.data),
        cache: s(&p.cache),
        logs: s(&p.logs),
        mode: mode_name(p.mode).to_owned(),
    }
}

impl App {
    /// 四个根目录（ADR-002）。
    pub fn paths(&self) -> PathsView {
        paths_view(&self.inner.paths)
    }

    /// 不受 `--data-dir`、环境变量与便携模式影响的系统默认目录；取不到系统目录时为 `None`。
    /// 启动自检用它确认与 Tauri 的 path API 一致（ADR-002 §2）。
    pub fn system_paths() -> Option<PathsView> {
        use bili23_platform::paths::{BaseDirs, Os, Overrides, compute};
        Some(paths_view(&compute(
            Os::current(),
            &BaseDirs::system()?,
            &Overrides::default(),
        )))
    }

    /// 当前的界面语言：配置里指定的，否则按系统语言。
    pub fn language(&self) -> bili23_domain::Lang {
        let system = || bili23_domain::Lang::from_locale(&self.inner.locale);
        self.config().ui.language.chosen().unwrap_or_else(system)
    }

    /// 日志目录（日志初始化用）。
    pub fn logs_dir(&self) -> &Path {
        &self.inner.paths.logs
    }

    /// `system.version`。
    pub fn system_version(&self) -> VersionInfo {
        VersionInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
        }
    }

    /// `system.legacy_install`：已安装的 1.x / 2.x（ADR-002 第 4 节）。Windows 由安装程序检测，这里总是 `None`。
    pub async fn system_legacy_install(&self) -> Option<LegacyInstall> {
        tokio::task::spawn_blocking(bili23_platform::legacy::detect)
            .await
            .unwrap_or_default()
    }

    /// `system.legacy_trash`：把检测到的旧版移到废纸篓，不碰它的数据。要先由用户确认。
    ///
    /// # Errors
    ///
    /// 没有可以移走的旧版（`IO_NOT_FOUND`）；移动失败（`IO_TRASH_UNSUPPORTED`）。
    pub async fn system_legacy_trash(&self) -> Result<(), CoreError> {
        // 重新检测一次，不接受调用方给出的路径
        let path = self
            .system_legacy_install()
            .await
            .filter(|l| l.can_trash)
            .and_then(|l| l.path)
            .ok_or_else(|| CoreError::new(ErrorCode::IoNotFound, "no legacy app to remove"))?;
        tokio::task::spawn_blocking(move || bili23_platform::trash::trash(Path::new(&path)))
            .await
            .map_err(|e| CoreError::new(ErrorCode::Internal, e.to_string()))?
    }

    /// `system.check_update`（ADR-005 §4、R2 U1）：问一次 verhub。自动检查（`manual == false`）时命中
    /// `update.skipped_version` 的结果标为 `skipped`，手动检查时忽略跳过的版本。请求不带 B 站 Cookie。
    ///
    /// # Errors
    ///
    /// 网络错误（`NET_*`）、响应格式不对（`PARSE_SCHEMA_CHANGED`）。
    pub async fn system_check_update(&self, manual: bool) -> Result<UpdateInfo, CoreError> {
        let cfg = self.config();
        let version = env!("CARGO_PKG_VERSION");
        let q = bili23_api::update::UpdateQuery {
            current_version: version.to_owned(),
            comparable_version: bili23_api::update::comparable_version(version),
            include_preview: cfg.update.include_prerelease,
            locale: bili23_api::update::verhub_locale(self.language().tag()),
            app_identifier: format!("Bili23-Downloader/{version}"),
        };
        let transport = self.update_transport()?;
        let mut info = bili23_api::update::check(&*transport, crate::proxy_mode(&cfg), &q).await?;
        info.skipped = !manual
            && info.should_update
            && cfg.update.skipped_version.as_deref() == Some(info.version.as_str());
        Ok(info)
    }

    /// 检查更新用的传输层：测试注入的，或按当前代理配置新建的（不带 B 站 Cookie，R2 U1）。
    fn update_transport(
        &self,
    ) -> Result<std::sync::Arc<dyn bili23_api::net::Transport>, CoreError> {
        if let Some(t) = &self.inner.update_transport {
            return Ok(t.clone());
        }
        let cfg = self.config();
        let password = if cfg.network.proxy.mode == bili23_store::config::ProxyMode::Manual {
            self.inner.vault.raw_get(crate::PROXY_SECRET).ok().flatten()
        } else {
            None
        };
        let mut http = bili23_api::net::HttpConfig::new(
            bili23_api::net::Purpose::Probe,
            crate::proxy_config(&cfg, password),
            format!("Bili23-Downloader/{}", env!("CARGO_PKG_VERSION")),
        );
        http.total_timeout = Some(Duration::from_secs(15));
        Ok(std::sync::Arc::new(bili23_api::net::HttpTransport::new(
            &http,
        )?))
    }

    /// `system.doctor`（`bili23 doctor`）：逐项诊断。`offline` 时跳过联网的两项（连通性、检查更新）。
    pub async fn system_doctor(&self, offline: bool) -> DoctorReport {
        let mut checks = Vec::new();
        checks.extend(self.doctor_ffmpeg().await);
        let p = self.inner.paths.clone();
        for (id, dir) in [
            ("dir_config", p.config),
            ("dir_data", p.data),
            ("dir_cache", p.cache),
            ("dir_logs", p.logs),
        ] {
            let d = dir.clone();
            let r = tokio::task::spawn_blocking(move || dir_writable(&d))
                .await
                .unwrap_or_else(|e| Err(CoreError::new(ErrorCode::Internal, e.to_string())));
            let detail = json!({"path": dir.to_string_lossy()});
            checks.push(match r {
                Ok(()) => check(id, CheckStatus::Ok, detail, None),
                Err(e) => check(id, CheckStatus::Fail, detail, Some(e)),
            });
        }
        let vault = self.inner.vault.clone();
        let secret = tokio::task::spawn_blocking(move || vault.raw_get("doctor-probe"))
            .await
            .unwrap_or_else(|e| Err(CoreError::new(ErrorCode::Internal, e.to_string())));
        checks.push(match secret {
            Ok(_) => check("secret_store", CheckStatus::Ok, json!({}), None),
            Err(e) => check("secret_store", CheckStatus::Fail, json!({}), Some(e)),
        });
        checks.push(match self.engine_holder() {
            Some((pid, program, since_ms)) => {
                let mine = pid == std::process::id();
                check(
                    "engine_lock",
                    if mine { CheckStatus::Ok } else { CheckStatus::Warn },
                    json!({"held": true, "pid": pid, "program": program, "since_ms": since_ms, "this_process": mine}),
                    None,
                )
            }
            None => check("engine_lock", CheckStatus::Ok, json!({"held": false}), None),
        });
        checks.push(self.doctor_proxy());
        if offline {
            checks.push(check("network", CheckStatus::Skipped, json!({}), None));
            checks.push(check("update", CheckStatus::Skipped, json!({}), None));
        } else {
            let (net, upd) = tokio::join!(
                tokio::time::timeout(NET_TIMEOUT, self.doctor_network()),
                tokio::time::timeout(NET_TIMEOUT * 3, self.system_check_update(true)),
            );
            checks.push(match net {
                Ok(Ok(())) => check("network", CheckStatus::Ok, json!({}), None),
                Ok(Err(e)) => check("network", CheckStatus::Fail, json!({}), Some(e)),
                Err(_) => check(
                    "network",
                    CheckStatus::Fail,
                    json!({}),
                    Some(CoreError::new(
                        ErrorCode::NetTimeout,
                        "doctor network check timed out",
                    )),
                ),
            });
            // 检查更新失败不算故障（更新服务不可用不影响下载），记为 warn
            checks.push(match upd {
                Ok(Ok(u)) => check(
                    "update",
                    CheckStatus::Ok,
                    json!({"should_update": u.should_update, "version": u.version, "current_version": u.current_version, "url": u.url}),
                    None,
                ),
                Ok(Err(e)) => check("update", CheckStatus::Warn, json!({}), Some(e)),
                Err(_) => check(
                    "update",
                    CheckStatus::Warn,
                    json!({}),
                    Some(CoreError::new(ErrorCode::NetTimeout, "update check timed out")),
                ),
            });
        }
        DoctorReport {
            version: self.system_version(),
            checks,
        }
    }

    /// FFmpeg：来源与路径、版本、组件需求清单核对（#476）、ffprobe。
    async fn doctor_ffmpeg(&self) -> Vec<DoctorCheck> {
        use bili23_media::locate::{Env, Resolved, Source, locate};
        use bili23_store::config::FfmpegSource;
        let cfg = self.config();
        let source = match cfg.postprocess.ffmpeg_source {
            FfmpegSource::Bundled => Source::Bundled,
            FfmpegSource::System => Source::System,
            FfmpegSource::Custom => {
                Source::Custom(cfg.postprocess.ffmpeg_dir.clone().unwrap_or_default())
            }
        };
        let configured = match cfg.postprocess.ffmpeg_source {
            FfmpegSource::Bundled => "bundled",
            FfmpegSource::System => "system",
            FfmpegSource::Custom => "custom",
        };
        let env = Env::current();
        let located = locate(&source, &env).or_else(|e| match source {
            // 与任务流水线相同：开发环境没有随包的 FFmpeg 时退回系统 PATH（`App::ffmpeg`）
            Source::Bundled => locate(&Source::System, &env).map_err(|_| e),
            _ => Err(e),
        });
        let l = match located {
            Ok(l) => l,
            Err(e) => {
                return vec![
                    check(
                        "ffmpeg",
                        CheckStatus::Fail,
                        json!({"configured": configured}),
                        Some(e),
                    ),
                    check("ffmpeg_components", CheckStatus::Skipped, json!({}), None),
                    check("ffprobe", CheckStatus::Skipped, json!({}), None),
                ];
            }
        };
        let resolved = match l.resolved {
            Resolved::Env => "env",
            Resolved::Bundled => "bundled",
            Resolved::System => "system",
            Resolved::Custom => "custom",
        };
        let ffmpeg = l.ffmpeg.clone();
        let (version, components) = tokio::task::spawn_blocking(move || {
            let v = bili23_media::components::query_blocking(&ffmpeg, "-version");
            let first = v.lines().next().unwrap_or_default().trim().to_owned();
            (first, bili23_media::components::check_blocking(&ffmpeg))
        })
        .await
        .unwrap_or_else(|e| {
            (
                String::new(),
                Err(CoreError::new(ErrorCode::Internal, e.to_string())),
            )
        });
        let mut out = vec![check(
            "ffmpeg",
            if resolved == configured || resolved == "env" {
                CheckStatus::Ok
            } else {
                // 配置的来源找不到，退回了别的来源
                CheckStatus::Warn
            },
            json!({"configured": configured, "resolved": resolved, "path": l.ffmpeg.to_string_lossy(), "version": version}),
            None,
        )];
        out.push(match components {
            Ok(()) => check("ffmpeg_components", CheckStatus::Ok, json!({}), None),
            Err(e) => check("ffmpeg_components", CheckStatus::Fail, json!({}), Some(e)),
        });
        out.push(match &l.ffprobe {
            Some(p) => check(
                "ffprobe",
                CheckStatus::Ok,
                json!({"path": p.to_string_lossy()}),
                None,
            ),
            // 没有 ffprobe 只影响媒体信息检查，不影响下载与合并（ADR-005 §3）
            None => check("ffprobe", CheckStatus::Warn, json!({}), None),
        });
        out
    }

    /// 代理：配置的模式；"跟随系统"时探测到的系统代理（ADR-003）。
    fn doctor_proxy(&self) -> DoctorCheck {
        use bili23_store::config::ProxyMode as M;
        let cfg = self.config();
        let mode = match cfg.network.proxy.mode {
            M::Disabled => "disabled",
            M::System => "system",
            M::Manual => "manual",
        };
        let mut detail = json!({"mode": mode});
        if cfg.network.proxy.mode == M::System {
            let sys = bili23_api::net::SystemProxy::detect();
            let url = bili23_api::endpoints::NAV.url();
            // 只报告是否经过代理与代理的主机端口，不带用户信息
            detail["system_proxy"] = json!(sys.proxy_for(&url).map(|p| strip_userinfo(&p)));
        } else if let Some(u) = &cfg.network.proxy.url {
            detail["url"] = json!(strip_userinfo(u));
        }
        check("proxy", CheckStatus::Ok, detail, None)
    }

    /// 连通性：请求一次 nav（不检查业务码；未登录时返回 -101 也算连通）。
    async fn doctor_network(&self) -> Result<(), CoreError> {
        let req = bili23_api::net::ApiRequest::new(&bili23_api::endpoints::NAV).no_code_check();
        self.inner.api.json(&req).await.map(|_| ())
    }
}

/// 去掉地址中的用户信息（`http://user:pass@host:port` → `http://host:port`）。
fn strip_userinfo(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => match rest.rsplit_once('@') {
            Some((_, host)) => format!("{scheme}://{host}"),
            None => url.to_owned(),
        },
        None => url.rsplit_once('@').map_or(url, |(_, h)| h).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn userinfo() {
        assert_eq!(strip_userinfo("http://a:b@h:1"), "http://h:1");
        assert_eq!(strip_userinfo("http://h:1"), "http://h:1");
        assert_eq!(strip_userinfo("a:b@h:1"), "h:1");
    }
}
