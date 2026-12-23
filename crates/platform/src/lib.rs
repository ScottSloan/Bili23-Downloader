//! 平台适配（ADR-004）。P1：路径（ADR-002 的唯一实现）、凭据存储、本地时区；
//! P3：卷识别（[`volume`]）、回收站（[`trash`]）、在文件管理器中显示（[`reveal`]），供媒体库使用；
//! P4：数据目录的引擎持有者锁（[`lock`]）、收紧文件权限（[`perm`]）；
//! P5：托盘与窗口材质的支持情况（[`desktop`]）、检测旧版安装（[`legacy`]）；
//! P6：文件监听（[`watch`]）、启动子进程时不弹窗口（[`process`]）。
//!
//! 平台相关的条件编译只允许出现在本 crate 中（D6）。

pub mod desktop;
#[cfg(feature = "dev")]
pub mod dev;
pub mod legacy;
pub mod locale;
pub mod lock;
pub mod paths;
pub mod perm;
pub mod process;
pub mod reveal;
pub mod secret;
pub mod trash;
pub mod tz;
pub mod volume;
pub mod watch;
