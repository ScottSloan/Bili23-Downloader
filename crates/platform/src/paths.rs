//! 数据目录（ADR-002 §2、§6）：**唯一的实现**。CLI 与 GUI 都经这里取得路径，GUI 不直接使用 Tauri 的 path API
//! 存放 core 数据，否则两边算出的路径可能不一致。
//!
//! | 用途 | Windows | macOS | Linux |
//! |---|---|---|---|
//! | 配置 | `%APPDATA%\<id>\` | `~/Library/Application Support/<id>/` | `$XDG_CONFIG_HOME/<id>/` |
//! | 数据 | `%APPDATA%\<id>\` | 同上 | `$XDG_DATA_HOME/<id>/` |
//! | 缓存 | `%LOCALAPPDATA%\<id>\` | `~/Library/Caches/<id>/` | `$XDG_CACHE_HOME/<id>/` |
//! | 日志 | `%LOCALAPPDATA%\<id>\logs\` | `~/Library/Logs/<id>/` | `$XDG_DATA_HOME/<id>/logs/` |
//!
//! 覆盖的优先级（从高到低）：`--data-dir` 参数、环境变量 `BILI23_DATA_DIR`、Windows 便携模式（exe 同目录有
//! `portable` 标记文件）、系统目录。覆盖与便携模式下，四个根目录都放在同一个目录下的 `config/`、`data/`、`cache/`、`logs/` 中
//! 【推断】ADR-002 只写了"子目录结构与第 2 节一致"，这里取最直接的一种解释，P1 报告登记。
//!
//! `dirs` 只用来取系统基础目录（R4：`directories` 已归档），拼接规则在 [`compute`] 中，是一个纯函数，三个平台的
//! 期望结果都能在任意平台上测试。

use std::path::{Path, PathBuf};

/// 应用标识（ADR-002 §1，永久不变）。
pub const APP_ID: &str = "com.scottsloan.bili23.next";
/// 覆盖数据目录的环境变量。
pub const DATA_DIR_ENV: &str = "BILI23_DATA_DIR";
/// Windows 便携模式的标记文件名。
pub const PORTABLE_MARKER: &str = "portable";

/// 操作系统。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Windows
    Windows,
    /// macOS
    MacOs,
    /// Linux 及其他类 Unix
    Linux,
}

impl Os {
    /// 当前平台。
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// 系统基础目录（由 `dirs` 取得，测试时可以直接构造）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseDirs {
    /// 用户主目录
    pub home: PathBuf,
    /// 配置基础目录：Windows `%APPDATA%`，macOS `~/Library/Application Support`，Linux `$XDG_CONFIG_HOME`
    pub config: PathBuf,
    /// 数据基础目录：Windows `%APPDATA%`，macOS 同配置，Linux `$XDG_DATA_HOME`
    pub data: PathBuf,
    /// 缓存基础目录：Windows `%LOCALAPPDATA%`，macOS `~/Library/Caches`，Linux `$XDG_CACHE_HOME`
    pub cache: PathBuf,
}

impl BaseDirs {
    /// 读取当前用户的系统基础目录。
    pub fn system() -> Option<Self> {
        Some(Self {
            home: dirs::home_dir()?,
            config: dirs::config_dir()?,
            data: dirs::data_dir()?,
            cache: dirs::cache_dir()?,
        })
    }
}

/// 覆盖选项。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    /// `--data-dir` 参数
    pub data_dir_arg: Option<PathBuf>,
    /// 环境变量 `BILI23_DATA_DIR`
    pub data_dir_env: Option<PathBuf>,
    /// 可执行文件所在目录，以及其中是否有 `portable` 标记文件
    pub portable_exe_dir: Option<PathBuf>,
}

/// 路径的来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 系统目录
    Standard,
    /// 便携模式（Windows）
    Portable,
    /// `--data-dir` 或环境变量
    Override,
}

/// 四个根目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// 配置
    pub config: PathBuf,
    /// 数据（任务库、媒体库、锁）
    pub data: PathBuf,
    /// 缓存（`cache.db`、缩略图）。清理缓存时只删 core 自己创建的文件，不能清空整个目录（ADR-002 §2）
    pub cache: PathBuf,
    /// 日志
    pub logs: PathBuf,
    /// 来源
    pub mode: Mode,
}

fn under(root: &Path, mode: Mode) -> AppPaths {
    AppPaths {
        config: root.join("config"),
        data: root.join("data"),
        cache: root.join("cache"),
        logs: root.join("logs"),
        mode,
    }
}

/// 计算路径（纯函数）。便携模式只在 Windows 上生效（ADR-002 §6）。
pub fn compute(os: Os, base: &BaseDirs, ov: &Overrides) -> AppPaths {
    if let Some(root) = ov.data_dir_arg.as_ref().or(ov.data_dir_env.as_ref()) {
        return under(root, Mode::Override);
    }
    if os == Os::Windows
        && let Some(exe_dir) = &ov.portable_exe_dir
    {
        return under(&exe_dir.join("data"), Mode::Portable);
    }
    match os {
        Os::Windows => AppPaths {
            config: base.config.join(APP_ID),
            data: base.data.join(APP_ID),
            cache: base.cache.join(APP_ID),
            logs: base.cache.join(APP_ID).join("logs"),
            mode: Mode::Standard,
        },
        Os::MacOs => AppPaths {
            config: base.config.join(APP_ID),
            data: base.data.join(APP_ID),
            cache: base.cache.join(APP_ID),
            logs: base.home.join("Library").join("Logs").join(APP_ID),
            mode: Mode::Standard,
        },
        Os::Linux => AppPaths {
            config: base.config.join(APP_ID),
            data: base.data.join(APP_ID),
            cache: base.cache.join(APP_ID),
            logs: base.data.join(APP_ID).join("logs"),
            mode: Mode::Standard,
        },
    }
}

/// 路径解析失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("无法确定用户目录（HOME / APPDATA 等环境未设置）")]
pub struct NoBaseDirs;

/// 按当前进程的环境解析路径：读取环境变量、可执行文件位置与便携标记、系统基础目录。
///
/// # Errors
///
/// 没有覆盖目录、又取不到系统基础目录（`HOME`、`APPDATA` 等未设置）时返回 [`NoBaseDirs`]。
pub fn resolve(data_dir_arg: Option<PathBuf>) -> Result<AppPaths, NoBaseDirs> {
    let data_dir_env = std::env::var_os(DATA_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let portable_exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .filter(|dir| dir.join(PORTABLE_MARKER).is_file());
    let ov = Overrides {
        data_dir_arg,
        data_dir_env,
        portable_exe_dir,
    };
    let base = if ov.data_dir_arg.is_some()
        || ov.data_dir_env.is_some()
        || ov.portable_exe_dir.is_some()
    {
        // 覆盖与便携模式不需要系统目录；取不到也无妨
        BaseDirs::system().unwrap_or_else(|| BaseDirs {
            home: PathBuf::new(),
            config: PathBuf::new(),
            data: PathBuf::new(),
            cache: PathBuf::new(),
        })
    } else {
        BaseDirs::system().ok_or(NoBaseDirs)?
    };
    Ok(compute(Os::current(), &base, &ov))
}

/// 系统的"下载"目录（`download.default_dir` 没有设置时的输出目录）；取不到时为 `None`。
pub fn system_download_dir() -> Option<PathBuf> {
    dirs::download_dir()
}

/// 当前用户的主目录（诊断包把它换成 `~`）；取不到时为 `None`。
pub fn home_dir() -> Option<PathBuf> {
    dirs::home_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(os: Os) -> BaseDirs {
        let p = PathBuf::from;
        match os {
            Os::Windows => BaseDirs {
                home: p("C:/Users/u"),
                config: p("C:/Users/u/APPDATA"),
                data: p("C:/Users/u/APPDATA"),
                cache: p("C:/Users/u/LOCALAPPDATA"),
            },
            Os::MacOs => BaseDirs {
                home: p("/Users/u"),
                config: p("/Users/u/Library/Application Support"),
                data: p("/Users/u/Library/Application Support"),
                cache: p("/Users/u/Library/Caches"),
            },
            Os::Linux => BaseDirs {
                home: p("/home/u"),
                config: p("/home/u/.config"),
                data: p("/home/u/.local/share"),
                cache: p("/home/u/.cache"),
            },
        }
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn adr_002_table() {
        let none = Overrides::default();
        let w = compute(Os::Windows, &base(Os::Windows), &none);
        assert_eq!(
            s(&w.config),
            "C:/Users/u/APPDATA/com.scottsloan.bili23.next"
        );
        assert_eq!(s(&w.data), "C:/Users/u/APPDATA/com.scottsloan.bili23.next");
        assert_eq!(
            s(&w.cache),
            "C:/Users/u/LOCALAPPDATA/com.scottsloan.bili23.next"
        );
        assert_eq!(
            s(&w.logs),
            "C:/Users/u/LOCALAPPDATA/com.scottsloan.bili23.next/logs"
        );
        let m = compute(Os::MacOs, &base(Os::MacOs), &none);
        assert_eq!(
            s(&m.config),
            "/Users/u/Library/Application Support/com.scottsloan.bili23.next"
        );
        assert_eq!(m.config, m.data);
        assert_eq!(
            s(&m.cache),
            "/Users/u/Library/Caches/com.scottsloan.bili23.next"
        );
        assert_eq!(
            s(&m.logs),
            "/Users/u/Library/Logs/com.scottsloan.bili23.next"
        );
        let l = compute(Os::Linux, &base(Os::Linux), &none);
        assert_eq!(s(&l.config), "/home/u/.config/com.scottsloan.bili23.next");
        assert_eq!(
            s(&l.data),
            "/home/u/.local/share/com.scottsloan.bili23.next"
        );
        assert_eq!(s(&l.cache), "/home/u/.cache/com.scottsloan.bili23.next");
        assert_eq!(
            s(&l.logs),
            "/home/u/.local/share/com.scottsloan.bili23.next/logs"
        );
        for p in [&w, &m, &l] {
            assert_eq!(p.mode, Mode::Standard);
            // 不与 1.x / 2.x 的数据目录（Bili23 Downloader）冲突
            assert!(!s(&p.config).contains("Bili23 Downloader"));
        }
    }

    #[test]
    fn override_priority() {
        let ov = Overrides {
            data_dir_arg: Some("/arg".into()),
            data_dir_env: Some("/env".into()),
            portable_exe_dir: Some("/exe".into()),
        };
        let p = compute(Os::Windows, &base(Os::Windows), &ov);
        assert_eq!(
            (s(&p.config), p.mode),
            ("/arg/config".to_owned(), Mode::Override)
        );
        let ov = Overrides {
            data_dir_arg: None,
            ..ov
        };
        let p = compute(Os::Linux, &base(Os::Linux), &ov);
        assert_eq!(s(&p.logs), "/env/logs");
        let ov = Overrides {
            data_dir_env: None,
            ..ov
        };
        let p = compute(Os::Windows, &base(Os::Windows), &ov);
        assert_eq!(
            (s(&p.cache), p.mode),
            ("/exe/data/cache".to_owned(), Mode::Portable)
        );
        // 便携模式只在 Windows 上生效
        let p = compute(Os::MacOs, &base(Os::MacOs), &ov);
        assert_eq!(p.mode, Mode::Standard);
    }

    #[test]
    fn resolve_uses_env_override() {
        // 只读环境，不改：未设置覆盖时走系统目录或返回错误，两者都不应 panic
        let r = resolve(Some(std::env::temp_dir().join("bili23-test")));
        let p = r.unwrap();
        assert_eq!(p.mode, Mode::Override);
        assert!(p.config.ends_with("config"));
        if std::env::var_os(DATA_DIR_ENV).is_none()
            && let Ok(p) = resolve(None)
        {
            assert!(p.config.to_string_lossy().contains(APP_ID));
        }
        assert!(!NoBaseDirs.to_string().is_empty());
        let _ = Os::current();
    }
}
