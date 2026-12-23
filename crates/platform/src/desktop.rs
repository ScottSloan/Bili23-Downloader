//! 桌面环境的能力（图形界面用）：有没有托盘、系统是否支持云母效果。

/// 桌面上有没有能显示托盘图标的程序。
///
/// Windows、macOS 总是有。Linux 上由 `StatusNotifierWatcher` 负责显示（KDE 自带，GNOME 要装扩展）：
/// 没有它时图标照样能创建，只是看不见。查不出来（没有 `dbus-send`、没有会话总线）时按没有处理。
pub fn tray_host_available() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--reply-timeout=1000",
                "--dest=org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus.NameHasOwner",
                "string:org.kde.StatusNotifierWatcher",
            ])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("boolean true"))
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    true
}

/// 系统是否支持云母效果（Windows 11，内部版本号 22000 起）。
pub fn mica_supported() -> bool {
    #[cfg(windows)]
    {
        windows_version::OsVersion::current() >= windows_version::OsVersion::new(10, 0, 0, 22000)
    }
    #[cfg(not(windows))]
    false
}
