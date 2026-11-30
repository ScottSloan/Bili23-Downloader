//! 平台适配（ADR-004）。P1：路径（ADR-002 的唯一实现）、凭据存储、本地时区；
//! P3：卷识别（[`volume`]）、回收站（[`trash`]）、在文件管理器中显示（[`reveal`]），供媒体库使用。
//!
//! 平台相关的条件编译只允许出现在本 crate 中（D6）。

#[cfg(feature = "dev")]
pub mod dev;
pub mod paths;
pub mod reveal;
pub mod secret;
pub mod trash;
pub mod tz;
pub mod volume;
