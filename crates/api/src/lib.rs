//! B 站 Web 端接口（ADR-004）：URL 识别、wbi 签名、网络层、接口目录；P2 起陆续加入风控、登录、parser、取流。
//!
//! 端点常量只能定义在 [`endpoints`] 中（R5 §5、ADR-000），由 `cargo xtask check-endpoints` 检查。

pub mod account;
pub mod auth;
pub mod bvid;
pub mod cdn;
pub mod cover;
pub mod endpoints;
pub mod extras;
pub mod interactive;
pub mod net;
pub mod parse;
pub mod playurl;
#[cfg(any(test, feature = "replay"))]
pub mod replay;
pub mod risk;
pub mod update;
pub mod url;
pub mod wbi;
