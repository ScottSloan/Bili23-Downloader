//! MCP 服务器（ADR-010）：让 AI 客户端解析链接、创建与管理下载、查询媒体库。由 CLI 与 GUI 共用。
//!
//! - [`params`]、[`view`]：工具的参数与返回值；
//! - [`catalog`]：工具清单与说明；
//! - [`tools`]：工具的实现，只组合 `bili23-app` 的用例，与协议无关；
//! - [`server`]：接到官方 SDK 上；
//! - [`message`]：消息形状的检查；
//! - [`stdio`]：标准输入输出上的传输；
//! - [`http`]、[`endpoint`]：界面内的 HTTP 端点与它的开关；
//! - [`setup`]：给用户复制的客户端配置；
//! - `forward`：`bili23 mcp` 把调用转给界面。
//!
//! 依赖规则 D7：内部只依赖 `bili23-app` 与 `bili23-domain`。

pub mod catalog;
pub mod endpoint;
mod forward;
pub mod http;
pub mod message;
pub mod params;
pub mod server;
pub mod setup;
pub mod stdio;
pub mod tools;
pub mod view;

pub use endpoint::{Endpoint, EndpointState};
pub use server::McpServer;
pub use tools::Tools;
