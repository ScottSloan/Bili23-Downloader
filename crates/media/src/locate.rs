//! FFmpeg 的定位（ADR-005 §3）：随包（BUNDLED）、系统 PATH（SYSTEM）、用户指定目录（CUSTOM）。
//!
//! `ffprobe` 跟随 `ffmpeg` 的来源：在同一目录中查找，找不到时为 `None`（媒体信息检查降级为不可用，
//! 不影响下载与合并）。环境变量 `BILI23_FFMPEG_DIR` 优先于一切来源，供开发与测试使用
//! （`cargo xtask ffmpeg fetch` 下载的目录）。
//!
//! 这里不做平台相关的条件编译（D6）：可执行文件后缀取 `std::env::consts::EXE_SUFFIX`。

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use bili23_domain::{CoreError, ErrorCode};

/// 覆盖一切来源的环境变量。
pub const ENV_DIR: &str = "BILI23_FFMPEG_DIR";

/// FFmpeg 的来源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// 随包：与当前可执行文件同目录（安装版的 sidecar、便携版、CLI 压缩包）
    Bundled,
    /// 系统 PATH
    System,
    /// 用户指定的目录
    Custom(PathBuf),
}

/// 实际用到的来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolved {
    /// 环境变量 `BILI23_FFMPEG_DIR`
    Env,
    /// 随包
    Bundled,
    /// 系统 PATH
    System,
    /// 用户指定
    Custom,
}

/// 定位结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// ffmpeg 可执行文件
    pub ffmpeg: PathBuf,
    /// 同目录的 ffprobe（没有时为 `None`）
    pub ffprobe: Option<PathBuf>,
    /// 实际来源
    pub resolved: Resolved,
}

/// 带平台后缀的可执行文件名。
pub fn exe_name(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

fn in_dir(dir: &Path, resolved: Resolved) -> Option<Located> {
    let ffmpeg = dir.join(exe_name("ffmpeg"));
    if !ffmpeg.is_file() {
        return None;
    }
    let ffprobe = Some(dir.join(exe_name("ffprobe"))).filter(|p| p.is_file());
    Some(Located {
        ffmpeg,
        ffprobe,
        resolved,
    })
}

/// 定位的输入：全部由调用方提供，便于测试。
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// `BILI23_FFMPEG_DIR` 的值
    pub override_dir: Option<PathBuf>,
    /// 当前可执行文件所在目录
    pub exe_dir: Option<PathBuf>,
    /// `PATH` 的值
    pub path: Option<OsString>,
}

impl Env {
    /// 从当前进程读取。
    pub fn current() -> Self {
        Self {
            override_dir: std::env::var_os(ENV_DIR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf)),
            path: std::env::var_os("PATH"),
        }
    }
}

/// 按来源定位 FFmpeg。
///
/// # Errors
///
/// 找不到 ffmpeg 时返回 `MEDIA_FFMPEG_MISSING`，`context.source` 为请求的来源。
pub fn locate(source: &Source, env: &Env) -> Result<Located, CoreError> {
    if let Some(dir) = &env.override_dir {
        return in_dir(dir, Resolved::Env).ok_or_else(|| missing("env"));
    }
    match source {
        Source::Bundled => env
            .exe_dir
            .as_deref()
            .and_then(|d| in_dir(d, Resolved::Bundled))
            .ok_or_else(|| missing("bundled")),
        Source::Custom(dir) => in_dir(dir, Resolved::Custom).ok_or_else(|| missing("custom")),
        Source::System => env
            .path
            .as_ref()
            .and_then(|p| std::env::split_paths(p).find_map(|d| in_dir(&d, Resolved::System)))
            .ok_or_else(|| missing("system")),
    }
}

fn missing(source: &str) -> CoreError {
    CoreError::new(ErrorCode::MediaFfmpegMissing, "ffmpeg executable not found")
        .with("source", source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, stem: &str) {
        std::fs::write(dir.join(exe_name(stem)), b"").unwrap();
    }

    #[test]
    #[allow(clippy::many_single_char_names)]
    fn sources() {
        let base = std::env::temp_dir().join(format!("bili23-locate-{}", std::process::id()));
        let (a, b, c) = (base.join("a"), base.join("b"), base.join("c"));
        for d in [&a, &b, &c] {
            std::fs::create_dir_all(d).unwrap();
        }
        touch(&a, "ffmpeg");
        touch(&a, "ffprobe");
        touch(&b, "ffmpeg");

        let env = Env {
            override_dir: None,
            exe_dir: Some(a.clone()),
            path: Some(std::env::join_paths([&c, &b]).unwrap()),
        };
        let l = locate(&Source::Bundled, &env).unwrap();
        assert_eq!(l.resolved, Resolved::Bundled);
        assert!(l.ffprobe.is_some());

        let l = locate(&Source::System, &env).unwrap();
        assert_eq!(l.resolved, Resolved::System);
        assert_eq!(l.ffmpeg, b.join(exe_name("ffmpeg")));
        assert!(l.ffprobe.is_none(), "ffprobe 跟随 ffmpeg 所在目录");

        let e = locate(&Source::Custom(c.clone()), &env).unwrap_err();
        assert_eq!(e.code, ErrorCode::MediaFfmpegMissing);
        assert_eq!(e.context["source"], "custom");
        assert_eq!(
            locate(&Source::Custom(a.clone()), &env).unwrap().resolved,
            Resolved::Custom
        );

        let env2 = Env {
            override_dir: Some(b.clone()),
            ..env.clone()
        };
        assert_eq!(
            locate(&Source::Bundled, &env2).unwrap().resolved,
            Resolved::Env
        );
        let env3 = Env {
            override_dir: Some(c.clone()),
            ..env.clone()
        };
        assert_eq!(
            locate(&Source::Bundled, &env3).unwrap_err().context["source"],
            "env"
        );
        assert!(locate(&Source::Bundled, &Env::default()).is_err());
        assert!(locate(&Source::System, &Env::default()).is_err());
        let _ = Env::current();
        let _ = std::fs::remove_dir_all(&base);
    }
}
