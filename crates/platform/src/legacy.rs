//! 检测已安装的 1.x / 2.x（ADR-002 第 4 节）：只看应用包、包管理器和安装目录，不读旧版的数据。
//!
//! | 平台 | 依据 | 可以做什么 |
//! |---|---|---|
//! | macOS | Bundle ID 是 `com.scottsloan.bili23` 的应用（Spotlight；没有索引时看两个"应用程序"目录） | 移到废纸篓（用户确认后） |
//! | Linux | `bili23-downloader` 包（dpkg / rpm），或 `/opt` 下的安装目录 | 给出卸载命令；不属于任何包的目录只给出位置 |
//! | Windows | 由安装程序检测（`apps/gui/src-tauri/nsis/hooks.nsh`），这里不检测 | — |
//!
//! 会启动外部命令，调用方放在阻塞线程中。

use bili23_domain::LegacyInstall;

/// 查找旧版；没有找到时为 `None`。
pub fn detect() -> Option<LegacyInstall> {
    imp::detect()
}

/// 运行命令并取标准输出；启动不了或退出码不为 0 时为 `None`。
#[cfg(unix)]
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// 从 Spotlight 的结果里选一个：跳过废纸篓、挂载的安装镜像与备份盘，优先"应用程序"目录里的。
#[cfg(any(test, target_os = "macos"))]
fn pick_app(found: &str) -> Option<&str> {
    let usable = || {
        found
            .lines()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .filter(|p| !p.contains("/.Trash") && !p.starts_with("/Volumes/"))
    };
    usable()
        .find(|p| p.contains("/Applications/"))
        .or_else(|| usable().next())
}

/// `dpkg-query -f '${db:Status-Status} ${Version}'` 的输出：只有状态是 `installed` 才算装着（卸载后可能留下配置）。
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_dpkg(out: &str) -> Option<String> {
    let (status, version) = out.trim().split_once(' ')?;
    (status == "installed").then(|| version.trim().to_owned())
}

#[cfg(target_os = "macos")]
mod imp {
    use bili23_domain::LegacyInstall;

    use super::{output, pick_app};

    const BUNDLE_ID: &str = "com.scottsloan.bili23";
    const APP_NAME: &str = "Bili23-Downloader.app";

    fn info(app: &str, key: &str) -> Option<String> {
        output(
            "/usr/bin/defaults",
            &["read", &format!("{app}/Contents/Info"), key],
        )
        .filter(|v| !v.is_empty())
    }

    pub(super) fn detect() -> Option<LegacyInstall> {
        let query = format!("kMDItemCFBundleIdentifier == '{BUNDLE_ID}'");
        let found = output("/usr/bin/mdfind", &[&query]).unwrap_or_default();
        let known = crate::paths::home_dir()
            .into_iter()
            .map(|h| h.join("Applications"))
            .chain(["/Applications".into()])
            .map(|d| d.join(APP_NAME).to_string_lossy().into_owned());
        // 索引可能是旧的，所以再核对一次 Bundle ID
        let path = pick_app(&found)
            .map(str::to_owned)
            .into_iter()
            .chain(known)
            .find(|p| info(p, "CFBundleIdentifier").as_deref() == Some(BUNDLE_ID))?;
        Some(LegacyInstall {
            version: info(&path, "CFBundleShortVersionString"),
            path: Some(path),
            can_trash: true,
            uninstall_command: None,
        })
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::Path;

    use bili23_domain::LegacyInstall;

    use super::{output, parse_dpkg};

    const PACKAGE: &str = "bili23-downloader";
    /// 2.x、1.x 的安装目录
    const DIRS: [&str; 2] = ["/opt/Bili23-Downloader", "/opt/bili23-downloader"];

    pub(super) fn detect() -> Option<LegacyInstall> {
        let path = DIRS
            .into_iter()
            .find(|d| Path::new(d).is_dir())
            .map(str::to_owned);
        let deb = output(
            "dpkg-query",
            &["-W", "-f=${db:Status-Status} ${Version}", PACKAGE],
        )
        .and_then(|o| parse_dpkg(&o));
        let package = |version, command: String| LegacyInstall {
            version: Some(version),
            path: path.clone(),
            can_trash: false,
            uninstall_command: Some(command),
        };
        if let Some(v) = deb {
            return Some(package(v, format!("sudo apt remove {PACKAGE}")));
        }
        if let Some(v) = output("rpm", &["-q", "--qf", "%{VERSION}", PACKAGE]) {
            let command = if Path::new("/usr/bin/dnf").exists() {
                format!("sudo dnf remove {PACKAGE}")
            } else {
                format!("sudo rpm -e {PACKAGE}")
            };
            return Some(package(v, command));
        }
        // 目录不属于任何包：不知道里面还有什么，不给删除命令
        path.map(|p| LegacyInstall {
            version: None,
            path: Some(p),
            can_trash: false,
            uninstall_command: None,
        })
    }
}

#[cfg(windows)]
mod imp {
    pub(super) fn detect() -> Option<bili23_domain::LegacyInstall> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_an_installed_app() {
        let found = "/Users/u/.Trash/Bili23-Downloader.app\n\
                     /Volumes/Bili23/Bili23-Downloader.app\n\
                     /Users/u/Tools/Bili23-Downloader.app\n\
                     /Applications/Bili23-Downloader.app\n";
        assert_eq!(pick_app(found), Some("/Applications/Bili23-Downloader.app"));
        let elsewhere = found.trim_end().rsplit_once('\n').unwrap().0;
        assert_eq!(
            pick_app(elsewhere),
            Some("/Users/u/Tools/Bili23-Downloader.app")
        );
        assert_eq!(pick_app(""), None);
        assert_eq!(pick_app("/Volumes/x/Bili23-Downloader.app"), None);
    }

    #[test]
    fn removed_packages_do_not_count() {
        assert_eq!(parse_dpkg("installed 2.22.1").as_deref(), Some("2.22.1"));
        assert_eq!(parse_dpkg("config-files 2.22.1"), None);
        assert_eq!(parse_dpkg(""), None);
    }
}
