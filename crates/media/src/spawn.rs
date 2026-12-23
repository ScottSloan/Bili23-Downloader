//! 创建 FFmpeg、ffprobe 的命令。
//!
//! 平台相关的设置（Windows 上不弹出控制台窗口）在 `bili23-platform`，本 crate 不依赖它，由 `bili23-app` 启动时
//! 用 [`configure`] 传入。

use std::ffi::OsStr;
use std::sync::OnceLock;

/// 对每个命令做的平台设置。
pub type Setup = fn(&mut std::process::Command);

static SETUP: OnceLock<Setup> = OnceLock::new();

/// 指定平台设置；只有第一次有效。
pub fn configure(setup: Setup) {
    let _ = SETUP.set(setup);
}

/// 创建命令。
pub(crate) fn command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    if let Some(setup) = SETUP.get() {
        setup(cmd.as_std_mut());
    }
    cmd
}
