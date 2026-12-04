//! 下载（ADR-004 §2；P3 执行清单第 1、6、7 项）。
//!
//! - [`tasks_db`]：任务库 `tasks.db`（第 B1 批）；
//! - [`source`]：Source 抽象，按 R3 §6.4 为直播流预留扩展点（P3 只实现有限长度的 HTTP 源）；
//! - [`fetch`]：分片下载一个文件（续传、完整性校验、换节点）；[`probe`]：CDN 探测；
//!   [`cdn`]：候选、失败分类与节点健康度；[`integrity`]：Content-Range / `ETag` / 流式 MD5；
//!   [`limiter`]：全局限速；[`fallback`]：任务级的回退链（原始地址 → 镜像 → 重新取地址 → 其他编码）；
//! - [`state`]：状态迁移规则；[`engine`]：调度器（名额、持久化、自动重试、启动恢复、退出协议、事件合并，第 B6 批）。
//!
//! 依赖：`bili23-store`（SQLite 基础设施）、`bili23-api`（按用途隔离的下载 / 探测客户端）。
//! 这两条适配器之间的依赖登记在 `xtask/deps-rules.toml` 的 `allowed_edges` 中（P3 清单 Q1）。

pub mod cdn;
pub mod engine;
pub mod fallback;
pub mod fetch;
pub mod integrity;
pub mod limiter;
pub mod probe;
pub mod source;
pub mod state;
pub mod tasks_db;

pub use cdn::{Candidate, FailureClass, HostHealth, NodeFailure, Tier};
pub use engine::{
    Decision, Engine, EngineConfig, EngineObserver, Finished, ResolveOutcome, TaskContext,
    TaskPipeline,
};
pub use fetch::{
    FetchConfig, FetchError, Fetcher, FileOutcome, FileSpec, ProgressSink, ResumeState,
};
pub use limiter::RateLimiter;
pub use tasks_db::{NewTask, StateWrite, TaskRecord, TaskStore};
