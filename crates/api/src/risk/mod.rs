//! 风控参数（R5 第 6 组；P2 清单第 3 项）。
//!
//! - [`fingerprint`]：`buvid_fp`、`dm_img_*` 指纹参数；
//! - [`ids`]：`_uuid`、`b_lsid`、`b_nut`；
//! - [`ticket`]：`bili_ticket`（GenWebTicket 的 HMAC 签名）；
//! - [`exclimbwuzhi`]：激活 buvid3 的请求体；
//! - [`manager`]：启动顺序、有效期、wbi 密钥的获取与刷新（实现 `net::Hooks`）。
//!
//! 这里的常量都是 Web 端公开的值（R5 §6.2 第 2、4 项、§7.3），只能定义在本模块中。

pub mod exclimbwuzhi;
pub mod fingerprint;
pub mod ids;
pub mod manager;
pub mod ticket;

pub use manager::{BootstrapReport, DeviceState, RiskManager};
