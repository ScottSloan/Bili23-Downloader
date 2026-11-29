//! B 站 Web 端接口（ADR-004）。
//!
//! P1 只有两个纯函数模块（P1 执行清单 Q1）：[`url`]（13 类链接的识别）与 [`wbi`]（签名）。
//! HTTP 客户端、风控、登录、parser、取流从 P2 开始加入；端点常量只能定义在本 crate 的一个模块中（R5 §5）。

pub mod url;
pub mod wbi;
