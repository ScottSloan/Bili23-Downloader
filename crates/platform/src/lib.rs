//! 平台适配（ADR-004）。P1：路径（ADR-002 的唯一实现）、凭据存储、本地时区。
//! 系统代理探测、在文件管理器中显示文件、卷识别、进程标志在 P2 / P3 加入。
//!
//! 平台相关的条件编译只允许出现在本 crate 中（D6）。

#[cfg(feature = "dev")]
pub mod dev;
pub mod paths;
pub mod secret;
pub mod tz;
