//! 启动子进程（FFmpeg、ffprobe）时的平台设置。

/// 不为子进程弹出控制台窗口。Windows 上没有控制台的程序（图形界面的正式版）启动命令行程序时，
/// 系统会给它新开一个窗口；其他平台什么也不做。
pub fn hide_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn output_is_still_captured() {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "echo ok"]);
        super::hide_window(&mut cmd);
        let out = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok");
    }
}
