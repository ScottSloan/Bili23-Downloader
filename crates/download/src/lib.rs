//! 下载（ADR-004 §2；P3 执行清单第 1、6、7 项）。
//!
//! - [`tasks_db`]：任务库 `tasks.db`（第 B1 批）；
//! - 之后的批次加入：Source 抽象（R3 §6.4 为直播预留的能力）、分片与续传、完整性校验、CDN 候选与回退、
//!   任务状态机与调度器。
//!
//! 依赖：`bili23-store`（SQLite 基础设施）、`bili23-api`（按用途隔离的下载 / 探测客户端与取流，第 B5 批起）。
//! 这两条适配器之间的依赖登记在 `xtask/deps-rules.toml` 的 `allowed_edges` 中（P3 清单 Q1）。

pub mod tasks_db;

pub use tasks_db::{NewTask, TaskStore};
