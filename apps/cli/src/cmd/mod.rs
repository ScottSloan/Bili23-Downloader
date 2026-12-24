//! 各命令（P4 清单第 6 项）。每个命令只做"参数 → App 用例 → 输出"。

pub mod account;
pub mod config;
pub mod download;
pub mod library;
pub mod mcp;
pub mod parse;
pub mod system;
pub mod task;

use bili23_domain::{CoreError, ErrorCode};

/// 参数错误（退出码 2）。
pub(crate) fn usage(msg: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, msg.to_owned())
}
